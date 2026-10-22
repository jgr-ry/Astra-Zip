//! LZH / LHA archives (LHarc, LHA, LHa for UNIX, PMarc, LArc), through the
//! `delharc` crate: header levels 0–3, methods lh0–lh7, lhx, lz4/lz5/lzs and
//! pm0–pm2. Listing walks the headers once and remembers where each file's
//! data starts, so opening an entry seeks straight to it.

use std::{
    io::{self, Cursor, Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

use delharc::{decode::DecoderAny, CompressionMethod, LhaDecodeReader, LhaHeader};

use super::{
    generic::{add_missing_dirs, legacy_name, Container, Generic},
    Reader,
};
use crate::{
    entry::{normalize_path, Entry},
    error::{Error, Result},
    format::Format,
    source::{PosReader, Source},
};

const MAX_ENTRIES: usize = 1_000_000;
/// Extra header types holding the file name and its folder.
const EXT_FILENAME: u8 = 0x01;
const EXT_PATH: u8 = 0x02;

struct Item {
    header: LhaHeader,
    data_off: u64,
    /// Unix symbolic links are stored as "name|target".
    link: Option<String>,
}

struct Lzh {
    src: Arc<Source>,
    entries: Vec<Entry>,
    /// Indexed like `entries`; folders added afterwards have none.
    items: Vec<Item>,
}

pub(crate) fn open(src: Arc<Source>, path: &Path) -> Result<Box<dyn Reader>> {
    Ok(Box::new(Generic::new(Lzh::open(src)?, path)))
}

fn header_error(e: impl std::fmt::Display) -> Error {
    Error::Corrupt(format!("LZH: {e}"))
}

impl Lzh {
    fn open(src: Arc<Source>) -> Result<Self> {
        let mut entries = Vec::new();
        let mut items = Vec::new();
        let mut r = src.reader();
        let mut pos = 0u64;
        loop {
            r.seek(SeekFrom::Start(pos))?;
            let header = match LhaHeader::read(&mut r) {
                Ok(Some(h)) => h,
                // A zero byte (or the end of the file) ends the archive.
                Ok(None) => break,
                Err(delharc::LhaError::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof && !entries.is_empty() => {
                    return Err(Error::Corrupt("LZH: the archive ends inside a header".into()));
                }
                Err(e) => return Err(header_error(e)),
            };
            let data_off = r.stream_position()?;
            pos = data_off.checked_add(header.compressed_size).filter(|end| *end <= src.len()).ok_or_else(|| header_error("a file's data runs past the end of the archive"))?;
            if entries.len() >= MAX_ENTRIES {
                return Err(header_error("too many entries"));
            }
            let (raw, link) = raw_name(&header);
            let path = normalize_path(&raw);
            if path.is_empty() {
                continue;
            }
            let is_dir = link.is_none() && header.is_directory();
            let method = String::from_utf8_lossy(&header.compression).into_owned();
            let modified = timestamp(&header);
            let mode = header.parse_unix_permissions().map(|p| p.bits() as u32 & 0o7777).filter(|m| *m & 0o777 != 0);
            entries.push(Entry {
                index: entries.len(),
                path,
                is_dir,
                size: if is_dir { 0 } else { link.as_ref().map_or(header.original_size, |l| l.len() as u64) },
                packed: if is_dir { None } else { Some(header.compressed_size) },
                modified,
                crc32: None,
                method: if is_dir { None } else { Some(method) },
                encrypted: false,
                is_symlink: link.is_some(),
                mode,
            });
            items.push(Item { header, data_off, link });
        }
        if entries.is_empty() && pos == 0 {
            return Err(Error::NotAnArchive);
        }
        add_missing_dirs(&mut entries);
        Ok(Lzh { src, entries, items })
    }
}

/// The stored name as text, plus the link target for Unix symbolic links.
/// LHA has no encoding flag: DOS archives (level 0, or made on MS-DOS) get
/// code page 437, the rest the Windows one. Japanese Shift-JIS names are not
/// decoded as such (no table here): they stay unique, just not readable.
fn raw_name(h: &LhaHeader) -> (String, Option<String>) {
    let mut dir: Vec<u8> = Vec::new();
    let mut file: Option<Vec<u8>> = None;
    for ext in h.iter_extra() {
        match ext {
            [EXT_FILENAME, data @ ..] => file = Some(data.to_vec()),
            [EXT_PATH, data @ ..] => {
                // Folders are separated by 0xFF.
                dir = data.iter().map(|&b| if b == 0xFF { b'/' } else { b }).collect();
            }
            _ => {}
        }
    }
    // Level 0/1 keep the name in the header itself (level 1 may add the
    // folder in an extra header); an Amiga comment can follow a NUL.
    let file = file.unwrap_or_else(|| h.filename.split(|b| *b == 0).next().unwrap_or_default().iter().map(|&b| if b == 0xFF { b'/' } else { b }).collect());
    let mut name = dir;
    if !name.is_empty() && !file.is_empty() && !name.ends_with(b"/") {
        name.push(b'/');
    }
    name.extend_from_slice(&file);
    // Trailing NULs some archivers pad names with.
    while name.last() == Some(&0) {
        name.pop();
    }
    let unix = h.os_type == b'U';
    let ansi = h.level > 0 && h.os_type != b'M';
    let decode = |b: &[u8]| legacy_name(b, ansi);
    if unix {
        if let Some(bar) = name.iter().position(|b| *b == b'|') {
            let target = decode(&name[bar + 1..]);
            if !target.is_empty() {
                return (decode(&name[..bar]), Some(target));
            }
        }
    }
    (decode(&name), None)
}

fn timestamp(h: &LhaHeader) -> Option<i64> {
    match h.parse_last_modified() {
        delharc::TimestampResult::Utc(t) => Some(t.timestamp()),
        // MS-DOS times are local.
        delharc::TimestampResult::Naive(t) => Some(t.and_utc().timestamp() - crate::util::local_offset().whole_seconds() as i64),
        delharc::TimestampResult::None => None,
    }
}

impl Container for Lzh {
    fn format(&self) -> Format {
        Format::Lzh
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn archive_size(&self) -> u64 {
        self.src.len()
    }

    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>> {
        let it = self.items.get(index).ok_or_else(|| Error::Other("no such entry".into()))?;
        if let Some(link) = &it.link {
            return Ok(Box::new(Cursor::new(link.clone().into_bytes())));
        }
        let h = &it.header;
        let method = String::from_utf8_lossy(&h.compression).into_owned();
        if !matches!(h.compression_method(), Ok(m) if m != CompressionMethod::Lhd) {
            return Err(Error::Unsupported(format!("LZH method {method}")));
        }
        let mut r = self.src.reader();
        r.seek(SeekFrom::Start(it.data_off))?;
        let decoder = DecoderAny::new_from_header(h, r);
        if !decoder.is_supported() {
            return Err(Error::Unsupported(format!("LZH method {method}")));
        }
        let mut lha = LhaDecodeReader::default();
        lha.begin_with_header_and_decoder(h.clone(), decoder);
        Ok(Box::new(Checked { inner: lha, done: false }))
    }
}

/// Checks the CRC-16 once every byte has been read.
struct Checked {
    inner: LhaDecodeReader<PosReader>,
    done: bool,
}

impl Read for Checked {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.done || buf.is_empty() {
            return Ok(0);
        }
        if self.inner.is_empty() {
            self.done = true;
            if !self.inner.crc_is_ok() {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "CRC mismatch"));
            }
            return Ok(0);
        }
        // delharc fails on damaged data with errors of its own kinds; they are all bad data here.
        self.inner.read(buf).map_err(|e| {
            if e.kind() == io::ErrorKind::InvalidData || e.kind() == io::ErrorKind::UnexpectedEof {
                e
            } else {
                io::Error::new(io::ErrorKind::InvalidData, e.to_string())
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        // LHa for UNIX stores symbolic links as "name|target".
        let link = LhaHeader { level: 1, os_type: b'U', compression: *b"-lhd-", filename: b"dir\\link|../target".to_vec().into(), ..Default::default() };
        assert_eq!(raw_name(&link), ("dir\\link".into(), Some("../target".into())));
        // Level 2: folder (0xFF-separated) and name in extra headers.
        let h = LhaHeader { level: 2, os_type: b'w', first_header_len: 8, extra_headers: b"\x01a.txt\x06\x00\x02d\xffe\x00\x00".to_vec().into(), ..Default::default() };
        assert_eq!(raw_name(&h), ("d/e/a.txt".into(), None));
        // No UTF-8: the DOS code page on level 0, Windows 1252 elsewhere.
        let dos = LhaHeader { level: 0, filename: b"caf\x82".to_vec().into(), ..Default::default() };
        assert_eq!(raw_name(&dos).0, "café");
        let win = LhaHeader { level: 1, os_type: b'W', filename: b"caf\xe9".to_vec().into(), ..Default::default() };
        assert_eq!(raw_name(&win).0, "café");
    }
}
