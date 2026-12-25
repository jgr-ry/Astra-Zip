//! Opening archives, listing, extracting, testing and previewing entries.

mod arj;
mod cab;
pub mod consume;
mod durable;
pub(crate) mod generic;
mod iso;
pub(crate) mod job;
mod lzh;
pub(crate) mod lzw;
mod plan;
mod rar;
#[cfg(feature = "rar")]
mod rarvol;
mod sevenz;
mod single;
mod tar;
pub(crate) mod uue;
mod zip;

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

pub use consume::ConsumeMode;
pub use plan::{plan, AskFn, Conflict, ConflictAnswer, ConflictChoice, Plan, Target};

use crate::{
    entry::{ArchiveInfo, Entry},
    error::{Error, Result},
    format::{self, Format},
    progress::{copy_big, Progress, ProgressWriter},
    source::Source,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Overwrite {
    #[default]
    Ask,
    Replace,
    Skip,
    Rename,
    /// Replace only when the archive's copy is newer.
    Newer,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExtractOptions {
    pub dest: PathBuf,
    /// Archive paths (files or folders) to extract; empty means everything.
    pub selection: Vec<String>,
    /// Paths are written relative to this archive folder (the one the user is
    /// looking at), so extracting "docs/2024" gives "2024/…", not "docs/2024/…".
    pub base: Option<String>,
    /// Ignore folders: every file lands directly in `dest`.
    pub flatten: bool,
    pub overwrite: Overwrite,
    /// Keep a file whose data failed its checksum (normally deleted).
    pub keep_broken: bool,
    /// 0 = one per CPU.
    pub threads: usize,
    /// Use the archive up while extracting, so no room is needed for both
    /// it and its contents; the archive is gone at the end (what can't come
    /// out stays in it, as a valid archive).
    pub save_space: bool,
    /// Saving space: check every file before giving any of the archive back.
    pub verify_first: bool,
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self {
            dest: PathBuf::new(),
            selection: Vec::new(),
            base: None,
            flatten: false,
            overwrite: Overwrite::Ask,
            keep_broken: false,
            threads: 0,
            save_space: false,
            verify_first: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractReport {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub skipped: u64,
    pub warnings: Vec<String>,
    pub dest: PathBuf,
    pub elapsed_ms: u64,
    /// The archive was used up while extracting.
    pub save_space: bool,
    /// ...and is gone now (everything came out).
    pub archive_removed: bool,
    /// Disk space the archive gave back.
    pub freed_bytes: u64,
}

/// Room on the disk for an extraction, checked before it starts.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpaceCheck {
    /// Bytes the extraction writes.
    pub needed: u64,
    /// Free on the destination's disk (None: unknown).
    pub free: Option<u64>,
    pub archive_size: u64,
    /// The destination is on the archive's disk (only then does saving space help).
    pub same_disk: bool,
    pub fs: crate::fsx::FsKind,
    /// A file bigger than the destination's file system allows (FAT32).
    pub too_large: Option<String>,
    /// Saving space works here: how, and the most extra room it needs at once.
    pub save_space: Option<SaveSpace>,
    /// Why it doesn't, as a code: selection, otherDisk, readOnly, format,
    /// solid, singleVolume, layout, noJournal.
    pub save_space_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSpace {
    pub mode: consume::ConsumeMode,
    pub peak: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestReport {
    pub ok: u64,
    pub bytes: u64,
    pub failed: Vec<TestFailure>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestFailure {
    pub path: String,
    pub error: String,
}

/// What each format implements. `Archive` wraps it with the shared logic.
pub(crate) trait Reader: Send {
    fn format(&self) -> Format;
    fn entries(&self) -> &[Entry];
    fn info(&self) -> ArchiveInfo;
    fn set_password(&mut self, password: Option<String>) -> Result<()>;
    /// Writes every entry the plan targets. Directories are already created.
    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()>;
    /// Reads every entry, checking its integrity, writing nothing.
    fn test(&mut self, progress: &Progress) -> Result<TestReport>;
    /// The first `limit` bytes of one entry (preview, quick look).
    fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>>;
    /// How the archive splits into pieces that can be released one by one
    /// (units, ranges kept, index ranges at the end), for space-saving extraction.
    fn consume_units(&self) -> std::result::Result<consume::Parts, consume::Reason> {
        Err("format")
    }
    /// The archive's files on disk (all volumes, in order).
    fn volume_paths(&self) -> Vec<PathBuf> {
        Vec::new()
    }
    /// The password in use (to rebuild what is left of an encrypted archive).
    fn password(&self) -> Option<String> {
        None
    }
}

/// Shared extraction context passed to the format readers.
pub(crate) struct Ctx<'a> {
    pub progress: &'a Progress,
    pub report: &'a Mutex<ExtractReport>,
    pub keep_broken: bool,
    pub threads: usize,
    /// Symbolic links, created only after every file is written (a link
    /// made earlier could redirect a later write outside the destination).
    pub links: Mutex<Vec<(PathBuf, String, String, usize)>>,
    /// The archive's "downloaded from the internet" mark (Windows), copied to
    /// every extracted file so SmartScreen and Office Protected View still apply.
    pub zone: Option<Vec<u8>>,
    /// Journaled jobs: files go here once written, to be flushed and recorded.
    pub(crate) durable: Option<&'a durable::Syncer>,
    /// Entry indices in the order to extract them (space-saving jobs).
    pub order: Option<&'a [usize]>,
}

/// An open archive.
pub struct Archive {
    reader: Box<dyn Reader>,
    path: PathBuf,
}

impl Archive {
    /// Opens any supported archive. A password can be given up front (needed
    /// for 7z/RAR archives with encrypted file names) or later.
    pub fn open(path: &Path, password: Option<&str>) -> Result<Archive> {
        // Any piece of a split set opens the set from its first piece.
        let first = crate::source::volume_set(path).into_iter().next().unwrap_or_else(|| path.to_path_buf());
        let fmt = format::detect(&first)?;
        Self::open_as(&first, fmt, password)
    }

    pub fn open_as(path: &Path, fmt: Format, password: Option<&str>) -> Result<Archive> {
        let pw = password.filter(|p| !p.is_empty()).map(str::to_string);
        let reader: Box<dyn Reader> = match fmt {
            Format::Zip => Box::new(zip::ZipReader::open(Source::open(path)?, path, pw)?),
            Format::SevenZ => Box::new(sevenz::SevenZReader::open(Source::open(path)?, path, pw)?),
            Format::Rar => rar::open(path, pw)?,
            Format::Iso => iso::open(Source::open(path)?, path)?,
            Format::Cab => cab::open(Source::open(path)?, path)?,
            Format::Arj => arj::open(Source::open(path)?, path)?,
            Format::Lzh => lzh::open(Source::open(path)?, path)?,
            Format::Uue => uue::open(Source::open(path)?, path)?,
            f if f.is_tar() => Box::new(tar::TarReader::open(Source::open(path)?, path, f)?),
            f if f.is_single_stream() => Box::new(single::SingleReader::open(Source::open(path)?, path, f)?),
            _ => return Err(Error::NotAnArchive),
        };
        Ok(Archive { reader, path: path.to_path_buf() })
    }

    /// Opens a ZIP or 7z from an already-open source (a used-up archive
    /// read through its saved index).
    pub(crate) fn open_source(path: &Path, fmt: Format, src: std::sync::Arc<Source>, password: Option<&str>) -> Result<Archive> {
        let pw = password.filter(|p| !p.is_empty()).map(str::to_string);
        let reader: Box<dyn Reader> = match fmt {
            Format::Zip => Box::new(zip::ZipReader::open(src, path, pw)?),
            Format::SevenZ => Box::new(sevenz::SevenZReader::open(src, path, pw)?),
            Format::Tar => Box::new(tar::TarReader::open(src, path, fmt)?),
            _ => return Err(Error::Unsupported(format!("continuing {} jobs", fmt.label()))),
        };
        Ok(Archive { reader, path: path.to_path_buf() })
    }

    pub(crate) fn reader_mut(&mut self) -> &mut dyn Reader {
        self.reader.as_mut()
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn format(&self) -> Format {
        self.reader.format()
    }

    pub fn entries(&self) -> &[Entry] {
        self.reader.entries()
    }

    pub fn info(&self) -> ArchiveInfo {
        self.reader.info()
    }

    pub fn set_password(&mut self, password: Option<&str>) -> Result<()> {
        self.reader.set_password(password.filter(|p| !p.is_empty()).map(str::to_string))
    }

    /// Extracts with `ask` deciding each conflict when `overwrite` is `Ask`
    /// (without it, Ask behaves like Rename). Big extractions are journaled
    /// (they can continue after a crash or a full disk) when a journal folder
    /// is set; `save_space` uses the archive up as files come out.
    pub fn extract(&mut self, opts: &ExtractOptions, ask: Option<&plan::AskFn<'_>>, progress: &Progress) -> Result<ExtractReport> {
        progress.set_phase("plan");
        fs::create_dir_all(&opts.dest).map_err(|e| Error::at(&opts.dest, e))?;
        // Room and FAT32 first, before asking about any existing file.
        if ask.is_some() && opts.overwrite == Overwrite::Ask {
            job::preflight(&plan::plan(self.reader.entries(), &ExtractOptions { overwrite: Overwrite::Replace, ..opts.clone() }, None)?, opts)?;
        }
        let plan = plan::plan(self.reader.entries(), opts, ask)?;
        job::preflight(&plan, opts)?;
        let volumes = job::volume_lens(&self.volume_paths());
        let layout = if opts.save_space {
            let l = job::layout_for(self.reader.as_ref(), &self.path, &volumes, opts, &plan).map_err(|why| Error::Unsupported(format!("saving space while extracting ({why})")))?;
            if !self.reads_without_units(&l) {
                return Err(Error::Unsupported("saving space while extracting (layout)".into()));
            }
            // Nothing is touched unless the whole job fits, with a margin.
            job::fits(&l, plan.bytes, threads(opts.threads), &opts.dest)?;
            if opts.verify_first {
                // Every file checked before a single byte of the archive goes.
                progress.set_phase("verify");
                let r = self.reader.test(progress)?;
                if let Some(f) = r.failed.first() {
                    return Err(Error::Corrupt(format!("{}: {} (nothing was changed)", f.path, f.error)));
                }
                progress.reset_done();
                progress.set_phase("plan");
            }
            Some(l)
        } else {
            None
        };
        let journal = if layout.is_some() || plan.bytes >= job::JOURNAL_MIN.load(std::sync::atomic::Ordering::Relaxed) {
            let record = job::ExtractJob {
                archive: self.path.clone(),
                format: self.format(),
                volumes: volumes.clone(),
                mtime: job::mtime_of(&self.path),
                opts: opts.clone(),
                targets: plan.targets.iter().flatten().cloned().collect(),
                bytes: plan.bytes,
                files: plan.files,
                skipped: plan.skipped,
                encrypted: self.entries().iter().any(|e| e.encrypted) || self.info().encrypted_names,
                layout: layout.clone(),
                held: plan.held.clone(),
                ids: volumes.iter().map(|(p, _)| crate::fsx::file_id(p)).collect(),
            };
            crate::journal::Journal::create(&crate::resume::JobRecord::Extract(Box::new(record)))?.map(std::sync::Arc::new)
        } else {
            None
        };
        if layout.is_some() && journal.is_none() {
            return Err(Error::Unsupported("saving space while extracting (noJournal)".into()));
        }
        let releaser = match (&layout, &journal) {
            (Some(l), Some(j)) => {
                if l.mode != consume::ConsumeMode::Volumes {
                    // The archive's index, kept safe before anything is given back.
                    let src = crate::source::Source::open(&self.path)?;
                    let tail = j.side_path("tail");
                    consume::save_tail(&tail, &src, &l.tail).map_err(|e| Error::at(&tail, e))?;
                }
                let pending: std::collections::HashSet<usize> = plan.targets.iter().flatten().filter(|t| !t.is_dir).map(|t| t.index).collect();
                Some(consume::Releaser::new(l.clone(), &job::out_set(l, &pending, &plan.held)))
            }
            _ => None,
        };
        let setup = job::Setup { journal, releaser, done_files: 0, done_bytes: 0 };
        job::run(self.reader.as_mut(), &self.path, &plan, opts, progress, setup)
    }

    /// Opens the archive again with every unit's bytes read as zeros and
    /// checks the listing is the same: nothing outside the units (the index
    /// and what it needs) depends on bytes that will be given back.
    fn reads_without_units(&self, l: &consume::Layout) -> bool {
        // RAR parts are only ever deleted whole; a TAR's headers are inside its units by construction.
        if l.mode == consume::ConsumeMode::Volumes || self.format() == Format::Tar {
            return true;
        }
        let mask: Vec<(u64, u64)> = l.units.iter().flat_map(|u| u.ranges.iter().copied()).collect();
        let Ok(src) = crate::source::Source::open(&self.path).and_then(|s| s.masked(mask)) else { return false };
        let pw = self.reader.password();
        let Ok(again) = Archive::open_source(&self.path, self.format(), src, pw.as_deref()) else { return false };
        let key = |e: &Entry| (e.index, e.path.clone(), e.size, e.is_dir);
        again.entries().iter().map(key).eq(self.entries().iter().map(key))
    }

    /// How much room an extraction needs and whether saving space is possible.
    pub fn space_check(&self, opts: &ExtractOptions) -> SpaceCheck {
        let probe = ExtractOptions { overwrite: Overwrite::Replace, save_space: false, ..opts.clone() };
        let plan = plan::plan(self.reader.entries(), &probe, None).unwrap_or_default();
        let needed = if plan.targets.iter().any(Option::is_some) { plan.bytes } else { self.entries().iter().filter(|e| !e.is_dir).map(|e| e.size).sum() };
        let volumes = job::volume_lens(&self.volume_paths());
        let fs = crate::fsx::fs_kind(&opts.dest);
        let too_large = (fs == crate::fsx::FsKind::Fat32)
            .then(|| plan.targets.iter().flatten().find(|t| !t.is_dir && t.size > crate::fsx::FAT32_MAX_FILE).map(|t| t.archive_path.clone()))
            .flatten();
        let (save_space, save_space_reason) = match job::layout_for(self.reader.as_ref(), &self.path, &volumes, &ExtractOptions { save_space: true, ..probe.clone() }, &plan) {
            Ok(l) => (Some(SaveSpace { mode: l.mode, peak: l.peak(&l.order(), threads(opts.threads)).min(needed + (256 << 20)) }), None),
            Err(why) => (None, Some(why.to_string())),
        };
        SpaceCheck {
            needed,
            free: crate::fsx::free_space(&opts.dest),
            archive_size: volumes.iter().map(|v| v.1).sum(),
            same_disk: crate::fsx::same_volume(&self.path, &opts.dest),
            fs,
            too_large,
            save_space,
            save_space_reason,
        }
    }

    /// The archive's files on disk (several for split archives).
    pub fn volume_paths(&self) -> Vec<PathBuf> {
        let v = self.reader.volume_paths();
        if v.is_empty() {
            vec![self.path.clone()]
        } else {
            v
        }
    }

    pub fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        let (bytes, files) = self.entries().iter().filter(|e| !e.is_dir).fold((0, 0), |(b, f), e| (b + e.size, f + 1));
        progress.set_totals(bytes, files);
        progress.set_phase("test");
        let mut r = self.reader.test(progress)?;
        r.elapsed_ms = progress.snapshot().elapsed_ms;
        Ok(r)
    }

    pub fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
        self.reader.read_entry(index, limit)
    }

    /// Where "Extract here" should go: straight into `parent` when everything
    /// already sits in one top folder (or it is a single file), otherwise in a
    /// new folder named after the archive. Never merges into an existing folder.
    pub fn smart_destination(&self, parent: &Path) -> PathBuf {
        let tops = crate::paths::top_levels(self.entries().iter().map(|e| e.path.as_str()));
        if tops.len() == 1 {
            let single = parent.join(crate::paths::sanitize_component(&tops[0]).unwrap_or_default());
            if !single.exists() {
                return parent.to_path_buf();
            }
        }
        crate::paths::unique_path(&parent.join(crate::paths::archive_stem(&self.path)))
    }
}

/// Opens what is left of a multi-part RAR a space-saving job is using up:
/// from its first remaining part, numbering entries as the whole set did.
pub(crate) fn open_rar_volumes(layout: &consume::Layout, password: Option<&str>) -> Result<Archive> {
    let k = layout.volumes.iter().position(|(p, _)| p.exists()).ok_or_else(|| Error::Other("every part of the archive is gone".into()))?;
    let first_member = |u: usize| layout.units.get(u).and_then(|u| u.members.first().copied());
    let offset = match (k, first_member(k)) {
        (0, _) => 0,
        (_, Some(f)) if layout.units[k - 1].members.last() == Some(&f) => f + 1,
        (_, Some(f)) => f,
        (_, None) => return Err(Error::Other("the archive no longer matches the interrupted job".into())),
    };
    let path = layout.volumes[k].0.clone();
    let reader = rar::open_at(&path, offset, password.filter(|p| !p.is_empty()).map(str::to_string))?;
    Ok(Archive { reader, path })
}

pub(crate) fn threads(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
    }
}

/// Where a file is written before it gets its real name: a power cut or a
/// crash never leaves a half-written file under the name of a complete one.
/// None when the name is too long for a suffix (the file is then written in place).
pub(crate) fn part_path(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_string_lossy();
    (name.len() + 7 <= 240).then(|| path.with_file_name(format!("{name}.azpart")))
}

/// Writes one file from a reader into its target, honouring mtime and mode.
/// On a read error the partial file is removed (unless `keep_broken`).
pub(crate) fn write_file(target: &Target, data: &mut dyn Read, ctx: &Ctx) -> Result<()> {
    if let Some(parent) = target.path.parent() {
        fs::create_dir_all(parent).map_err(|e| Error::at(parent, e))?;
    }
    if target.is_symlink {
        return write_symlink(target, data, ctx);
    }
    ctx.progress.set_current(&target.archive_path);
    // Never write through a link that is already there: replace the link itself.
    if fs::symlink_metadata(&target.path).is_ok_and(|m| m.file_type().is_symlink()) {
        fs::remove_file(&target.path).map_err(|e| Error::at(&target.path, e))?;
    } else if target.replace {
        clear_readonly(&target.path);
    } else if target.path.exists() {
        // Appeared since the plan was made: never overwrite it unasked.
        return Err(Error::at(&target.path, io::Error::from(io::ErrorKind::AlreadyExists)));
    }
    let part = part_path(&target.path);
    let write_to = part.as_deref().unwrap_or(&target.path);
    let file = if part.is_some() || target.replace { fs::File::create(write_to) } else { fs::OpenOptions::new().write(true).create_new(true).open(write_to) }
        .map_err(|e| Error::at(write_to, e))?;
    let mut w = ProgressWriter::new(io::BufWriter::with_capacity(512 * 1024, file), ctx.progress);
    let res = copy_big(&mut SourceErrors(data), &mut w).and_then(|n| {
        use std::io::Write;
        w.flush()?;
        Ok(n)
    });
    let file = w.into_inner().into_inner().map_err(|e| e.into_error());
    match res {
        Ok(n) => {
            let file = file.map_err(|e| Error::at(write_to, e))?;
            if let Some(m) = target.modified {
                let _ = file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(m.max(0) as u64));
            }
            if let Some(part) = &part {
                fs::rename(part, &target.path).map_err(|e| {
                    let _ = fs::remove_file(part);
                    Error::at(&target.path, e)
                })?;
            }
            set_mode(&target.path, target.mode);
            mark_zone(&target.path, ctx.zone.as_deref());
            {
                let mut r = ctx.report.lock();
                r.files += 1;
                r.bytes += n;
            }
            ctx.progress.file_done();
            if let Some(d) = ctx.durable {
                d.submit(durable::Written { index: target.index, file: Some(file), path: target.path.clone(), bytes: n, meta: false });
            }
            Ok(())
        }
        Err(e) => {
            drop(file);
            let err = map_read_error(e, &target.archive_path);
            if ctx.keep_broken && matches!(err, Error::Corrupt(_)) {
                // Damaged data: whatever could be read, under its real name.
                if let Some(part) = &part {
                    let _ = fs::rename(part, &target.path);
                }
            } else {
                // Cancelled, disk full, or not wanted: no half file left behind.
                let _ = fs::remove_file(write_to);
            }
            Err(err)
        }
    }
}

/// Hands a file some other code wrote (UnRAR) to the journal's flusher.
#[cfg(feature = "rar")]
pub(crate) fn written_elsewhere(target: &Target, ctx: &Ctx) {
    let Some(d) = ctx.durable else { return };
    // Flushing needs a handle with write access; a read-only file is let go
    // (a continued job writes it again).
    if let Ok(file) = fs::OpenOptions::new().write(true).open(&target.path) {
        d.submit(durable::Written { index: target.index, file: Some(file), path: target.path.clone(), bytes: target.size, meta: false });
    }
}

/// Marks failures of the archive side (decoders) as bad data, so they are
/// told apart from failures writing to disk (full disk, no permission).
pub(crate) struct SourceErrors<R>(pub R);

impl<R: Read> Read for SourceErrors<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf).map_err(
            |e| {
                if crate::error::is_cancel(&e) || e.kind() == io::ErrorKind::InvalidData {
                    e
                } else {
                    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
                }
            },
        )
    }
}

