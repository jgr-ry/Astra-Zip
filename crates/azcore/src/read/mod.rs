//! Opening archives, listing, extracting, testing and previewing entries.

mod arj;
mod cab;
pub(crate) mod generic;
mod iso;
mod lzh;
pub(crate) mod lzw;
mod plan;
mod rar;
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
}

impl Default for ExtractOptions {
    fn default() -> Self {
        Self { dest: PathBuf::new(), selection: Vec::new(), base: None, flatten: false, overwrite: Overwrite::Ask, keep_broken: false, threads: 0 }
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
}

/// Shared extraction context passed to the format readers.
pub(crate) struct Ctx<'a> {
    pub progress: &'a Progress,
    pub report: &'a Mutex<ExtractReport>,
    pub keep_broken: bool,
    pub threads: usize,
    /// Symbolic links, created only after every file is written (a link
    /// made earlier could redirect a later write outside the destination).
    pub links: Mutex<Vec<(PathBuf, String, String)>>,
    /// The archive's "downloaded from the internet" mark (Windows), copied to
    /// every extracted file so SmartScreen and Office Protected View still apply.
    pub zone: Option<Vec<u8>>,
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
    /// (without it, Ask behaves like Rename).
    pub fn extract(&mut self, opts: &ExtractOptions, ask: Option<&plan::AskFn<'_>>, progress: &Progress) -> Result<ExtractReport> {
        progress.set_phase("plan");
        fs::create_dir_all(&opts.dest).map_err(|e| Error::at(&opts.dest, e))?;
        let plan = plan::plan(self.reader.entries(), opts, ask)?;
        let report = Mutex::new(ExtractReport { dest: opts.dest.clone(), skipped: plan.skipped, ..Default::default() });
        progress.set_totals(plan.bytes, plan.files);
        // Folders first, so empty ones exist and file writes never race on them.
        for t in plan.targets.iter().flatten().filter(|t| t.is_dir) {
            fs::create_dir_all(&t.path).map_err(|e| Error::at(&t.path, e))?;
            report.lock().dirs += 1;
        }
        progress.set_phase("extract");
        let ctx =
            Ctx { progress, report: &report, keep_broken: opts.keep_broken, threads: threads(opts.threads), links: Mutex::new(Vec::new()), zone: zone_identifier(&self.path) };
        self.reader.extract(&plan, &ctx)?;
        create_links(&opts.dest, &ctx);
        // Folder times last: writing files inside a folder bumps its mtime.
        for t in plan.targets.iter().flatten().filter(|t| t.is_dir) {
            if let Some(m) = t.modified {
                let _ = filetime::set_file_mtime(&t.path, filetime::FileTime::from_unix_time(m, 0));
            }
        }
        let mut report = report.into_inner();
        report.elapsed_ms = progress.snapshot().elapsed_ms;
        Ok(report)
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

pub(crate) fn threads(requested: usize) -> usize {
    if requested > 0 {
        requested
    } else {
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4)
    }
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
    }
    let file = if target.replace { fs::File::create(&target.path) } else { fs::OpenOptions::new().write(true).create_new(true).open(&target.path) }
        .map_err(|e| Error::at(&target.path, e))?;
    let mut w = ProgressWriter::new(io::BufWriter::with_capacity(512 * 1024, file), ctx.progress);
    let res = copy_big(&mut SourceErrors(data), &mut w).and_then(|n| {
        use std::io::Write;
        w.flush()?;
        Ok(n)
    });
    let file = w.into_inner().into_inner().map_err(|e| e.into_error());
    match res {
        Ok(n) => {
            let file = file.map_err(|e| Error::at(&target.path, e))?;
            if let Some(m) = target.modified {
                let _ = file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(m.max(0) as u64));
            }
            drop(file);
            set_mode(&target.path, target.mode);
            mark_zone(&target.path, ctx.zone.as_deref());
            let mut r = ctx.report.lock();
            r.files += 1;
            r.bytes += n;
            ctx.progress.file_done();
            Ok(())
        }
        Err(e) => {
            drop(file);
            if !ctx.keep_broken {
                let _ = fs::remove_file(&target.path);
            }
            Err(map_read_error(e, &target.archive_path))
        }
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
    ctx.links.lock().push((target.path.clone(), link, target.archive_path.clone()));
    Ok(())
}

/// Creates the deferred links, each only if it resolves inside `dest` on the
/// real file system (following the links already made, component by component).
fn create_links(dest: &Path, ctx: &Ctx) {
    let links = std::mem::take(&mut *ctx.links.lock());
    for (path, link, name) in links {
        let created = cfg!(unix) && link_stays_inside(dest, &path, &link) && make_link(&path, &link).is_ok();
        let mut r = ctx.report.lock();
        if created {
            r.files += 1;
            ctx.progress.file_done();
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
