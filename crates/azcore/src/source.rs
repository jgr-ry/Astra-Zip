//! Random-access sources for archive readers.
//!
//! `PosReader` reads with explicit offsets (pread / seek_read), so clones
//! share one open file yet each has its own cursor: several threads can pull
//! different ZIP entries from the same archive at once. It also stitches
//! split volumes (`x.zip.001`, `.002`…) into one virtual file.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::error::{Error, Result};

struct Part {
    /// None: the piece is gone (used up by a space-saving extraction).
    file: Option<File>,
    start: u64,
    len: u64,
    /// How much of `len` is really on the disk; past it, a space-saving
    /// extraction already gave the bytes back (they come from `tail`, or read
    /// as zeros: nothing reads them).
    phys: u64,
}

pub struct Source {
    parts: Vec<Part>,
    len: u64,
    paths: Vec<PathBuf>,
    /// Saved copies of index ranges (logical offset, bytes) for archives that
    /// were shortened from their end.
    tail: Vec<(u64, Vec<u8>)>,
}

impl Source {
    /// Opens a file, or every volume when `path` is the first of a split set.
    pub fn open(path: &Path) -> Result<Arc<Source>> {
        let paths = volume_set(path);
        let mut parts = Vec::with_capacity(paths.len());
        let mut start = 0;
        for p in &paths {
            let file = File::open(p).map_err(|e| Error::at(p, e))?;
            let len = file.metadata().map_err(|e| Error::at(p, e))?.len();
            parts.push(Part { file: Some(file), start, len, phys: len });
            start += len;
        }
        Ok(Arc::new(Source { parts, len: start, paths, tail: Vec::new() }))
    }

    /// Opens an archive a space-saving extraction has partly used up: each
    /// volume keeps its original length (`len`), whatever is left of it on
    /// the disk, and `tail` supplies the saved index.
    pub fn open_consumed(volumes: &[(PathBuf, u64)], tail: Vec<(u64, Vec<u8>)>) -> Result<Arc<Source>> {
        let mut parts = Vec::with_capacity(volumes.len());
        let mut start = 0;
        for (p, len) in volumes {
            let file = match File::open(p) {
                Ok(f) => Some(f),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(Error::at(p, e)),
            };
            let phys = match &file {
                Some(f) => f.metadata().map_err(|e| Error::at(p, e))?.len().min(*len),
                None => 0,
            };
            parts.push(Part { file, start, len: *len, phys });
            start += len;
        }
        let paths = volumes.iter().map(|(p, _)| p.clone()).collect();
        Ok(Arc::new(Source { parts, len: start, paths, tail }))
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn volumes(&self) -> usize {
        self.parts.len()
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn read_at(&self, mut offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        if offset >= self.len || buf.is_empty() {
            return Ok(0);
        }
        let idx = match self.parts.binary_search_by(|p| {
            if offset < p.start {
                std::cmp::Ordering::Greater
            } else if offset >= p.start + p.len {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(i) => i,
            Err(_) => return Ok(0),
        };
        let part = &self.parts[idx];
        let logical = offset;
        offset -= part.start;
        if offset < part.phys {
            if let Some(file) = &part.file {
                let max = (part.phys - offset).min(buf.len() as u64) as usize;
                return pread(file, &mut buf[..max], offset);
            }
        }
        // Given back already: the saved index, or zeros up to it.
        let max = (part.len - offset).min(buf.len() as u64) as usize;
        for (at, bytes) in &self.tail {
            let end = at + bytes.len() as u64;
            if logical >= *at && logical < end {
                let n = ((end - logical) as usize).min(max);
                let from = (logical - at) as usize;
                buf[..n].copy_from_slice(&bytes[from..from + n]);
                return Ok(n);
            }
        }
        let next = self.tail.iter().map(|(at, _)| *at).filter(|at| *at > logical).min().map_or(max, |at| ((at - logical) as usize).min(max));
        buf[..next].fill(0);
        Ok(next)
    }

    pub fn reader(self: &Arc<Self>) -> PosReader {
        PosReader { src: Arc::clone(self), pos: 0 }
    }
}

#[cfg(unix)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    use std::os::unix::fs::FileExt;
    f.read_at(buf, off)
}

#[cfg(windows)]
fn pread(f: &File, buf: &mut [u8], off: u64) -> io::Result<usize> {
    use std::os::windows::fs::FileExt;
    f.seek_read(buf, off)
}

/// A cursor over a shared `Source`. Cheap to clone; each clone seeks alone.
#[derive(Clone)]
pub struct PosReader {
    src: Arc<Source>,
    pos: u64,
}

impl Read for PosReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.src.read_at(self.pos, buf)?;
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for PosReader {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new = match pos {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.src.len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = new as u64;
        Ok(self.pos)
    }
}

/// For "x.zip.001" returns [.001, .002, …] while they exist; else [path].
pub fn volume_set(path: &Path) -> Vec<PathBuf> {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let Some((head, tail)) = name.rsplit_once('.') else {
        return vec![path.to_path_buf()];
    };
    if tail.len() != 3 || !tail.bytes().all(|b| b.is_ascii_digit()) {
        return vec![path.to_path_buf()];
    }
    let start: u32 = tail.parse().unwrap_or(1);
    if start != 1 {
        // Opening ".003" means the set, from its first part.
        let first = path.with_file_name(format!("{head}.001"));
        if first.exists() {
            return volume_set(&first);
        }
        return vec![path.to_path_buf()];
    }
    let mut out = Vec::new();
    for i in 1..=999u32 {
        let p = path.with_file_name(format!("{head}.{i:03}"));
        if !p.exists() {
            break;
        }
        out.push(p);
    }
    if out.is_empty() {
        out.push(path.to_path_buf());
    }
    out
}

/// A plain sequential reader over the whole source (for stream formats).
pub struct StreamReader {
    inner: PosReader,
}

impl StreamReader {
    pub fn new(src: &Arc<Source>) -> Self {
        Self { inner: src.reader() }
    }
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}