/// Read errors coming out of a decoder: checksum problems and bad passwords
/// arrive as io::Error; turn them back into something the UI can act on.
pub(crate) fn map_read_error(e: io::Error, path: &str) -> Error {
    if crate::error::is_cancel(&e) {
        return Error::Cancelled;
    }
    let text = e.to_string().to_ascii_lowercase();
    if text.contains("password") {
        return Error::WrongPassword;
    }
    if text.contains("crc")
        || text.contains("checksum")
        || text.contains("corrupt")
        || text.contains("invalid")
        || e.kind() == io::ErrorKind::InvalidData
        || e.kind() == io::ErrorKind::UnexpectedEof
    {
        return Error::Corrupt(format!("{path}: {e}"));
    }
    Error::Io(e)
}

fn write_symlink(target: &Target, data: &mut dyn Read, ctx: &Ctx) -> Result<()> {
    let mut link = String::new();
    data.take(4096).read_to_string(&mut link).map_err(|e| map_read_error(e, &target.archive_path))?;
    ctx.links.lock().push((target.path.clone(), link, target.archive_path.clone(), target.index));
    Ok(())
}

/// Creates the deferred links, each only if it resolves inside `dest` on the
/// real file system (following the links already made, component by component).
fn create_links(dest: &Path, ctx: &Ctx) {
    let links = std::mem::take(&mut *ctx.links.lock());
    for (path, link, name, index) in links {
        let created = cfg!(unix) && link_stays_inside(dest, &path, &link) && make_link(&path, &link).is_ok();
        let mut r = ctx.report.lock();
        if created {
            r.files += 1;
            ctx.progress.file_done();
            // A link has no data to flush, only its name in the folder.
            if let Some(d) = ctx.durable {
                d.submit(durable::Written { index, file: None, path: path.clone(), bytes: 0, meta: true });
            }
        } else {
            r.skipped += 1;
            r.warnings.push(format!("{name}: link to {link} was not created"));
        }
    }
}

