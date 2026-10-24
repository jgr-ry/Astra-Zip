//! ZIP reading. Entries are independent, so extraction runs on every core:
//! each worker gets its own cursor over the same open file.

use std::{
    io::Read,
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
};

use rayon::prelude::*;
use zip::ZipArchive;

use super::{drain, map_read_error, read_limited, write_file, Ctx, Plan, Reader, TestFailure, TestReport};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    progress::Progress,
    source::{PosReader, Source},
};

pub struct ZipReader {
    zip: ZipArchive<PosReader>,
    src: Arc<Source>,
    entries: Vec<Entry>,
    password: Option<String>,
    path: String,
    comment: Option<String>,
}

impl ZipReader {
    pub fn open(src: Arc<Source>, path: &Path, password: Option<String>) -> Result<Self> {
        let zip = ZipArchive::new(src.reader()).map_err(|e| match Error::from(e) {
            Error::Corrupt(m) => Error::Corrupt(m),
            other => other,
        })?;
        let mut entries = Vec::with_capacity(zip.len());
        for i in 0..zip.len() {
            // The central directory alone (no local header read): a used-up
            // archive has holes where files already came out.
            let f = zip.by_index_data(i)?;
            let raw_name = f.name().map(|n| n.into_owned()).unwrap_or_else(|_| format!("file-{i}"));
            let path = normalize_path(&raw_name);
            if path.is_empty() {
                continue;
            }
            let modified = f.last_modified().and_then(|d| crate::util::dos_to_unix(d.datepart(), d.timepart()));
            let method = method_name(f.compression());
            entries.push(Entry {
                index: i,
                path,
                is_dir: f.is_dir(),
                size: f.size(),
                packed: Some(f.compressed_size()),
                modified,
                crc32: Some(f.crc32()),
                method: Some(method),
                encrypted: f.encrypted(),
                is_symlink: f.is_symlink(),
                mode: f.unix_mode(),
            });
        }
        let comment = Some(decode_comment(zip.comment())).filter(|c| !c.trim().is_empty());
        Ok(ZipReader { zip, src, entries, password, path: path.to_string_lossy().into_owned(), comment })
    }

    fn open_entry<'a>(zip: &'a mut ZipArchive<PosReader>, index: usize, password: Option<&str>, encrypted: bool) -> Result<zip::read::ZipFile<'a, PosReader>> {
        match (encrypted, password) {
            (true, Some(pw)) => Ok(zip.by_index_decrypt(index, pw.as_bytes())?),
            (true, None) => Err(Error::PasswordRequired),
            (false, _) => Ok(zip.by_index(index)?),
        }
    }
}

pub fn method_name(m: zip::CompressionMethod) -> String {
    use zip::CompressionMethod as C;
    match m {
        C::Stored => "Store".into(),
        C::Deflated => "Deflate".into(),
        C::Deflate64 => "Deflate64".into(),
        C::Bzip2 => "BZip2".into(),
        C::Zstd => "Zstandard".into(),
        C::Lzma => "LZMA".into(),
        C::Xz => "XZ".into(),
        C::Aes => "AES".into(),
        other => format!("{other}"),
    }
}

fn decode_comment(raw: &[u8]) -> String {
    match std::str::from_utf8(raw) {
        Ok(s) => s.to_string(),
        Err(_) => raw.iter().map(|&b| if b < 0x80 { b as char } else { '?' }).collect(),
    }
}

