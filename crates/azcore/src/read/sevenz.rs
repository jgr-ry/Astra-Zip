//! 7z reading. Separate blocks decode in parallel; inside a solid block the
//! data is one stream, so it is read once, front to back, and decoding stops
//! right after the last file that was asked for.

use std::{
    io::{self, Read},
    path::Path,
    sync::Arc,
    time::UNIX_EPOCH,
};

use parking_lot::Mutex;
use sevenz_rust2::{Archive as SzArchive, ArchiveEntry, BlockDecoder, EncoderMethod, Password};

use super::{drain, map_read_error, read_limited, write_file, Ctx, Plan, Reader, TestFailure, TestReport};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    progress::Progress,
    source::Source,
};

pub struct SevenZReader {
    src: Arc<Source>,
    archive: SzArchive,
    entries: Vec<Entry>,
    password: Option<String>,
    path: String,
    encrypted: bool,
    encrypted_names: bool,
}

fn load(src: &Arc<Source>, password: Option<&str>) -> Result<SzArchive> {
    let pw = password.map(Password::from).unwrap_or_else(Password::empty);
    Ok(SzArchive::read(&mut src.reader(), &pw)?)
}

impl SevenZReader {
    pub fn open(src: Arc<Source>, path: &Path, password: Option<String>) -> Result<Self> {
        let (archive, encrypted_names) = match load(&src, None) {
            Ok(a) => (a, false),
            Err(Error::PasswordRequired) | Err(Error::WrongPassword) if password.is_some() => (load(&src, password.as_deref()).map_err(|_| Error::WrongPassword)?, true),
            Err(Error::Corrupt(_)) if password.is_none() => {
                // Encrypted headers without a password often surface as a decode error.
                return Err(Error::PasswordRequired);
            }
            Err(e) => return Err(e),
        };
        let mut me = SevenZReader { src, archive, entries: Vec::new(), password, path: path.to_string_lossy().into_owned(), encrypted: false, encrypted_names };
        me.build_entries();
        Ok(me)
    }

