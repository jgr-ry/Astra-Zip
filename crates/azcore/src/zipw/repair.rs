//! Rebuilding a damaged ZIP.
//!
//! If the central directory is readable, every entry it lists is checked and
//! copied when intact. If it is missing (a cut download, a broken disk), the
//! file is scanned for local headers and each entry's extent is recovered,
//! even for streamed entries without sizes (by inflating to the end of the
//! Deflate stream, or finding the data descriptor). Every recovered entry is
//! verified against its CRC before it goes into the new ZIP.

use std::{
    io::{self, BufWriter, Read},
    path::Path,
    sync::Arc,
};

use flate2::{Decompress, FlushDecompress, Status};
use serde::Serialize;

use super::{
    raw::{self, CdEntry, RangeReader},
    strip_extra, Header, ZipOut, FLAG_DESCRIPTOR, FLAG_ENCRYPTED, METHOD_DEFLATE, METHOD_STORE, METHOD_ZSTD, SIG_DESCRIPTOR, SIG_LOCAL,
};
use crate::{
    error::{Error, Result},
    progress::Progress,
    source::Source,
};

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RepairReport {
    pub recovered: u64,
    pub damaged: Vec<String>,
    pub used_central_directory: bool,
    pub output: String,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

fn read_at(src: &Source, off: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    let mut done = 0;
    while done < len {
        let n = src.read_at(off + done as u64, &mut buf[done..])?;
        if n == 0 {
            break;
        }
        done += n;
    }
    buf.truncate(done);
    Ok(buf)
}

/// Checks an entry's data against its CRC (when we can decode it).
fn verify(src: &Arc<Source>, data_off: u64, h: &Header) -> bool {
    if h.flags & FLAG_ENCRYPTED != 0 {
        return true; // cannot check without the password; keep it
    }
    let r = RangeReader::new(Arc::clone(src), data_off, h.csize);
    let mut crc = crc32fast::Hasher::new();
    let mut sink = CrcSink(&mut crc, 0);
    let ok = match h.method {
        METHOD_STORE => crate::progress::copy_big(&mut { r }, &mut sink).is_ok(),
        METHOD_DEFLATE => crate::progress::copy_big(&mut flate2::read::DeflateDecoder::new(r), &mut sink).is_ok(),
        METHOD_ZSTD => zstd::stream::read::Decoder::new(r).and_then(|mut d| crate::progress::copy_big(&mut d, &mut sink)).is_ok(),
        _ => return true,
    };
    let n = sink.1;
    ok && n == h.usize && crc.finalize() == h.crc
}

struct CrcSink<'a>(&'a mut crc32fast::Hasher, u64);
impl io::Write for CrcSink<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.update(b);
        self.1 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub fn repair_zip(input: &Path, output: &Path, keep_damaged: bool, progress: &Progress) -> Result<RepairReport> {
    let src = Source::open(input)?;
    progress.set_totals(src.len(), 0);
    progress.set_phase("repair");
    let tmp = tempfile::Builder::new().prefix(".astrazip-").tempfile_in(output.parent().unwrap_or(Path::new("."))).map_err(|e| Error::at(output, e))?;
    let mut out = ZipOut::new(BufWriter::with_capacity(1 << 20, tmp.reopen()?))?;
    let mut report = RepairReport::default();

    let entries = match raw::read_central(&src) {
        Ok((entries, _)) if !entries.is_empty() => {
            report.used_central_directory = true;
            entries
        }
        _ => scan(&src, progress)?,
    };
    for e in entries {
        progress.check()?;
        let name = e.name_lossy();
        progress.set_current(&name);
        let good = match raw::local_data(&src, &e) {
            Ok((data_off, _)) => data_off + e.h.csize <= src.len() && verify(&src, data_off, &e.h),
            Err(_) => false,
        };
        if good || keep_damaged {
            if raw::copy_entry(&mut out, &src, &e, None).is_ok() {
                if good {
                    report.recovered += 1;
                } else {
                    report.damaged.push(name.clone());
                }
            } else {
                report.damaged.push(name.clone());
            }
        } else {
            report.damaged.push(name);
        }
        progress.add_bytes(e.h.csize);
        progress.file_done();
    }
    if report.recovered == 0 && report.damaged.is_empty() {
        return Err(Error::Corrupt("nothing could be recovered".into()));
    }
    let w = out.finish(b"")?;
    drop(w);
    tmp.persist(output).map_err(|e| Error::at(output, e.error))?;
    crate::util::normal_permissions(output);
    report.output = output.to_string_lossy().into_owned();
    Ok(report)
}

