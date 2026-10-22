//! uuencoded / xxencoded / "begin-base64" files (.uue, .uu, .xxe), the way
//! files used to travel in e-mails and newsgroups. One text file can carry
//! several encoded files, each between a "begin" and an "end" line.

use std::{
    io::{BufRead, BufReader, Cursor, Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

use super::{
    generic::{Container, Generic},
    Reader,
};
use crate::{
    entry::Entry,
    error::{Error, Result},
    format::Format,
    source::Source,
};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Uu,
    Xx,
    Base64,
}

const XX: &[u8; 64] = b"+-0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Where the first "begin" line of an encoded file is, if any.
pub(crate) fn find_begin(text: &[u8]) -> Option<usize> {
    let mut at = 0;
    for line in text.split(|b| *b == b'\n') {
        if parse_begin(line).is_some() {
            return Some(at);
        }
        at += line.len() + 1;
    }
    None
}

/// "begin 644 name" or "begin-base64 644 name" → (base64?, name).
fn parse_begin(line: &[u8]) -> Option<(bool, String)> {
    let line = std::str::from_utf8(line).ok()?.trim_end_matches(['\r', '\n']);
    let (b64, rest) = if let Some(r) = line.strip_prefix("begin-base64 ") { (true, r) } else { (false, line.strip_prefix("begin ")?) };
    let (mode, name) = rest.split_once(' ')?;
    if !(3..=4).contains(&mode.len()) || !mode.bytes().all(|b| (b'0'..=b'7').contains(&b)) || name.trim().is_empty() {
        return None;
    }
    Some((b64, name.trim().to_string()))
}

struct Section {
    kind: Kind,
    /// Offset of the first data line and of the "end" line.
    start: u64,
    end: u64,
}

struct Uue {
    src: Arc<Source>,
    entries: Vec<Entry>,
    sections: Vec<Section>,
}

pub(crate) fn open(src: Arc<Source>, path: &Path) -> Result<Box<dyn Reader>> {
    let mut r = BufReader::with_capacity(256 * 1024, src.reader());
    let mut entries = Vec::new();
    let mut sections = Vec::new();
    let mut offset = 0u64;
    let mut line = Vec::new();
    // (kind decided on the first data line, name, start, decoded size)
    let mut open: Option<(Option<Kind>, bool, String, u64, u64)> = None;
    loop {
        line.clear();
        let n = r.read_until(b'\n', &mut line)?;
        if n == 0 {
            break;
        }
        let here = offset;
        offset += n as u64;
        let text = trim_eol(&line);
        if let Some((kind, b64, name, start, size)) = open.as_mut() {
            let is_end = if *b64 { text == b"====" } else { text == b"end" };
            if is_end {
                let kind = kind.unwrap_or(if *b64 { Kind::Base64 } else { Kind::Uu });
                push_entry(&mut entries, name, *size);
                sections.push(Section { kind, start: *start, end: here });
                open = None;
                continue;
            }
            if text.is_empty() {
                continue;
            }
            let k = *kind.get_or_insert_with(|| if *b64 { Kind::Base64 } else { guess_kind(text) });
            *size += line_size(k, text);
            continue;
        }
        if let Some((b64, name)) = parse_begin(text) {
            open = Some((None, b64, name, offset, 0));
        }
    }
    // A last file without its "end" line still counts (truncated posts are common).
    if let Some((kind, b64, name, start, size)) = open {
        push_entry(&mut entries, &name, size);
        sections.push(Section { kind: kind.unwrap_or(if b64 { Kind::Base64 } else { Kind::Uu }), start, end: offset });
    }
    if entries.is_empty() {
        return Err(Error::NotAnArchive);
    }
    Ok(Box::new(Generic::new(Uue { src, entries, sections }, path)))
}

fn push_entry(entries: &mut Vec<Entry>, name: &str, size: u64) {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut path = crate::paths::sanitize_component(base).unwrap_or_else(|| format!("file{}", entries.len() + 1));
    // Two files with one name: keep both.
    if entries.iter().any(|e: &Entry| e.path == path) {
        path = format!("{}_{path}", entries.len() + 1);
    }
    entries.push(Entry {
        index: entries.len(),
        path,
        is_dir: false,
        size,
        packed: None,
        modified: None,
        crc32: None,
        method: Some("UUE".into()),
        encrypted: false,
        is_symlink: false,
        mode: None,
    });
}

fn trim_eol(l: &[u8]) -> &[u8] {
    let mut l = l;
    while let Some((last, rest)) = l.split_last() {
        if *last == b'\n' || *last == b'\r' {
            l = rest;
        } else {
            break;
        }
    }
    l
}

/// xxencode's full-line length character is 'h'; uuencode's is 'M'.
fn guess_kind(line: &[u8]) -> Kind {
    if line.iter().all(|b| (32..=96).contains(b)) {
        Kind::Uu
    } else {
        Kind::Xx
    }
}

fn value(kind: Kind, c: u8) -> Option<u8> {
    match kind {
        Kind::Uu => (32..=96).contains(&c).then_some((c - 32) & 63),
        Kind::Xx => XX.iter().position(|x| *x == c).map(|p| p as u8),
        Kind::Base64 => B64.iter().position(|x| *x == c).map(|p| p as u8),
    }
}

fn line_size(kind: Kind, line: &[u8]) -> u64 {
    match kind {
        Kind::Base64 => {
            let chars = line.iter().filter(|c| **c != b'=').count() as u64;
            chars * 3 / 4
        }
        _ => line.first().and_then(|c| value(kind, *c)).unwrap_or(0) as u64,
    }
}

fn decode_line(kind: Kind, line: &[u8], out: &mut Vec<u8>) -> std::io::Result<()> {
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "invalid encoded line");
    match kind {
        Kind::Base64 => {
            let mut acc = 0u32;
            let mut bits = 0;
            for &c in line {
                if c == b'=' {
                    break;
                }
                let v = value(kind, c).ok_or_else(bad)?;
                acc = (acc << 6) | v as u32;
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push((acc >> bits) as u8);
                }
            }
        }
        _ => {
            let Some((&first, rest)) = line.split_first() else { return Ok(()) };
            let n = value(kind, first).ok_or_else(bad)? as usize;
            let mut got = Vec::with_capacity(n + 3);
            for chunk in rest.chunks(4) {
                if got.len() >= n {
                    break;
                }
                let mut v = [0u8; 4];
                for (i, c) in chunk.iter().enumerate() {
                    // Some encoders trim trailing spaces (value 0).
                    v[i] = value(kind, *c).ok_or_else(bad)?;
                }
                got.push((v[0] << 2) | (v[1] >> 4));
                got.push((v[1] << 4) | (v[2] >> 2));
                got.push((v[2] << 6) | v[3]);
            }
            if got.len() < n {
                return Err(bad());
            }
            out.extend_from_slice(&got[..n]);
        }
    }
    Ok(())
}

