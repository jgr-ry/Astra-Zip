//! The shared reader for the simpler formats (ISO, CAB, ARJ, LZH, UUE): each
//! one only lists its entries and opens one entry's data; extracting,
//! testing and previewing are the same for all of them.

use std::{io::Read, path::Path};

use super::{drain, map_read_error, read_limited, write_file, Ctx, Plan, Reader, TestFailure, TestReport};
use crate::{
    entry::{ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    progress::Progress,
};

/// What a simple format implements.
pub(crate) trait Container: Send {
    fn format(&self) -> Format;
    /// Every entry, with `index` equal to its position.
    fn entries(&self) -> &[Entry];
    /// Size of the archive on disk.
    fn archive_size(&self) -> u64;
    /// The data of one file entry, decompressed. A checksum mismatch must
    /// surface as an `io::ErrorKind::InvalidData` error at the end of the stream.
    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>>;
    /// Extra facts for the info panel (solid, comment, methods).
    fn adjust_info(&self, _info: &mut ArchiveInfo) {}
}

pub(crate) struct Generic<C: Container> {
    inner: C,
    path: String,
}

impl<C: Container> Generic<C> {
    pub fn new(inner: C, path: &Path) -> Self {
        Generic { inner, path: path.to_string_lossy().into_owned() }
    }
}

impl<C: Container> Reader for Generic<C> {
    fn format(&self) -> Format {
        self.inner.format()
    }

    fn entries(&self) -> &[Entry] {
        self.inner.entries()
    }

    fn info(&self) -> ArchiveInfo {
        let mut info = ArchiveInfo::from_entries(self.inner.format(), &self.path, self.inner.archive_size(), self.inner.entries());
        self.inner.adjust_info(&mut info);
        info
    }

    fn set_password(&mut self, _password: Option<String>) -> Result<()> {
        Ok(())
    }

    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
        let wanted: Vec<usize> = (0..self.inner.entries().len()).filter(|i| plan.get(*i).is_some_and(|t| !t.is_dir)).collect();
        for i in wanted {
            ctx.progress.check()?;
            let Some(t) = plan.get(i) else { continue };
            let res = match self.inner.open(i) {
                Ok(mut data) => write_file(t, &mut data, ctx),
                Err(e) => Err(e),
            };
            match res {
                Ok(()) => {}
                // One damaged file doesn't stop the others, as in the other formats.
                Err(Error::Corrupt(m)) => ctx.report.lock().warnings.push(m),
                Err(Error::Unsupported(m)) => {
                    let mut r = ctx.report.lock();
                    r.warnings.push(format!("{}: {m}", t.archive_path));
                    r.skipped += 1;
                }
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        let mut report = TestReport::default();
        let files: Vec<(usize, String)> = self.inner.entries().iter().filter(|e| !e.is_dir && !e.is_symlink).map(|e| (e.index, e.path.clone())).collect();
        for (i, name) in files {
            progress.check()?;
            progress.set_current(&name);
            let res = self.inner.open(i).and_then(|mut d| drain(&mut d, progress).map_err(|e| map_read_error(e, &name)));
            match res {
                Ok(n) => {
                    report.ok += 1;
                    report.bytes += n;
                }
                Err(Error::Corrupt(m) | Error::Unsupported(m)) => report.failed.push(TestFailure { path: name, error: m }),
                Err(e) => return Err(e),
            }
            progress.file_done();
        }
        Ok(report)
    }

    fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
        let name = self.inner.entries().get(index).map(|e| e.path.clone()).ok_or_else(|| Error::Other("no such entry".into()))?;
        let mut d = self.inner.open(index)?;
        read_limited(&mut d, limit).map_err(|e| map_read_error(e, &name))
    }
}

/// Builds the parent folders missing from a list of entries (some formats
/// only store files), keeping `index` equal to the position.
pub(crate) fn add_missing_dirs(entries: &mut Vec<Entry>) {
    use std::collections::HashSet;
    let mut have: HashSet<String> = entries.iter().filter(|e| e.is_dir).map(|e| e.path.clone()).collect();
    let mut extra = Vec::new();
    for e in entries.iter() {
        let mut p = e.path.as_str();
        while let Some((parent, _)) = p.rsplit_once('/') {
            if have.insert(parent.to_string()) {
                extra.push(parent.to_string());
            }
            p = parent;
        }
    }
    for path in extra {
        let index = entries.len();
        entries.push(Entry { index, path, is_dir: true, size: 0, packed: None, modified: None, crc32: None, method: None, encrypted: false, is_symlink: false, mode: None });
    }
}

/// Names from formats with no encoding flag (ARJ, LZH, CAB): UTF-8 when the
/// bytes are valid UTF-8 (Unix tools store names as they are), else the
/// Windows ANSI code page (1252) or the DOS one (437).
pub(crate) fn legacy_name(raw: &[u8], ansi: bool) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.to_string();
    }
    if !ansi {
        return crate::zipw::raw::decode_name(raw, false);
    }
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{9D}', 'ž', 'Ÿ',
    ];
    raw.iter().map(|&b| if (0x80..0xA0).contains(&b) { HIGH[(b - 0x80) as usize] } else { b as char }).collect()
}

/// Reads as much of `buf` as the source has at `pos`.
pub(crate) fn read_at_most(src: &crate::source::Source, pos: u64, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        let got = src.read_at(pos + n as u64, &mut buf[n..])?;
        if got == 0 {
            break;
        }
        n += got;
    }
    Ok(n)
}

/// A reader that checks a CRC-32 when it reaches the end.
#[allow(dead_code)] // for the CAB/ARJ/LZH readers
pub(crate) struct Crc32Check<R> {
    inner: R,
    hasher: crc32fast::Hasher,
    expected: u32,
    remaining: u64,
}

#[allow(dead_code)]
impl<R: Read> Crc32Check<R> {
    pub fn new(inner: R, size: u64, expected: u32) -> Self {
        Crc32Check { inner, hasher: crc32fast::Hasher::new(), expected, remaining: size }
    }
}

impl<R: Read> Read for Crc32Check<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.remaining == 0 {
            let got = std::mem::take(&mut self.hasher).finalize();
            self.hasher = crc32fast::Hasher::new();
            if got != self.expected {
                self.expected = got; // report once
                return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "CRC mismatch"));
            }
            return Ok(0);
        }
        let want = buf.len().min(self.remaining.min(usize::MAX as u64) as usize);
        let n = self.inner.read(&mut buf[..want])?;
        if n == 0 {
            return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the data ends early"));
        }
        self.hasher.update(&buf[..n]);
        self.remaining -= n as u64;
        Ok(n)
    }
}
