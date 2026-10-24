//! Reading a ZIP's central directory ourselves, to copy entries byte for byte
//! (no decompression, no re-encryption) into a new ZIP: that is how edits
//! (add, delete, rename, comment) stay fast and lossless.

use std::{
    io::{self, Read},
    sync::Arc,
};

use super::{strip_extra, Header, ZipOut, FLAG_UTF8, SIG_CENTRAL, SIG_EOCD, SIG_EOCD64, SIG_LOCAL, SIG_LOCATOR64};
use crate::{
    error::{Error, Result},
    source::Source,
};

#[derive(Debug, Clone)]
pub struct CdEntry {
    pub h: Header,
    /// Offset of the local header (already corrected for any prefix).
    pub offset: u64,
}

impl CdEntry {
    pub fn name_lossy(&self) -> String {
        decode_name(&self.h.name, self.h.flags & FLAG_UTF8 != 0)
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn u64_at(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

pub(crate) fn read_exact_at_pub(src: &Source, off: u64, buf: &mut [u8]) -> io::Result<()> {
    read_exact_at(src, off, buf)
}

fn read_exact_at(src: &Source, off: u64, buf: &mut [u8]) -> io::Result<()> {
    let mut done = 0;
    while done < buf.len() {
        let n = src.read_at(off + done as u64, &mut buf[done..])?;
        if n == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "unexpected end of file"));
        }
        done += n;
    }
    Ok(())
}

/// Parses the central directory. Returns entries in directory order (the
/// same order, and so the same indices, every reader uses) and the comment.
pub fn read_central(src: &Source) -> Result<(Vec<CdEntry>, Vec<u8>)> {
    read_central_full(src).map(|(e, c, _)| (e, c))
}

/// Like `read_central`, plus where the central directory starts (everything
/// from there to the end is the index; entries' data lies before it).
pub fn read_central_full(src: &Source) -> Result<(Vec<CdEntry>, Vec<u8>, u64)> {
    let len = src.len();
    let tail_len = len.min(65_557) as usize;
    let mut tail = vec![0u8; tail_len];
    read_exact_at(src, len - tail_len as u64, &mut tail)?;
    // The last record whose numbers add up wins: a "PK\x05\x06" inside the
    // archive comment must not be mistaken for the real end record.
    // Prefer the earliest record whose comment ends exactly at the end of the
    // file and whose directory checks out; then any record that checks out.
    let mut found = None;
    'search: for exact in [true, false] {
        let order: Vec<usize> = if exact { (0..tail_len.saturating_sub(21)).collect() } else { (0..tail_len.saturating_sub(21)).rev().collect() };
        for i in order {
            if u32_at(&tail, i) != SIG_EOCD {
                continue;
            }
            let end = i + 22 + u16_at(&tail, i + 20) as usize;
            if end > tail_len || (exact && end != tail_len) {
                continue;
            }
            if let Some(layout) = eocd_layout(src, &tail, i, len, tail_len)? {
                found = Some((i, layout));
                break 'search;
            }
        }
    }
    let (eocd_rel, (count, cd_size, cd_offset, actual_start)) = found.ok_or_else(|| Error::Corrupt("no end of central directory".into()))?;
    let e = &tail[eocd_rel..];
    let comment = e[22..22 + u16_at(e, 20) as usize].to_vec();
    let shift = actual_start as i128 - cd_offset as i128;
    if cd_size > len {
        return Err(Error::Corrupt("central directory size".into()));
    }
    let mut cd = vec![0u8; cd_size as usize];
    read_exact_at(src, actual_start, &mut cd)?;

    let mut out = Vec::with_capacity(count.min(1 << 20) as usize);
    let mut i = 0usize;
    while i + 46 <= cd.len() {
        if u32_at(&cd, i) != SIG_CENTRAL {
            return Err(Error::Corrupt("bad central directory entry".into()));
        }
        let name_len = u16_at(&cd, i + 28) as usize;
        let extra_len = u16_at(&cd, i + 30) as usize;
        let comment_len = u16_at(&cd, i + 32) as usize;
        let end = i + 46 + name_len + extra_len + comment_len;
        if end > cd.len() {
            return Err(Error::Corrupt("truncated central directory".into()));
        }
        let name = cd[i + 46..i + 46 + name_len].to_vec();
        let extra = &cd[i + 46 + name_len..i + 46 + name_len + extra_len];
        let mut usize_ = u32_at(&cd, i + 24) as u64;
        let mut csize = u32_at(&cd, i + 20) as u64;
        let mut offset = u32_at(&cd, i + 42) as u64;
        // ZIP64 extra: only the fields that overflowed, in this order.
        let mut j = 0;
        while j + 4 <= extra.len() {
            let id = u16_at(extra, j);
            let flen = u16_at(extra, j + 2) as usize;
            if id == 1 {
                let f = &extra[j + 4..(j + 4 + flen).min(extra.len())];
                let mut k = 0;
                if usize_ == 0xFFFF_FFFF && k + 8 <= f.len() {
                    usize_ = u64_at(f, k);
                    k += 8;
                }
                if csize == 0xFFFF_FFFF && k + 8 <= f.len() {
                    csize = u64_at(f, k);
                    k += 8;
                }
                if offset == 0xFFFF_FFFF && k + 8 <= f.len() {
                    offset = u64_at(f, k);
                }
            }
            j += 4 + flen;
        }
        let h = Header {
            name,
            flags: u16_at(&cd, i + 8),
            method: u16_at(&cd, i + 10),
            dos_time: u16_at(&cd, i + 12),
            dos_date: u16_at(&cd, i + 14),
            crc: u32_at(&cd, i + 16),
            csize,
            usize: usize_,
            extra_local: Vec::new(),
            extra_central: strip_extra(extra, 1),
            comment: cd[i + 46 + name_len + extra_len..end].to_vec(),
            made_by: u16_at(&cd, i + 4),
            needed: u16_at(&cd, i + 6).min(63),
            int_attr: u16_at(&cd, i + 36),
            ext_attr: u32_at(&cd, i + 38),
        };
        let offset = (offset as i128 + shift).max(0) as u64;
        out.push(CdEntry { h, offset });
        i = end;
    }
    Ok((out, comment, actual_start))
}

