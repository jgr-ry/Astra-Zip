//! Opening archives, listing, extracting, testing and previewing entries.

mod plan;
mod rar;
mod sevenz;
mod single;
mod tar;
mod zip;

use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

pub use plan::{plan, Conflict, ConflictAnswer, ConflictChoice, Plan, Target};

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
        let ctx = Ctx { progress, report: &report, keep_broken: opts.keep_broken, threads: threads(opts.threads) };
        self.reader.extract(&plan, &ctx)?;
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
    if target.replace {
        clear_readonly(&target.path);
    }
    let file = fs::File::create(&target.path).map_err(|e| Error::at(&target.path, e))?;
    let mut w = ProgressWriter::new(io::BufWriter::with_capacity(512 * 1024, file), ctx.progress);
    let res = copy_big(data, &mut w).and_then(|n| {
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
    #[cfg(unix)]
    {
        // Only links that stay inside the destination; anything else could
        // make a later entry write outside it.
        let base = target.path.parent().unwrap_or(Path::new(""));
        let ok = !link.starts_with('/') && crate::paths::safe_join(Path::new(""), &format!("{}/{}", rel_dir(base, &ctx.report.lock().dest), link)).is_ok();
        if ok {
            if target.replace {
                let _ = fs::remove_file(&target.path);
            }
            std::os::unix::fs::symlink(&link, &target.path).map_err(|e| Error::at(&target.path, e))?;
            ctx.report.lock().files += 1;
            ctx.progress.file_done();
            return Ok(());
        }
    }
    let mut r = ctx.report.lock();
    r.skipped += 1;
    r.warnings.push(format!("{}: link to {link} was not created", target.archive_path));
    Ok(())
}

#[cfg(unix)]
fn rel_dir(dir: &Path, dest: &Path) -> String {
    dir.strip_prefix(dest).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default()
}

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
    copy_big(r, &mut sink)
}