impl Reader for ZipReader {
    fn format(&self) -> Format {
        Format::Zip
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn info(&self) -> ArchiveInfo {
        let mut info = ArchiveInfo::from_entries(Format::Zip, &self.path, self.src.len(), &self.entries);
        info.comment = self.comment.clone();
        info.volumes = self.src.volumes() as u32;
        info
    }

    fn set_password(&mut self, password: Option<String>) -> Result<()> {
        // Check it now against the first encrypted entry, so a wrong one is
        // reported before anything is written.
        if let (Some(pw), Some(e)) = (&password, self.entries.iter().find(|e| e.encrypted && !e.is_dir)) {
            let mut f = self.zip.by_index_decrypt(e.index, pw.as_bytes())?;
            let mut probe = [0u8; 1];
            f.read(&mut probe).map_err(|e| map_read_error(e, "password check"))?;
        }
        self.password = password;
        Ok(())
    }

    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
        let mut jobs: Vec<&Entry> = self.entries.iter().filter(|e| plan.get(e.index).is_some_and(|t| !t.is_dir)).collect();
        if jobs.iter().any(|e| e.encrypted) && self.password.is_none() {
            return Err(Error::PasswordRequired);
        }
        match ctx.order {
            // A space-saving job's order (from the end of the archive backwards, say).
            Some(order) => {
                let rank: std::collections::HashMap<usize, usize> = order.iter().enumerate().map(|(r, &i)| (i, r)).collect();
                jobs.sort_by_key(|e| rank.get(&e.index).copied().unwrap_or(usize::MAX));
            }
            // Big files first: the slowest work starts earliest, small files fill in.
            None => jobs.sort_by_key(|e| std::cmp::Reverse(e.size)),
        }
        // Workers take the next job in that order (a shared counter keeps the order).
        let next = AtomicUsize::new(0);
        let failed = AtomicBool::new(false);
        let first_error: parking_lot::Mutex<Option<Error>> = parking_lot::Mutex::new(None);
        let zip = &self.zip;
        let password = self.password.as_deref();
        let workers = ctx.threads.clamp(1, jobs.len().max(1));
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| {
                    let mut zip = zip.clone();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(e) = jobs.get(i) else { break };
                        if failed.load(Ordering::Relaxed) || ctx.progress.is_cancelled() {
                            break;
                        }
                        let target = plan.get(e.index).expect("planned");
                        let res = Self::open_entry(&mut zip, e.index, password, e.encrypted).and_then(|mut f| write_file(target, &mut f, ctx));
                        if let Err(err) = res {
                            match err {
                                // A damaged entry doesn't stop the rest; it is reported.
                                Error::Corrupt(m) => ctx.report.lock().warnings.push(m),
                                err => {
                                    failed.store(true, Ordering::Relaxed);
                                    first_error.lock().get_or_insert(err);
                                }
                            }
                        }
                    }
                });
            }
        });
        if let Some(e) = first_error.into_inner() {
            return Err(e);
        }
        if ctx.progress.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    fn consume_units(&self) -> std::result::Result<super::consume::Parts, super::consume::Reason> {
        super::consume::zip_units(&self.src, &self.entries)
    }

    fn volume_paths(&self) -> Vec<std::path::PathBuf> {
        self.src.paths().to_vec()
    }

    fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        if self.entries.iter().any(|e| e.encrypted) && self.password.is_none() {
            return Err(Error::PasswordRequired);
        }
        let report = parking_lot::Mutex::new(TestReport::default());
        let password = self.password.as_deref();
        let zip = &self.zip;
        let wrong_password = AtomicBool::new(false);
        self.entries.par_iter().filter(|e| !e.is_dir).for_each_init(
            || zip.clone(),
            |zip, e| {
                if progress.is_cancelled() {
                    return;
                }
                progress.set_current(&e.path);
                let res = Self::open_entry(zip, e.index, password, e.encrypted).and_then(|mut f| drain(&mut f, progress).map_err(|err| map_read_error(err, &e.path)));
                let mut r = report.lock();
                match res {
                    Ok(n) => {
                        r.ok += 1;
                        r.bytes += n;
                        progress.file_done();
                    }
                    Err(Error::WrongPassword) => wrong_password.store(true, Ordering::Relaxed),
                    Err(err) => r.failed.push(TestFailure { path: e.path.clone(), error: err.to_string() }),
                }
            },
        );
        progress.check()?;
        if wrong_password.load(Ordering::Relaxed) {
            return Err(Error::WrongPassword);
        }
        Ok(report.into_inner())
    }

    fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.index == index).ok_or_else(|| Error::Other("no such entry".into()))?;
        let encrypted = e.encrypted;
        let path = e.path.clone();
        let mut f = Self::open_entry(&mut self.zip, index, self.password.as_deref(), encrypted)?;
        read_limited(&mut f, limit).map_err(|e| map_read_error(e, &path))
    }
}