pub(crate) fn link_stays_inside(dest: &Path, path: &Path, link: &str) -> bool {
    if link.is_empty() || link.starts_with('/') || link.starts_with('\\') || link.contains(':') {
        return false;
    }
    let (Ok(root), Some(parent)) = (fs::canonicalize(dest), path.parent()) else { return false };
    let Ok(mut cur) = fs::canonicalize(parent) else { return false };
    for part in link.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                if !cur.pop() {
                    return false;
                }
            }
            p => {
                cur.push(p);
                // Follow whatever is already there, so chains of links are judged by where they really go.
                if let Ok(real) = fs::canonicalize(&cur) {
                    cur = real;
                }
            }
        }
        if !cur.starts_with(&root) {
            return false;
        }
    }
    cur.starts_with(&root) && cur != root
}

#[cfg(unix)]
fn make_link(path: &Path, link: &str) -> io::Result<()> {
    if fs::symlink_metadata(path).is_ok() {
        fs::remove_file(path)?;
    }
    std::os::unix::fs::symlink(link, path)
}

#[cfg(not(unix))]
fn make_link(_path: &Path, _link: &str) -> io::Result<()> {
    Err(io::Error::other("links are not created on this system"))
}

/// Reads the Mark of the Web of a downloaded archive.
#[cfg(windows)]
pub(crate) fn zone_identifier(archive: &Path) -> Option<Vec<u8>> {
    let mut s = archive.as_os_str().to_owned();
    s.push(":Zone.Identifier");
    fs::read(PathBuf::from(s)).ok().filter(|z| z.windows(6).any(|w| w.eq_ignore_ascii_case(b"ZoneId")))
}