    fn build_entries(&mut self) {
        let a = &self.archive;
        let block_methods: Vec<(String, bool)> = a
            .blocks
            .iter()
            .map(|b| {
                let mut names = Vec::new();
                let mut aes = false;
                // Coders are stored outermost first; show the compressor, flag AES.
                for c in &b.coders {
                    if let Some(m) = EncoderMethod::by_id(c.encoder_method_id()) {
                        if m.id() == EncoderMethod::ID_AES256_SHA256 {
                            aes = true;
                        } else {
                            names.push(pretty_method(m.name()));
                        }
                    }
                }
                (names.join("+"), aes)
            })
            .collect();
        self.encrypted = block_methods.iter().any(|(_, aes)| *aes);
        self.entries = a
            .files
            .iter()
            .enumerate()
            .filter_map(|(i, f)| {
                let path = normalize_path(&f.name);
                if path.is_empty() || f.is_anti_item {
                    return None;
                }
                let block = a.stream_map.file_block_index.get(i).copied().flatten();
                let (method, encrypted) = block.and_then(|b| block_methods.get(b)).cloned().unwrap_or_default();
                let mode = (f.has_windows_attributes && f.windows_attributes & 0x8000 != 0).then_some(f.windows_attributes >> 16);
                Some(Entry {
                    index: i,
                    path,
                    is_dir: f.is_directory,
                    size: f.size,
                    packed: (!a.is_solid && f.compressed_size > 0).then_some(f.compressed_size),
                    modified: f
                        .has_last_modified_date
                        .then(|| std::time::SystemTime::from(f.last_modified_date))
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs() as i64),
                    crc32: f.has_crc.then_some(f.crc as u32),
                    method: (!method.is_empty()).then_some(method),
                    encrypted,
                    is_symlink: mode.is_some_and(|m| m & 0o170000 == 0o120000),
                    mode,
                })
            })
            .collect();
    }

    fn pw(&self) -> Password {
        self.password.as_deref().map(Password::from).unwrap_or_else(Password::empty)
    }

    /// Decodes the blocks holding wanted files, calling `each` for every
    /// wanted file (by entry index). Blocks run in parallel.
    /// Returns the damaged files (name, problem); other errors abort.
    fn for_wanted<F>(&self, wanted: &[bool], threads: usize, order: Option<&[usize]>, progress: &Progress, each: F) -> Result<Vec<(String, String)>>
    where
        F: Fn(usize, &mut dyn Read) -> Result<()> + Sync,
    {
        let a = &self.archive;
        // Which wanted file is the last one in each block (decoding stops there).
        let mut last_in_block: Vec<Option<usize>> = vec![None; a.blocks.len()];
        for (i, blk) in a.stream_map.file_block_index.iter().enumerate() {
            if let Some(b) = *blk {
                if wanted.get(i).copied().unwrap_or(false) {
                    last_in_block[b] = Some(i);
                }
            }
        }
        let mut blocks: Vec<usize> = (0..a.blocks.len()).filter(|&b| last_in_block[b].is_some()).collect();
        if let Some(order) = order {
            // Blocks in the order their files are wanted (a space-saving job's order).
            let mut rank = vec![usize::MAX; a.blocks.len()];
            for (r, &i) in order.iter().enumerate() {
                if let Some(Some(b)) = a.stream_map.file_block_index.get(i) {
                    rank[*b] = rank[*b].min(r);
                }
            }
            blocks.sort_by_key(|&b| rank[b]);
        }
        let per_block_threads = if blocks.len() <= 1 { threads as u32 } else { 1 };
        let pw = self.pw();
        let files_ptr = a.files.as_ptr() as usize;
        let size = std::mem::size_of::<ArchiveEntry>();
        let fatal: Mutex<Option<Error>> = Mutex::new(None);
        let damaged: Mutex<Vec<(usize, String)>> = Mutex::new(Vec::new());
        let encrypted = self.encrypted;

        let run = |b: usize| {
            if progress.is_cancelled() || fatal.lock().is_some() {
                return;
            }
            let last_wanted = last_in_block[b];
            let mut source = self.src.reader();
            let mut ours: Option<(usize, Error)> = None;
            let mut first = true;
            let mut current = usize::MAX;
            let mut processed: Vec<usize> = Vec::new();
            let res = BlockDecoder::new(per_block_threads, b, a, &pw, &mut source).for_each_entries(&mut |f: &ArchiveEntry, r: &mut dyn Read| {
                let idx = (f as *const ArchiveEntry as usize - files_ptr) / size;
                current = idx;
                let was_first = std::mem::replace(&mut first, false);
                let result = if wanted.get(idx).copied().unwrap_or(false) {
                    each(idx, r)
                } else {
                    // Solid data: what we don't want still has to be read past.
                    io::copy(&mut super::SourceErrors(r), &mut io::sink()).map(|_| ()).map_err(|e| map_read_error(e, &f.name))
                };
                if let Err(e) = result {
                    ours = Some((
                        idx,
                        match e {
                            Error::Corrupt(_) if encrypted && was_first => Error::WrongPassword,
                            e => e,
                        },
                    ));
                    return Ok(false);
                }
                processed.push(idx);
                Ok(Some(idx) != last_wanted)
            });
            let err = match (ours, res) {
                (Some(e), _) => Some(e),
                (None, Err(e)) => Some((
                    current,
                    match Error::from(e) {
                        Error::Corrupt(_) | Error::Io(_) if encrypted && processed.is_empty() => Error::WrongPassword,
                        // A decoder failing mid-block is damaged data.
                        Error::Io(io) => Error::Corrupt(io.to_string()),
                        e => e,
                    },
                )),
                _ => None,
            };
            match err {
                // Damage stays inside its block: report it, the other blocks go on.
                Some((at, Error::Corrupt(m))) => {
                    let mut d = damaged.lock();
                    d.push((at, m));
                    for (i, blk) in a.stream_map.file_block_index.iter().enumerate() {
                        if *blk == Some(b) && i != at && wanted.get(i).copied().unwrap_or(false) && !processed.contains(&i) {
                            d.push((i, "not read: an earlier file in the same solid block is damaged".into()));
                        }
                    }
                }
                Some((_, e)) => {
                    fatal.lock().get_or_insert(e);
                }
                None => {}
            }
        };

        if blocks.len() > 1 {
            // Workers take the next block in order.
            let next = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..threads.clamp(1, blocks.len()) {
                    s.spawn(|| loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(&b) = blocks.get(i) else { break };
                        run(b);
                    });
                }
            });
        } else {
            blocks.iter().for_each(|&b| run(b));
        }
        progress.check()?;
        if let Some(e) = fatal.into_inner() {
            return Err(e);
        }
        let mut d = damaged.into_inner();
        d.sort_by_key(|(i, _)| *i);
        Ok(d.into_iter().map(|(i, m)| (a.files.get(i).map(|f| f.name.clone()).unwrap_or_default(), m)).collect())
    }
}

