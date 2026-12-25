//! Split archives (`name.001`, `name.002`…, the scheme 7-Zip uses, so either
//! tool reads the other's pieces), without ever needing room for two copies:
//!
//! - New archives are written straight into their pieces (`SplitFile`).
//! - Splitting an existing file cuts pieces off its end, one at a time.
//! - Joining appends each piece to the first and deletes it, unless there is
//!   room to keep the pieces.
//!
//! Splitting and joining in place are journaled: after a crash they continue
//! from the lengths on disk, which always say exactly how far they got.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    journal::Journal,
    progress::Progress,
};

/// `x.zip` → `x.zip.001` for n = 1.
pub fn piece(path: &Path, n: u32) -> PathBuf {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("archive");
    path.with_file_name(format!("{name}.{n:03}"))
}

/// Removes `x.zip.001`, `.002`… left from an earlier split of the same name.
pub fn remove_pieces(path: &Path) {
    for n in 1.. {
        let p = piece(path, n);
        if fs::remove_file(&p).is_err() && !p.exists() && n > 1 {
            break;
        }
    }
}

/// A file written as pieces of `size` bytes (or one piece when unlimited),
/// seekable across them, under temporary names until `finish`.
pub struct SplitFile {
    base: PathBuf,
    size: Option<u64>,
    pieces: Vec<File>,
    dirty: Vec<bool>,
    pos: u64,
    len: u64,
}

impl SplitFile {
    fn piece_path(base: &Path, size: Option<u64>, i: usize) -> PathBuf {
        match size {
            None => base.to_path_buf(),
            Some(_) => {
                let mut s = base.as_os_str().to_owned();
                s.push(format!(".{:03}", i + 1));
                PathBuf::from(s)
            }
        }
    }

    /// A new, empty file. `size`: piece size (None or 0: a single file).
    pub fn create(base: &Path, size: Option<u64>) -> io::Result<SplitFile> {
        let size = size.filter(|s| *s > 0);
        let first = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(Self::piece_path(base, size, 0))?;
        Ok(SplitFile { base: base.to_path_buf(), size, pieces: vec![first], dirty: vec![true], pos: 0, len: 0 })
    }

    /// Opens the pieces written so far (to continue after a crash).
    pub fn open(base: &Path, size: Option<u64>) -> io::Result<SplitFile> {
        let size = size.filter(|s| *s > 0);
        let mut pieces = Vec::new();
        let mut len = 0;
        loop {
            let p = Self::piece_path(base, size, pieces.len());
            match OpenOptions::new().read(true).write(true).open(&p) {
                Ok(f) => {
                    len += f.metadata()?.len();
                    pieces.push(f);
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound && !pieces.is_empty() => break,
                Err(e) => return Err(e),
            }
            if size.is_none() {
                break;
            }
        }
        let n = pieces.len();
        Ok(SplitFile { base: base.to_path_buf(), size, pieces, dirty: vec![false; n], pos: 0, len })
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    pub fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    /// The names `finish` gives the pieces (temporary name → final name).
    pub fn final_names(base: &Path, size: Option<u64>, count: usize, output: &Path) -> Vec<(PathBuf, PathBuf)> {
        let size = size.filter(|s| *s > 0);
        (0..count).map(|i| (Self::piece_path(base, size, i), if count == 1 { output.to_path_buf() } else { piece(output, i as u32 + 1) })).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn cap(&self) -> u64 {
        self.size.unwrap_or(u64::MAX)
    }

    fn piece_for(&mut self, i: usize) -> io::Result<&mut File> {
        while self.pieces.len() <= i {
            let p = Self::piece_path(&self.base, self.size, self.pieces.len());
            self.pieces.push(OpenOptions::new().read(true).write(true).create(true).truncate(true).open(p)?);
            self.dirty.push(true);
        }
        self.dirty[i] = true;
        Ok(&mut self.pieces[i])
    }

    /// Flushes every piece written since the last call to the disk.
    pub fn sync(&mut self) -> io::Result<()> {
        for (f, d) in self.pieces.iter().zip(self.dirty.iter_mut()) {
            if *d {
                f.sync_data()?;
                *d = false;
            }
        }
        Ok(())
    }

    /// Cuts the file to `len` bytes (pieces past it are deleted).
    pub fn set_len(&mut self, len: u64) -> io::Result<()> {
        let cap = self.cap();
        let keep = if len == 0 { 1 } else { len.div_ceil(cap) as usize };
        while self.pieces.len() > keep.max(1) {
            self.pieces.pop();
            self.dirty.pop();
            fs::remove_file(Self::piece_path(&self.base, self.size, self.pieces.len()))?;
        }
        let last = self.pieces.len() - 1;
        self.pieces[last].set_len(len - last as u64 * cap.min(len))?;
        self.dirty[last] = true;
        self.len = len;
        self.pos = self.pos.min(len);
        Ok(())
    }

    pub fn read_exact_at(&self, mut off: u64, mut buf: &mut [u8]) -> io::Result<()> {
        let cap = self.cap();
        while !buf.is_empty() {
            let i = (off / cap) as usize;
            let in_piece = off % cap;
            let f = self.pieces.get(i).ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "past the end"))?;
            let n = ((cap - in_piece) as usize).min(buf.len());
            let mut r = f;
            r.seek(SeekFrom::Start(in_piece))?;
            r.read_exact(&mut buf[..n])?;
            off += n as u64;
            buf = &mut buf[n..];
        }
        Ok(())
    }

    /// Gives the pieces their real names: `output` when there is just one,
    /// else `output.001`, `.002`… Returns them in order.
    pub fn finish(mut self, output: &Path) -> io::Result<Vec<PathBuf>> {
        self.sync()?;
        let n = self.pieces.len();
        self.pieces.clear();
        remove_pieces(output);
        if n == 1 {
            crate::fsx::rename_durable(&Self::piece_path(&self.base, self.size, 0), output)?;
            crate::util::normal_permissions(output);
            return Ok(vec![output.to_path_buf()]);
        }
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let to = piece(output, i as u32 + 1);
            crate::fsx::rename_durable(&Self::piece_path(&self.base, self.size, i), &to)?;
            crate::util::normal_permissions(&to);
            out.push(to);
        }
        Ok(out)
    }

