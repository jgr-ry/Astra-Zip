//! Creating archives.

mod collect;
pub mod moving;
mod sevenz;
mod stream;

use std::{
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

pub use collect::{collect, Collected};
pub(crate) use sevenz::methods as sevenz_methods;

use crate::{
    error::{Error, Result},
    format::Format,
    progress::Progress,
    zipw::build::{write_zip, ZipMethod, ZipOptions},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    Store,
    Fastest,
    Fast,
    #[default]
    Normal,
    Maximum,
    Ultra,
}

impl Level {
    pub fn deflate(self) -> i32 {
        match self {
            Level::Store => 0,
            Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 6,
            Level::Maximum => 8,
            Level::Ultra => 9,
        }
    }
    pub fn zstd(self) -> i32 {
        match self {
            Level::Store => 1,
            Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 6,
            Level::Maximum => 12,
            Level::Ultra => 19,
        }
    }
    pub fn lzma(self) -> u32 {
        match self {
            Level::Store => 0,
            Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 5,
            Level::Maximum => 7,
            Level::Ultra => 9,
        }
    }
    pub fn bzip2(self) -> u32 {
        match self {
            Level::Store | Level::Fastest => 1,
            Level::Fast => 3,
            Level::Normal => 6,
            Level::Maximum | Level::Ultra => 9,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CreateOptions {
    pub output: PathBuf,
    pub format: Format,
    /// Files and folders to add; each lands in the archive under its own name.
    pub sources: Vec<PathBuf>,
    pub level: Level,
    pub zip_method: ZipMethod,
    pub password: Option<String>,
    /// 7z: also hide the file names (the archive can't be listed without the password).
    pub encrypt_names: bool,
    /// 7z: one compressed stream for many files (smaller, slower to pick single files).
    pub solid: bool,
    pub threads: usize,
    /// Split the result into pieces of this many bytes (.001, .002…).
    pub volume_size: Option<u64>,
    pub comment: String,
    /// Glob patterns to leave out (e.g. "*.tmp", "node_modules").
    pub exclude: Vec<String>,
    /// Store files that are already compressed (photos, videos, archives).
    pub smart_store: bool,
    /// Delete the sources after the archive was written and verified.
    pub delete_sources: bool,
    /// ZIP: move the files into the archive, deleting each original as soon
    /// as its copy is safely in (no room needed for both; can continue
    /// after a crash).
    pub move_files: bool,
    /// Put everything inside this folder in the archive.
    pub root_folder: Option<String>,
    /// Replace `output` if it exists (otherwise a free name is chosen).
    pub overwrite: bool,
    /// Make a self-extracting .exe (ZIP only): the extractor program first,
    /// the ZIP right after it. Runs on any Windows PC without Astra Zip.
    pub sfx: bool,
    /// The extractor program (`azsfx.exe`); found next to this program when unset.
    pub sfx_stub: Option<PathBuf>,
}

impl Default for CreateOptions {
    fn default() -> Self {
        Self {
            output: PathBuf::new(),
            format: Format::Zip,
            sources: Vec::new(),
            level: Level::Normal,
            zip_method: ZipMethod::Deflate,
            password: None,
            encrypt_names: false,
            solid: true,
            threads: 0,
            volume_size: None,
            comment: String::new(),
            exclude: Vec::new(),
            smart_store: true,
            delete_sources: false,
            move_files: false,
            root_folder: None,
            overwrite: false,
            sfx: false,
            sfx_stub: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateReport {
    /// The archive (or its first volume).
    pub output: PathBuf,
    pub volumes: Vec<PathBuf>,
    pub files: u64,
    pub input_bytes: u64,
    pub output_bytes: u64,
    pub elapsed_ms: u64,
    /// Originals deleted because they were moved into the archive.
    pub moved_files: u64,
    pub warnings: Vec<String>,
}

/// A good default name next to the first source: "Photos.zip", "Archive.7z".
pub fn suggested_output(sources: &[PathBuf], format: Format) -> PathBuf {
    let first = sources.first().cloned().unwrap_or_else(|| PathBuf::from("Archive"));
    let dir = first.parent().map(Path::to_path_buf).unwrap_or_default();
    let stem = if sources.len() == 1 {
        let name = first.file_name().and_then(|s| s.to_str()).unwrap_or("Archive").to_string();
        if first.is_dir() {
            name
        } else {
            crate::paths::split_ext(&name).0.to_string()
        }
    } else {
        dir.file_name().and_then(|s| s.to_str()).unwrap_or("Archive").to_string()
    };
    crate::paths::unique_path(&dir.join(format!("{stem}.{}", format.extension())))
}

/// Finds the self-extractor program and checks the request fits it.
fn sfx_stub(opts: &CreateOptions) -> Result<PathBuf> {
    if opts.format != Format::Zip {
        return Err(Error::Unsupported("self-extracting archives are made from ZIP".into()));
    }
    if opts.password.as_deref().is_some_and(|p| !p.is_empty()) {
        return Err(Error::Unsupported("a self-extracting archive can't have a password (it couldn't ask for it)".into()));
    }
    let candidate = opts.sfx_stub.clone().or_else(|| {
        let exe = std::env::current_exe().ok()?;
        let dir = exe.parent()?;
        ["azsfx.exe", "resources/azsfx.exe", "sfx/azsfx.exe"].iter().map(|n| dir.join(n)).find(|p| p.exists())
    });
    candidate.filter(|p| p.is_file()).ok_or_else(|| Error::Other("the self-extractor (azsfx.exe) is missing from this installation".into()))
}

pub(crate) fn unique_output(p: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let parent = p.parent().unwrap_or(Path::new(""));
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("archive");
    let (stem, ext) = crate::paths::split_ext(name);
    (2..).map(|i| parent.join(format!("{stem} ({i}){ext}"))).find(|c| !taken(c)).expect("a free name")
}

/// A temporary name next to the output.
pub(crate) fn temp_base(dir: &Path) -> PathBuf {
    let mut r = [0u8; 6];
    let _ = getrandom::fill(&mut r);
    dir.join(format!(".astrazip-{}.part", r.iter().map(|b| format!("{b:02x}")).collect::<String>()))
}

/// The archive being written; removed unless it was finished.
struct Pending(Option<crate::volumes::SplitFile>);

impl Drop for Pending {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f.discard();
        }
    }
}

/// Creates an archive. Writes to temporary files next to the output and
/// renames them at the end, so a cancelled or failed run leaves nothing behind.
pub fn create(opts: &CreateOptions, progress: &Progress) -> Result<CreateReport> {
    crate::util::init();
    if !opts.format.can_write() {
        return Err(Error::Unsupported(format!("creating {} archives", opts.format.label())));
    }
    if opts.password.is_some() && !opts.format.supports_password() {
        return Err(Error::Unsupported(format!("passwords in {} archives (use ZIP or 7Z)", opts.format.label())));
    }
    if opts.sources.is_empty() {
        return Err(Error::Other("nothing to compress".into()));
    }
    if opts.move_files && opts.format != Format::Zip {
        return Err(Error::Unsupported(format!("moving files into a {} archive (use ZIP)", opts.format.label())));
    }
    let stub = if opts.sfx { Some(sfx_stub(opts)?) } else { None };
    let opts = &if opts.sfx { CreateOptions { output: opts.output.with_extension("exe"), volume_size: None, ..opts.clone() } } else { opts.clone() };
    // Compressing a file onto itself would destroy it.
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    if opts.output.is_dir() || opts.sources.iter().any(|s| canon(s) == canon(&opts.output)) {
        return Err(Error::Other("the archive can't replace one of the files being compressed; choose another name".into()));
    }
    // A name is taken if the archive, or the first piece of a split set, exists.
    let taken = |p: &Path| p.exists() || crate::volumes::piece(p, 1).exists();
    let output = if opts.overwrite || !taken(&opts.output) { opts.output.clone() } else { unique_output(&opts.output, taken) };
    let dir = output.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    fs::create_dir_all(&dir).map_err(|e| Error::at(&dir, e))?;

    progress.set_phase("scan");
    let collected = collect(&opts.sources, &opts.exclude, opts.root_folder.as_deref(), std::slice::from_ref(&output), progress)?;
    if opts.format.is_single_stream() && (collected.files != 1 || collected.items.len() != 1) {
        return Err(Error::Unsupported(format!("{} holds exactly one file; use TAR.{} for folders or several files", opts.format.label(), opts.format.label())));
    }
    progress.set_totals(collected.bytes, collected.files);
    progress.set_phase("compress");
    if opts.move_files {
        return moving::create_moving(opts, &output, collected, stub.as_deref(), crate::read::threads(opts.threads), progress);
    }
    // What "delete the originals" may delete: exactly what went into the archive.
    let added_files: Vec<crate::zipw::build::Origin> = if opts.delete_sources {
        collected.items.iter().filter_map(|i| i.path.clone().map(|path| crate::zipw::build::Origin { path, size: i.size, mtime: i.mtime })).collect()
    } else {
        Vec::new()
    };
    let added_dirs: Vec<PathBuf> = if opts.delete_sources { collected.items.iter().filter_map(|i| i.dir_path.clone()).collect() } else { Vec::new() };

    let files = collected.files;
    let input_bytes = collected.bytes;
    let threads = crate::read::threads(opts.threads);

    // Written straight into its pieces when split: never a whole copy to cut up afterwards.
    let mut out = Pending(Some(crate::volumes::SplitFile::create(&temp_base(&dir), opts.volume_size).map_err(|e| Error::at(&dir, e))?));
    let w = out.0.as_mut().expect("open");
    match opts.format {
        Format::Zip => {
            if let Some(stub) = &stub {
                // The ZIP's offsets then count from the start of the .exe, as
                // every reader (and our extractor) expects.
                let mut s = fs::File::open(stub).map_err(|e| Error::at(stub, e))?;
                std::io::copy(&mut s, w).map_err(|e| Error::at(stub, e))?;
            }
            let zo = ZipOptions {
                method: if opts.level == Level::Store { ZipMethod::Store } else { opts.zip_method },
                level: if opts.zip_method == ZipMethod::Zstd { opts.level.zstd() } else { opts.level.deflate() },
                password: opts.password.clone().filter(|p| !p.is_empty()),
                threads,
                smart_store: opts.smart_store,
                comment: opts.comment.clone(),
            };
            let bw = write_zip(BufWriter::with_capacity(1 << 20, w), collected.into_zip_items(), &zo, progress)?;
            bw.into_inner().map_err(|e| Error::from_io(e.into_error()))?;
        }
        Format::SevenZ => sevenz::write(w, collected, opts, threads, progress)?,
        f if f.is_tar() => stream::write_tar(w, collected, f, opts.level, threads, progress)?,
        f if f.is_single_stream() => stream::write_single(w, collected, f, opts.level, threads, progress)?,
        _ => unreachable!(),
    }
    progress.check()?;
    let volumes = out.0.take().expect("open").finish(&output).map_err(|e| Error::at(&output, e))?;
    let output_bytes = volumes.iter().map(|v| fs::metadata(v).map(|m| m.len()).unwrap_or(0)).sum();

    let mut warnings = Vec::new();
    if opts.delete_sources {
        progress.set_phase("verify");
        let mut a = crate::read::Archive::open(&volumes[0], opts.password.as_deref())?;
        let report = a.test(&Progress::new())?;
        if !report.failed.is_empty() {
            return Err(Error::Corrupt("the new archive did not verify; sources were kept".into()));
        }
        let keep: Vec<PathBuf> = volumes.iter().map(|v| canon(v)).collect();
        for f in &added_files {
            if keep.contains(&canon(&f.path)) {
                continue;
            }
            match moving::delete_original(f) {
                Ok(true) => {}
                Ok(false) => warnings.push(format!("{} changed while it was being compressed, so it was kept", f.path.display())),
                Err(e) => warnings.push(format!("{} could not be deleted: {e}", f.path.display())),
            }
        }
        // Folders only when empty now (excluded files, or the archive itself, stay).
        let mut dirs = added_dirs;
        dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
        for d in dirs {
            let _ = fs::remove_dir(&d);
        }
    }
    let first = volumes[0].clone();
    Ok(CreateReport { output: first, volumes, files, input_bytes, output_bytes, elapsed_ms: progress.snapshot().elapsed_ms, moved_files: 0, warnings })
}