impl SevenZReader {
    /// Writes the files `kept` (entry indices) into a new 7z, decoding them
    /// from this (possibly half used up) archive: what is left after a
    /// space-saving job stops, as a normal archive. Returns damaged files.
    pub(crate) fn repack_into<W: std::io::Write + std::io::Seek + Send>(&self, kept: &[usize], out: W) -> Result<Vec<String>> {
        use sevenz_rust2::ArchiveWriter;
        let mut w = ArchiveWriter::new(out)?;
        let opts = crate::write::CreateOptions { password: self.password.clone(), level: crate::write::Level::Normal, ..Default::default() };
        w.set_content_methods(crate::write::sevenz_methods(&opts, 1, 0, false));
        w.set_encrypt_header(self.encrypted_names && self.password.is_some());
        let files = &self.archive.files;
        let mut wanted = vec![false; files.len()];
        for &i in kept {
            let Some(f) = files.get(i) else { continue };
            if f.has_stream && f.size > 0 {
                wanted[i] = true;
            } else {
                let mut e = f.clone();
                e.size = 0;
                e.has_stream = false;
                w.push_archive_entry::<io::Empty>(e, None)?;
            }
        }
        /// A damaged stream ends where it breaks instead of failing the whole archive.
        struct Lenient<'a> {
            r: &'a mut dyn Read,
            broken: bool,
        }
        impl Read for Lenient<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                if self.broken {
                    return Ok(0);
                }
                match self.r.read(buf) {
                    Ok(n) => Ok(n),
                    Err(e) if crate::error::is_cancel(&e) => Err(e),
                    Err(_) => {
                        self.broken = true;
                        Ok(0)
                    }
                }
            }
        }
        let writer = Mutex::new(w);
        let damaged_now: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let progress = Progress::new();
        let damaged = self.for_wanted(&wanted, 1, None, &progress, |idx, r| {
            let mut e = files[idx].clone();
            e.has_crc = false;
            let mut lr = Lenient { r, broken: false };
            writer.lock().push_archive_entry(e, Some(&mut lr)).map_err(Error::from)?;
            if lr.broken {
                damaged_now.lock().push(files[idx].name.clone());
            }
            Ok(())
        })?;
        let mut w = writer.into_inner().finish().map_err(Error::from_io)?;
        w.flush().map_err(Error::from_io)?;
        let mut out = damaged_now.into_inner();
        out.extend(damaged.into_iter().map(|(n, _)| n));
        Ok(out)
    }
}

fn pretty_method(name: &str) -> String {
    match name {
        "LZMA2" | "LZMA" | "BZIP2" | "PPMD" | "ZSTD" | "LZ4" | "COPY" | "DEFLATE" | "BROTLI" => {
            let mut s = name.to_ascii_lowercase();
            s[..1].make_ascii_uppercase();
            match s.as_str() {
                "Lzma2" => "LZMA2".into(),
                "Lzma" => "LZMA".into(),
                "Ppmd" => "PPMd".into(),
                "Zstd" => "Zstandard".into(),
                "Lz4" => "LZ4".into(),
                "Copy" => "Store".into(),
                "Bzip2" => "BZip2".into(),
                other => other.into(),
            }
        }
        other => other.to_string(),
    }
}