    /// Deletes everything written.
    pub fn discard(mut self) {
        let n = self.pieces.len();
        self.pieces.clear();
        for i in 0..n {
            let _ = fs::remove_file(Self::piece_path(&self.base, self.size, i));
        }
    }
}

impl Write for SplitFile {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let cap = self.cap();
        let i = (self.pos / cap) as usize;
        let in_piece = self.pos % cap;
        let n = ((cap - in_piece) as usize).min(buf.len());
        let f = self.piece_for(i)?;
        f.seek(SeekFrom::Start(in_piece))?;
        let n = f.write(&buf[..n])?;
        self.pos += n as u64;
        self.len = self.len.max(self.pos);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Seek for SplitFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new = match pos {
            SeekFrom::Start(p) => p as i128,
            SeekFrom::End(d) => self.len as i128 + d as i128,
            SeekFrom::Current(d) => self.pos as i128 + d as i128,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek before start"));
        }
        self.pos = new as u64;
        Ok(self.pos)
    }
}

/// A journaled split or join, as the journal keeps it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PieceJob {
    /// Split: the file being cut (now named `.001`). Join: the first piece.
    pub first: PathBuf,
    /// Split: piece size. Join: unused.
    pub size: u64,
    pub total: u64,
    /// Join: every piece with its length; Split: unused.
    pub pieces: Vec<(PathBuf, u64)>,
    /// Join: the file the pieces become.
    pub output: PathBuf,
    pub join: bool,
}

fn copy_range(from: &mut File, at: u64, len: u64, to: &mut File, progress: &Progress) -> io::Result<()> {
    from.seek(SeekFrom::Start(at))?;
    let mut r = crate::progress::ProgressReader::new(from.take(len), progress);
    let n = crate::progress::copy_big(&mut r, to)?;
    if n != len {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "file ended early"));
    }
    Ok(())
}

/// Splits `path` into pieces of `size` bytes and removes the original.
/// Returns the pieces in order. A file smaller than `size` stays whole.
/// Needs room for one piece at a time, not a second copy.
pub fn split(path: &Path, size: u64, progress: &Progress) -> Result<Vec<PathBuf>> {
    let total = fs::metadata(path).map_err(|e| Error::at(path, e))?.len();
    if size == 0 || total <= size {
        return Ok(vec![path.to_path_buf()]);
    }
    let first = piece(path, 1);
    // Pieces that are already there may be of another file: never replaced.
    if let Some(taken) = (1..=total.div_ceil(size)).map(|k| piece(path, k as u32)).find(|p| p.exists()) {
        return Err(Error::at(&taken, io::Error::from(io::ErrorKind::AlreadyExists)));
    }
    let job = PieceJob { first: first.clone(), size, total, pieces: Vec::new(), output: path.to_path_buf(), join: false };
    let journal = Journal::create(&crate::resume::JobRecord::Pieces(Box::new(job.clone())))?;
    // From here on the set always reads right: `.001` plus the pieces cut off its end.
    if let Err(e) = crate::fsx::rename_durable(path, &first) {
        if let Some(j) = journal {
            j.finish();
        }
        return Err(Error::at(path, e));
    }
    let r = carve(&job, progress);
    match (r, journal) {
        (Ok(v), Some(j)) => {
            j.finish();
            Ok(v)
        }
        (r, _) => r,
    }
}