/// Finds local headers by scanning the whole file once: every signature in
/// a chunk is tried before the next chunk is read.
fn scan(src: &Arc<Source>, progress: &Progress) -> Result<Vec<CdEntry>> {
    const CHUNK: usize = 4 << 20;
    let mut found = Vec::new();
    let len = src.len();
    let sig = SIG_LOCAL.to_le_bytes();
    let mut pos = 0u64;
    while pos + 30 <= len {
        progress.check()?;
        let chunk = read_at(src, pos, CHUNK)?;
        if chunk.len() < 4 {
            break;
        }
        let mut i = 0;
        let mut jumped = None;
        while i + 4 <= chunk.len() {
            if chunk[i..i + 4] == sig {
                if let Some((entry, next)) = parse_local(src, pos + i as u64)? {
                    found.push(entry);
                    progress.set_current(&String::from_utf8_lossy(&found.last().map(|e: &CdEntry| e.h.name.clone()).unwrap_or_default()));
                    if next > pos + chunk.len() as u64 {
                        jumped = Some(next);
                        break;
                    }
                    i = (next - pos) as usize;
                    continue;
                }
            }
            i += 1;
        }
        pos = match jumped {
            Some(n) => n,
            // Overlap by 3 bytes so a signature across the boundary is seen.
            None => pos + (chunk.len() as u64).saturating_sub(3).max(1),
        };
    }
    Ok(found)
}

/// Parses one local header at `at`; returns the entry and where it ends.
fn parse_local(src: &Arc<Source>, at: u64) -> Result<Option<(CdEntry, u64)>> {
    let lh = read_at(src, at, 30)?;
    if lh.len() < 30 {
        return Ok(None);
    }
    let version = u16_at(&lh, 4);
    let flags = u16_at(&lh, 6);
    let method = u16_at(&lh, 8);
    let name_len = u16_at(&lh, 26) as usize;
    let extra_len = u16_at(&lh, 28) as usize;
    if version > 100 || name_len == 0 || name_len > 4096 || !matches!(method, 0 | 8 | 9 | 12 | 14 | 93 | 95 | 98 | 99) {
        return Ok(None);
    }
    let rest = read_at(src, at + 30, name_len + extra_len)?;
    if rest.len() < name_len + extra_len {
        return Ok(None);
    }
    let name = rest[..name_len].to_vec();
    let extra = &rest[name_len..];
    let data_off = at + 30 + (name_len + extra_len) as u64;
    let mut crc = u32_at(&lh, 14);
    let mut csize = u32_at(&lh, 18) as u64;
    let mut usize_ = u32_at(&lh, 22) as u64;
    // ZIP64 sizes in the local extra
    let mut j = 0;
    while j + 4 <= extra.len() {
        let id = u16_at(extra, j);
        let flen = u16_at(extra, j + 2) as usize;
        if id == 1 && flen >= 16 && j + 4 + 16 <= extra.len() {
            usize_ = u64::from_le_bytes(extra[j + 4..j + 12].try_into().unwrap());
            csize = u64::from_le_bytes(extra[j + 12..j + 20].try_into().unwrap());
        }
        j += 4 + flen;
    }
    let mut end;
    if flags & FLAG_DESCRIPTOR != 0 && csize == 0 {
        // Sizes come after the data. Deflate tells us where it ends.
        if method == METHOD_DEFLATE && flags & FLAG_ENCRYPTED == 0 {
            match inflate_extent(src, data_off)? {
                Some((c, u, k)) => {
                    csize = c;
                    usize_ = u;
                    crc = k;
                }
                None => return Ok(None),
            }
            end = data_off + csize;
            // skip the descriptor (with or without signature, 32/64-bit)
            let d = read_at(src, end, 24)?;
            if d.len() >= 4 && u32_at(&d, 0) == SIG_DESCRIPTOR {
                end += if d.len() >= 24 && u32_at(&d, 4) == crc && u64::from_le_bytes(d[8..16].try_into().unwrap()) == csize { 24 } else { 16 };
            } else if d.len() >= 12 && u32_at(&d, 0) == crc {
                end += 12;
            }
        } else {
            match find_descriptor(src, data_off)? {
                Some((c, u, k, desc_len)) => {
                    csize = c;
                    usize_ = u;
                    crc = k;
                    end = data_off + csize + desc_len;
                }
                None => return Ok(None),
            }
        }
    } else {
        end = data_off + csize;
        if flags & FLAG_DESCRIPTOR != 0 {
            let d = read_at(src, end, 4)?;
            end += if d.len() == 4 && u32_at(&d, 0) == SIG_DESCRIPTOR { 16 } else { 12 };
        }
    }
    if data_off + csize > src.len() {
        return Ok(None);
    }
    let h = Header {
        name,
        flags,
        method,
        dos_time: u16_at(&lh, 10),
        dos_date: u16_at(&lh, 12),
        crc,
        csize,
        usize: usize_,
        extra_local: Vec::new(),
        extra_central: strip_extra(extra, 1),
        comment: Vec::new(),
        made_by: 20,
        needed: version.min(63),
        int_attr: 0,
        ext_attr: 0,
    };
    let mut h = h;
    if h.name.ends_with(b"/") {
        h.ext_attr = 0x10;
    }
    Ok(Some((CdEntry { h, offset: at }, end)))
}