/// Reads the EOCD at `tail[i]` (and its ZIP64 record) and checks that the
/// central directory it describes really starts with an entry:
/// (count, cd size, declared cd offset, actual cd start).
fn eocd_layout(src: &Source, tail: &[u8], i: usize, len: u64, tail_len: usize) -> Result<Option<(u64, u64, u64, u64)>> {
    let eocd_pos = len - tail_len as u64 + i as u64;
    let e = &tail[i..];
    let mut count = u16_at(e, 10) as u64;
    let mut cd_size = u32_at(e, 12) as u64;
    let mut cd_offset = u32_at(e, 16) as u64;
    let mut cd_end = eocd_pos;
    if eocd_pos >= 20 {
        let mut loc = [0u8; 20];
        read_exact_at(src, eocd_pos - 20, &mut loc)?;
        if u32_at(&loc, 0) == SIG_LOCATOR64 {
            let declared = u64_at(&loc, 8);
            // With a prefix (self-extractor) the declared offset is off; the
            // record sits 56 bytes before the locator in a plain writer.
            for pos in [declared, (eocd_pos - 20).saturating_sub(56)] {
                let mut z = [0u8; 56];
                if pos + 56 <= len && read_exact_at(src, pos, &mut z).is_ok() && u32_at(&z, 0) == SIG_EOCD64 {
                    count = u64_at(&z, 32);
                    cd_size = u64_at(&z, 40);
                    cd_offset = u64_at(&z, 48);
                    cd_end = pos;
                    break;
                }
            }
        }
    }
    let Some(start) = cd_end.checked_sub(cd_size) else { return Ok(None) };
    if count == 0 {
        return Ok(Some((0, cd_size, cd_offset, start)));
    }
    // Each entry is at least 46 bytes.
    if cd_size < count.saturating_mul(46) {
        return Ok(None);
    }
    let mut sig = [0u8; 4];
    if read_exact_at(src, start, &mut sig).is_err() || u32::from_le_bytes(sig) != SIG_CENTRAL {
        return Ok(None);
    }
    Ok(Some((count, cd_size, cd_offset, start)))
}

/// Offset of the entry's data and its local extra field (ZIP64 removed).
pub fn local_data(src: &Source, e: &CdEntry) -> Result<(u64, Vec<u8>)> {
    let mut lh = [0u8; 30];
    read_exact_at(src, e.offset, &mut lh)?;
    if u32_at(&lh, 0) != SIG_LOCAL {
        return Err(Error::Corrupt(format!("{}: local header missing", e.name_lossy())));
    }
    let n = u16_at(&lh, 26) as u64;
    let x = u16_at(&lh, 28) as usize;
    let mut extra = vec![0u8; x];
    read_exact_at(src, e.offset + 30 + n, &mut extra)?;
    Ok((e.offset + 30 + n + x as u64, strip_extra(&extra, 1)))
}

/// Reader over `len` bytes of `src` from `off`.
pub struct RangeReader {
    src: Arc<Source>,
    pos: u64,
    end: u64,
}

impl RangeReader {
    pub fn new(src: Arc<Source>, off: u64, len: u64) -> Self {
        RangeReader { src, pos: off, end: off + len }
    }
}

impl Read for RangeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let max = (self.end - self.pos).min(buf.len() as u64) as usize;
        if max == 0 {
            return Ok(0);
        }
        let n = self.src.read_at(self.pos, &mut buf[..max])?;
        self.pos += n as u64;
        Ok(n)
    }
}

/// Copies an entry as-is into `out`, optionally under a new name.
pub fn copy_entry<W: io::Write + io::Seek>(out: &mut ZipOut<W>, src: &Arc<Source>, e: &CdEntry, new_name: Option<&str>) -> Result<()> {
    let (data_off, extra_local) = local_data(src, e)?;
    let mut h = e.h.clone();
    h.extra_local = extra_local;
    if let Some(name) = new_name {
        h.name = name.as_bytes().to_vec();
        if !name.is_ascii() {
            h.flags |= FLAG_UTF8;
        }
        // An Info-ZIP Unicode-path field would still carry the old name.
        h.extra_local = strip_extra(&h.extra_local, 0x7075);
        h.extra_central = strip_extra(&h.extra_central, 0x7075);
    }
    let mut r = RangeReader::new(Arc::clone(src), data_off, e.h.csize);
    out.add(h, &mut r).map_err(Error::from_io)
}

/// Decodes a ZIP name: UTF-8 when flagged (or valid), else IBM code page 437.
pub fn decode_name(raw: &[u8], utf8: bool) -> String {
    if utf8 {
        return String::from_utf8_lossy(raw).into_owned();
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        if raw.is_ascii() {
            return s.to_string();
        }
    }
    raw.iter().map(|&b| if b < 0x80 { b as char } else { CP437_HIGH[(b - 0x80) as usize] }).collect()
}

const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó',
    'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼',
    '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ',
    'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', ' ',
];