impl Reader for SevenZReader {
    fn format(&self) -> Format {
        Format::SevenZ
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn info(&self) -> ArchiveInfo {
        let mut info = ArchiveInfo::from_entries(Format::SevenZ, &self.path, self.src.len(), &self.entries);
        info.solid = self.archive.is_solid;
        info.encrypted |= self.encrypted;
        info.encrypted_names = self.encrypted_names;
        info.volumes = self.src.volumes() as u32;
        info
    }

    fn set_password(&mut self, password: Option<String>) -> Result<()> {
        if self.encrypted_names {
            self.archive = load(&self.src, password.as_deref()).map_err(|_| Error::WrongPassword)?;
            self.build_entries();
        }
        self.password = password;
        Ok(())
    }

    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
        if self.encrypted && self.password.is_none() && plan.wanted() > 0 {
            return Err(Error::PasswordRequired);
        }
        let mut wanted = vec![false; self.archive.files.len()];
        for e in &self.entries {
            if let Some(t) = plan.get(e.index) {
                if t.is_dir {
                    continue;
                }
                if self.archive.files[e.index].has_stream && e.size > 0 {
                    wanted[e.index] = true;
                } else {
                    // Empty files have no data in any block.
                    write_file(t, &mut io::empty(), ctx)?;
                }
            }
        }
        let damaged = self.for_wanted(&wanted, ctx.threads, ctx.order, ctx.progress, |idx, r| write_file(plan.get(idx).expect("planned"), r, ctx))?;
        ctx.report.lock().warnings.extend(damaged.into_iter().map(|(name, m)| format!("{name}: {m}")));
        Ok(())
    }

    fn password(&self) -> Option<String> {
        self.password.clone()
    }

    fn consume_units(&self) -> std::result::Result<super::consume::Parts, super::consume::Reason> {
        super::consume::sevenz_units(&self.archive, self.src.len())
    }

    fn volume_paths(&self) -> Vec<std::path::PathBuf> {
        self.src.paths().to_vec()
    }

    fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        if self.encrypted && self.password.is_none() {
            return Err(Error::PasswordRequired);
        }
        let wanted: Vec<bool> = self.archive.files.iter().map(|f| f.has_stream && f.size > 0).collect();
        let report = Mutex::new(TestReport::default());
        let names: Vec<&str> = self.archive.files.iter().map(|f| f.name.as_str()).collect();
        let res = self.for_wanted(&wanted, super::threads(0), None, progress, |idx, r| {
            progress.set_current(names[idx]);
            let n = drain(r, progress).map_err(|e| map_read_error(e, names[idx]))?;
            let mut rep = report.lock();
            rep.ok += 1;
            rep.bytes += n;
            progress.file_done();
            Ok(())
        });
        let mut rep = report.into_inner();
        rep.failed.extend(res?.into_iter().map(|(path, error)| TestFailure { path, error }));
        rep.ok += self.archive.files.iter().filter(|f| !f.is_directory && !(f.has_stream && f.size > 0)).count() as u64;
        Ok(rep)
    }

    fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
        let mut wanted = vec![false; self.archive.files.len()];
        if index >= wanted.len() {
            return Err(Error::Other("no such entry".into()));
        }
        if !self.archive.files[index].has_stream {
            return Ok(Vec::new());
        }
        wanted[index] = true;
        let out = Mutex::new(Vec::new());
        let progress = Progress::new();
        let res = self.for_wanted(&wanted, super::threads(0), None, &progress, |idx, r| {
            let data = read_limited(r, limit).map_err(|e| map_read_error(e, &self.archive.files[idx].name))?;
            // The rest of the entry must still be consumed for the CRC check
            // to be skipped cleanly; nothing follows it that we need.
            *out.lock() = data;
            Err(Error::Cancelled)
        });
        match res {
            Err(Error::Cancelled) | Ok(_) if !out.lock().is_empty() || self.archive.files[index].size == 0 => Ok(out.into_inner()),
            Ok(d) if !d.is_empty() => Err(Error::Corrupt(d[0].1.clone())),
            Err(Error::Cancelled) | Ok(_) => Ok(out.into_inner()),
            Err(e) => Err(e),
        }
    }
}
