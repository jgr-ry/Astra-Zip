//! Splitting a file into volumes (`name.001`, `name.002`…) and joining them.
//! The same scheme 7-Zip uses, so either tool reads the other's pieces.

use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use crate::{
    error::{Error, Result},
    progress::Progress,
};

/// Splits `path` into pieces of `size` bytes and removes the original.
/// Returns the pieces in order. A file smaller than `size` stays whole.
pub fn split(path: &Path, size: u64, progress: &Progress) -> Result<Vec<PathBuf>> {
    let total = fs::metadata(path).map_err(|e| Error::at(path, e))?.len();
    if size == 0 || total <= size {
        return Ok(vec![path.to_path_buf()]);
    }
    let mut r = BufReader::with_capacity(1 << 20, File::open(path).map_err(|e| Error::at(path, e))?);
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("archive").to_string();
    let mut parts = Vec::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 1;
    let mut left = total;
    while left > 0 {
        progress.check()?;
        let part = path.with_file_name(format!("{name}.{n:03}"));
        let mut w = BufWriter::with_capacity(1 << 20, File::create(&part).map_err(|e| Error::at(&part, e))?);
        let mut remaining = size.min(left);
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            r.read_exact(&mut buf[..want]).map_err(|e| Error::at(path, e))?;
            w.write_all(&buf[..want]).map_err(|e| Error::at(&part, e))?;
            remaining -= want as u64;
            left -= want as u64;
        }
        w.flush().map_err(|e| Error::at(&part, e))?;
        parts.push(part);
        n += 1;
    }
    drop(r);
    fs::remove_file(path).map_err(|e| Error::at(path, e))?;
    Ok(parts)
}

/// Joins `x.001…` back into one file next to them (without the suffix).
pub fn join(first: &Path, progress: &Progress) -> Result<PathBuf> {
    let parts = crate::source::volume_set(first);
    if parts.len() < 2 {
        return Err(Error::Other("this is not the first piece of a split file".into()));
    }
    let name = first.file_name().and_then(|s| s.to_str()).unwrap_or("joined");
    let base = name.rsplit_once('.').map(|(h, _)| h).unwrap_or(name);
    let out = crate::paths::unique_path(&first.with_file_name(base));
    let total: u64 = parts.iter().filter_map(|p| fs::metadata(p).ok()).map(|m| m.len()).sum();
    progress.set_totals(total, parts.len() as u64);
    let mut w = BufWriter::with_capacity(1 << 20, File::create(&out).map_err(|e| Error::at(&out, e))?);
    for p in &parts {
        progress.set_current(&p.to_string_lossy());
        let mut r = crate::progress::ProgressReader::new(File::open(p).map_err(|e| Error::at(p, e))?, progress);
        crate::progress::copy_big(&mut r, &mut w).map_err(|e| Error::at(p, e))?;
        progress.file_done();
    }
    w.flush()?;
    Ok(out)
}