fn hidden_piece(first: &Path, n: u64) -> PathBuf {
    let name = first.file_name().and_then(|s| s.to_str()).unwrap_or("piece.001");
    let head = name.rsplit_once('.').map(|(h, _)| h).unwrap_or(name);
    first.with_file_name(format!(".{head}.{n:03}.part"))
}

/// Cuts pieces off the end of `.001` until it is one piece long. Safe to
/// run again after a crash at any point.
fn carve(job: &PieceJob, progress: &Progress) -> Result<Vec<PathBuf>> {
    let (first, size, total) = (&job.first, job.size, job.total);
    let n = total.div_ceil(size);
    progress.set_totals(total, n);
    let mut f = OpenOptions::new().read(true).write(true).open(first).map_err(|e| Error::at(first, e))?;
    let head = first.with_extension("");
    let mut len = f.metadata().map_err(|e| Error::at(first, e))?.len();
    progress.add_bytes(total - len);
    for k in (2..=n).rev() {
        let start = (k - 1) * size;
        let final_piece = piece(&head, k as u32);
        if start >= len {
            continue; // cut already
        }
        progress.check()?;
        progress.set_current(&final_piece.to_string_lossy());
        let end = (k * size).min(total);
        let tmp = hidden_piece(first, k);
        {
            let mut out = File::create(&tmp).map_err(|e| Error::at(&tmp, e))?;
            copy_range(&mut f, start, end - start, &mut out, progress).map_err(|e| Error::at(&tmp, e))?;
            out.sync_all().map_err(|e| Error::at(&tmp, e))?;
        }
        // Rename before cutting: a crash between the two leaves the bytes in
        // both places, and the next run (start < len) just writes the piece again.
        crate::fsx::rename_durable(&tmp, &final_piece).map_err(|e| Error::at(&final_piece, e))?;
        f.set_len(start).map_err(|e| Error::at(first, e))?;
        f.sync_all().map_err(|e| Error::at(first, e))?;
        len = start;
        progress.file_done();
    }
    // Higher-numbered pieces from an older, longer split don't belong to this set.
    for k in n + 1.. {
        let stale = piece(&head, k as u32);
        if !stale.exists() {
            break;
        }
        let _ = fs::remove_file(stale);
    }
    crate::util::normal_permissions(first);
    Ok((1..=n).map(|k| piece(&head, k as u32)).collect())
}

/// Joins `x.001…` back into one file next to them (without the suffix).
/// Keeps the pieces when the disk has room for a copy; otherwise each piece
/// is appended to the first and deleted, so no extra room is needed.
pub fn join(first: &Path, progress: &Progress) -> Result<PathBuf> {
    let parts = crate::source::volume_set(first);
    if parts.len() < 2 {
        return Err(Error::Other("this is not the first piece of a split file".into()));
    }
    let name = first.file_name().and_then(|s| s.to_str()).unwrap_or("joined");
    let base = name.rsplit_once('.').map(|(h, _)| h).unwrap_or(name);
    let out = crate::paths::unique_path(&first.with_file_name(base));
    let pieces: Vec<(PathBuf, u64)> = parts.iter().map(|p| (p.clone(), fs::metadata(p).map(|m| m.len()).unwrap_or(0))).collect();
    let total: u64 = pieces.iter().map(|p| p.1).sum();
    progress.set_totals(total, parts.len() as u64);
    let room = crate::fsx::free_space(first).is_none_or(|free| free > total + (64 << 20));
    if room {
        // Written under a temporary name: never a half file under the real one.
        let tmp = out.with_file_name(format!(".astrazip-{}.joining", out.file_name().and_then(|n| n.to_str()).unwrap_or("joined")));
        let mut w = io::BufWriter::with_capacity(1 << 20, File::create(&tmp).map_err(|e| Error::at(&tmp, e))?);
        let res = (|| -> Result<()> {
            for p in &parts {
                progress.set_current(&p.to_string_lossy());
                let mut r = crate::progress::ProgressReader::new(File::open(p).map_err(|e| Error::at(p, e))?, progress);
                crate::progress::copy_big(&mut r, &mut w).map_err(|e| Error::at(p, e))?;
                progress.file_done();
            }
            w.flush().map_err(|e| Error::at(&tmp, e))?;
            w.get_ref().sync_all().map_err(|e| Error::at(&tmp, e))
        })();
        drop(w);
        if let Err(e) = res.and_then(|_| crate::fsx::rename_durable(&tmp, &out).map_err(|e| Error::at(&out, e))) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
        return Ok(out);
    }
    let job = PieceJob { first: first.to_path_buf(), size: 0, total, pieces, output: out.clone(), join: true };
    let journal = Journal::create(&crate::resume::JobRecord::Pieces(Box::new(job.clone())))?;
    let r = merge(&job, progress);
    if let (Ok(_), Some(j)) = (&r, journal) {
        j.finish();
    }
    r
}