#[cfg(not(windows))]
pub(crate) fn zone_identifier(_archive: &Path) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
pub(crate) fn mark_zone(file: &Path, zone: Option<&[u8]>) {
    if let Some(z) = zone {
        let mut s = file.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        let _ = fs::write(PathBuf::from(s), z);
    }
}

#[cfg(not(windows))]
pub(crate) fn mark_zone(_file: &Path, _zone: Option<&[u8]>) {}

fn clear_readonly(p: &Path) {
    if let Ok(meta) = fs::metadata(p) {
        let mut perm = meta.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
        }
    }
}

#[cfg(unix)]
fn set_mode(p: &Path, mode: Option<u32>) {
    use std::os::unix::fs::PermissionsExt;
    if let Some(m) = mode {
        // Never setuid/setgid/sticky from an archive.
        let m = m & 0o777;
        if m != 0 {
            let _ = fs::set_permissions(p, fs::Permissions::from_mode(m));
        }
    }
}

#[cfg(not(unix))]
fn set_mode(p: &Path, mode: Option<u32>) {
    // Unix "no write bit for anyone" is the closest to Windows read-only.
    if let Some(m) = mode {
        if m & 0o222 == 0 && m != 0 {
            if let Ok(meta) = fs::metadata(p) {
                let mut perm = meta.permissions();
                perm.set_readonly(true);
                let _ = fs::set_permissions(p, perm);
            }
        }
    }
}

/// Reads up to `limit` bytes of a stream (for previews).
pub(crate) fn read_limited(r: &mut dyn Read, limit: u64) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    r.take(limit).read_to_end(&mut out)?;
    Ok(out)
}

/// Drains a stream through `progress`, for integrity tests.
pub(crate) fn drain(r: &mut dyn Read, progress: &Progress) -> io::Result<u64> {
    let mut sink = ProgressWriter::new(io::sink(), progress);
    copy_big(&mut SourceErrors(r), &mut sink)
}