impl Container for Uue {
    fn format(&self) -> Format {
        Format::Uue
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn archive_size(&self) -> u64 {
        self.src.len()
    }

    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>> {
        let s = self.sections.get(index).ok_or_else(|| Error::Other("no such entry".into()))?;
        let mut r = self.src.reader();
        r.seek(SeekFrom::Start(s.start))?;
        let r = BufReader::new(r.take(s.end - s.start));
        let mut out = Vec::with_capacity(self.entries[index].size as usize);
        for line in r.split(b'\n') {
            let line = line?;
            let line = trim_eol(&line);
            if line.is_empty() {
                continue;
            }
            decode_line(s.kind, line, &mut out)?;
        }
        Ok(Box::new(Cursor::new(out)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_uu_and_base64() {
        // "Cat" uuencoded and base64-encoded.
        let mut out = Vec::new();
        decode_line(Kind::Uu, b"#0V%T", &mut out).unwrap();
        assert_eq!(out, b"Cat");
        out.clear();
        decode_line(Kind::Base64, b"Q2F0", &mut out).unwrap();
        assert_eq!(out, b"Cat");
        assert_eq!(find_begin(b"hello\nbegin 644 a.txt\n#0V%T\n`\nend\n"), Some(6));
        assert_eq!(find_begin(b"begin here we go\n"), None);
    }
}