/// Appends pieces 2… to the first, deleting each once it is in; renames the
/// result. Safe to run again after a crash at any point.
fn merge(job: &PieceJob, progress: &Progress) -> Result<PathBuf> {
    let first = &job.first;
    if !first.exists() && job.output.exists() {
        return Ok(job.output.clone()); // finished; only the journal was left
    }
    let mut f = OpenOptions::new().read(true).write(true).open(first).map_err(|e| Error::at(first, e))?;
    let mut done = job.pieces[0].1;
    progress.add_bytes(done);
    for (p, len) in &job.pieces[1..] {
        let have = f.metadata().map_err(|e| Error::at(first, e))?.len();
        if have >= done + len {
            // Appended before the crash; only the delete may be missing.
            let _ = fs::remove_file(p);
        } else {
            progress.check()?;
            progress.set_current(&p.to_string_lossy());
            // A half-done append is cut back first.
            f.set_len(done).map_err(|e| Error::at(first, e))?;
            f.seek(SeekFrom::End(0)).map_err(|e| Error::at(first, e))?;
            let mut src = File::open(p).map_err(|e| Error::at(p, e))?;
            copy_range(&mut src, 0, *len, &mut f, progress).map_err(|e| Error::at(p, e))?;
            f.sync_all().map_err(|e| Error::at(first, e))?;
            drop(src);
            fs::remove_file(p).map_err(|e| Error::at(p, e))?;
        }
        done += len;
        progress.file_done();
    }
    drop(f);
    crate::fsx::rename_durable(first, &job.output).map_err(|e| Error::at(&job.output, e))?;
    Ok(job.output.clone())
}

/// Continues an interrupted split or join.
pub(crate) fn resume(journal: Journal, job: PieceJob, progress: &Progress) -> Result<Vec<PathBuf>> {
    let r = if job.join { merge(&job, progress).map(|p| vec![p]) } else { carve(&job, progress) };
    if r.is_ok() {
        journal.finish();
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_file_writes_across_pieces_and_seeks_back() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join(".t.part");
        let mut f = SplitFile::create(&base, Some(10)).unwrap();
        f.write_all(b"0123456789abcdefghijKLMNO").unwrap();
        f.seek(SeekFrom::Start(8)).unwrap();
        f.write_all(b"XYZ").unwrap();
        let mut back = vec![0u8; 25];
        f.read_exact_at(0, &mut back).unwrap();
        assert_eq!(&back, b"01234567XYZbcdefghijKLMNO");
        f.set_len(12).unwrap();
        assert_eq!(f.len(), 12);
        let out = dir.path().join("a.zip");
        let parts = f.finish(&out).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(fs::read(&parts[0]).unwrap(), b"01234567XY");
        assert_eq!(fs::read(&parts[1]).unwrap(), b"Zb");
    }

    #[test]
    fn carving_again_after_a_crash_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..2500u32).map(|i| (i * 7) as u8).collect();
        let path = dir.path().join("x.bin");
        fs::write(&path, &data).unwrap();
        let first = piece(&path, 1);
        fs::rename(&path, &first).unwrap();
        // As if the power went after piece 3 was renamed but before the cut.
        fs::write(piece(&path, 3), &data[2000..]).unwrap();
        let job = PieceJob { first: first.clone(), size: 1000, total: 2500, pieces: vec![], output: path.clone(), join: false };
        let parts = carve(&job, &Progress::new()).unwrap();
        let joined: Vec<u8> = parts.iter().flat_map(|p| fs::read(p).unwrap()).collect();
        assert_eq!(joined, data);
    }

    #[test]
    fn merging_again_after_a_crash_is_harmless() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..2500u32).map(|i| (i * 13) as u8).collect();
        let p: Vec<PathBuf> = (1..=3).map(|k| dir.path().join(format!("x.bin.{k:03}"))).collect();
        fs::write(&p[0], &data[..1000]).unwrap();
        fs::write(&p[1], &data[1000..2000]).unwrap();
        fs::write(&p[2], &data[2000..]).unwrap();
        let pieces = vec![(p[0].clone(), 1000), (p[1].clone(), 1000), (p[2].clone(), 500)];
        // Half of piece 2 appended when the power went.
        let mut f = OpenOptions::new().append(true).open(&p[0]).unwrap();
        f.write_all(&data[1000..1400]).unwrap();
        drop(f);
        let out = dir.path().join("x.bin");
        let job = PieceJob { first: p[0].clone(), size: 0, total: 2500, pieces, output: out.clone(), join: true };
        merge(&job, &Progress::new()).unwrap();
        assert_eq!(fs::read(&out).unwrap(), data);
        assert!(p.iter().all(|x| !x.exists()));
    }
}