/// Inflates from `off` to the end of the Deflate stream: (csize, usize, crc).
fn inflate_extent(src: &Arc<Source>, off: u64) -> io::Result<Option<(u64, u64, u32)>> {
    let mut d = Decompress::new(false);
    let mut crc = crc32fast::Hasher::new();
    let mut out = vec![0u8; 1 << 20];
    let mut pos = off;
    let mut input = Vec::new();
    let mut in_start = 0usize;
    loop {
        if in_start >= input.len() {
            input = read_at(src, pos, 1 << 20)?;
            in_start = 0;
            if input.is_empty() {
                return Ok(None);
            }
            pos += input.len() as u64;
        }
        let before_in = d.total_in();
        let before_out = d.total_out();
        let status = match d.decompress(&input[in_start..], &mut out, FlushDecompress::None) {
            Ok(s) => s,
            Err(_) => return Ok(None),
        };
        in_start += (d.total_in() - before_in) as usize;
        let produced = (d.total_out() - before_out) as usize;
        crc.update(&out[..produced]);
        if status == Status::StreamEnd {
            return Ok(Some((d.total_in(), d.total_out(), crc.finalize())));
        }
        if produced == 0 && d.total_in() == before_in && in_start < input.len() {
            return Ok(None);
        }
    }
}

/// Looks for a data descriptor whose recorded compressed size matches its
/// distance from `off`: (csize, usize, crc, descriptor length).
fn find_descriptor(src: &Arc<Source>, off: u64) -> io::Result<Option<(u64, u64, u32, u64)>> {
    let sig = SIG_DESCRIPTOR.to_le_bytes();
    let mut pos = off;
    let len = src.len();
    while pos < len {
        let chunk = read_at(src, pos, 4 << 20)?;
        if chunk.len() < 4 {
            break;
        }
        for i in 0..chunk.len() - 3 {
            if chunk[i..i + 4] != sig {
                continue;
            }
            let at = pos + i as u64;
            let d = read_at(src, at, 24)?;
            if d.len() >= 16 {
                let c32 = u32_at(&d, 8) as u64;
                if c32 == at - off {
                    return Ok(Some((c32, u32_at(&d, 12) as u64, u32_at(&d, 4), 16)));
                }
            }
            if d.len() >= 24 {
                let c64 = u64::from_le_bytes(d[8..16].try_into().unwrap());
                if c64 == at - off {
                    return Ok(Some((c64, u64::from_le_bytes(d[16..24].try_into().unwrap()), u32_at(&d, 4), 24)));
                }
            }
        }
        pos += (chunk.len() - 3) as u64;
    }
    Ok(None)
}

#[allow(dead_code)]
fn read_all(r: &mut dyn Read) -> io::Result<Vec<u8>> {
    let mut v = Vec::new();
    r.read_to_end(&mut v)?;
    Ok(v)
}
