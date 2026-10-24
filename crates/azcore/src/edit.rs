//! Changing an existing archive: add, delete, rename, new folder, comment.
//!
//! ZIP edits copy every untouched entry byte-for-byte (no recompression, no
//! decryption), so editing a 10 GB ZIP to delete one file takes seconds.
//! 7z and TAR are rebuilt (their data is one stream). The new archive is
//! written next to the old one and swapped in only when complete.

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    entry::normalize_path,
    error::{Error, Result},
    format::{self, Format},
    progress::Progress,
    read::{Archive, ExtractOptions, Overwrite},
    source::Source,
    write::{collect, create, CreateOptions, Level},
    zipw::{
        build::{write_zip, Item, ItemData, ZipMethod, ZipOptions},
        raw,
    },
};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
pub enum EditOp {
    Add { sources: Vec<PathBuf>, into: String },
    Delete { paths: Vec<String> },
    Rename { from: String, to: String },
    NewFolder { path: String },
    Comment { text: String },
}

#[derive(Debug, Clone)]
pub struct EditOptions {
    pub password: Option<String>,
    pub level: Level,
    pub zip_method: ZipMethod,
    pub threads: usize,
    pub smart_store: bool,
}

impl Default for EditOptions {
    fn default() -> Self {
        Self { password: None, level: Level::Normal, zip_method: ZipMethod::Deflate, threads: 0, smart_store: true }
    }
}

fn under(name: &str, prefix: &str) -> bool {
    name == prefix || (name.len() > prefix.len() && name.starts_with(prefix) && name.as_bytes()[prefix.len()] == b'/')
}

fn rename_prefix(name: &str, from: &str, to: &str) -> String {
    format!("{to}{}", &name[from.len()..])
}

pub fn edit(path: &Path, ops: &[EditOp], opts: &EditOptions, progress: &Progress) -> Result<()> {
    crate::util::init();
    if crate::source::volume_set(path).len() > 1 {
        return Err(Error::Unsupported("editing split archives; join them first".into()));
    }
    let fmt = format::detect(path)?;
    if !fmt.can_edit() {
        return Err(Error::Unsupported(format!("editing {} archives (convert it to ZIP or 7Z first)", fmt.label())));
    }
    if fmt == Format::Zip {
        edit_zip(path, ops, opts, progress)
    } else {
        edit_rebuild(path, fmt, ops, opts, progress)
    }
}

fn edit_zip(path: &Path, ops: &[EditOp], opts: &EditOptions, progress: &Progress) -> Result<()> {
    let src = Source::open(path)?;
    let (entries, comment) = raw::read_central(&src)?;
    let mut comment = String::from_utf8_lossy(&comment).into_owned();
    let encrypted = entries.iter().any(|e| e.h.flags & 1 != 0);
    if encrypted && ops.iter().any(|o| matches!(o, EditOp::Add { .. })) {
        // New files must get the same password, and it must be the right one.
        let pw = opts.password.as_deref().filter(|p| !p.is_empty()).ok_or(Error::PasswordRequired)?;
        let mut check = Archive::open(path, None)?;
        check.set_password(Some(pw))?;
    }

    let mut items: Vec<Item> = entries
        .into_iter()
        .filter_map(|e| {
            let name = normalize_path(&e.name_lossy());
            if name.is_empty() {
                return None;
            }
            let is_dir = e.h.name.ends_with(b"/");
            Some(Item {
                name,
                size: if is_dir { 0 } else { e.h.usize },
                mtime: crate::util::dos_to_unix(e.h.dos_date, e.h.dos_time).unwrap_or(0),
                mode: e.h.ext_attr >> 16,
                data: ItemData::Raw(Arc::clone(&src), Box::new(e)),
            })
        })
        .collect();

    for op in ops {
        progress.check()?;
        match op {
            EditOp::Delete { paths } => {
                let paths: Vec<String> = paths.iter().map(|p| normalize_path(p)).filter(|p| !p.is_empty()).collect();
                items.retain(|it| !paths.iter().any(|p| under(&it.name, p)));
            }
            EditOp::Rename { from, to } => {
                let (from, to) = (normalize_path(from), normalize_path(to));
                if from.is_empty() || to.is_empty() {
                    return Err(Error::Other("empty name".into()));
                }
                if items.iter().any(|it| under(&it.name, &to)) && !under(&to, &from) {
                    return Err(Error::Other(format!("“{to}” already exists in the archive")));
                }
                for it in items.iter_mut().filter(|it| under(&it.name, &from)) {
                    it.name = rename_prefix(&it.name, &from, &to);
                }
            }
            EditOp::NewFolder { path } => {
                let p = normalize_path(path);
                if !p.is_empty() && !items.iter().any(|it| it.name == p) {
                    items.push(Item { name: p, data: ItemData::Dir, size: 0, mtime: now(), mode: 0o040755 });
                }
            }
            EditOp::Comment { text } => comment = text.clone(),
            EditOp::Add { sources, into } => {
                let into = normalize_path(into);
                let added = collect(sources, &[], (!into.is_empty()).then_some(into.as_str()), &[path.to_path_buf()], progress)?;
                let new_items = added.into_zip_items();
                let names: HashSet<&str> = new_items.iter().filter(|i| !matches!(i.data, ItemData::Dir)).map(|i| i.name.as_str()).collect();
                // Replaced files go; existing folders stay (no duplicate folder entries).
                items.retain(|it| !names.contains(it.name.as_str()));
                let existing: HashSet<String> = items.iter().map(|i| i.name.clone()).collect();
                items.extend(new_items.into_iter().filter(|i| !(matches!(i.data, ItemData::Dir) && existing.contains(&i.name))));
            }
        }
    }

    let total: u64 = items.iter().map(|i| i.size).sum();
    progress.set_totals(total, items.len() as u64);
    progress.set_phase("write");
    let zo = ZipOptions {
        method: if opts.level == Level::Store { ZipMethod::Store } else { opts.zip_method },
        level: if opts.zip_method == ZipMethod::Zstd { opts.level.zstd() } else { opts.level.deflate() },
        // New files in an encrypted ZIP get the same protection.
        password: opts.password.clone().filter(|p| encrypted && !p.is_empty()),
        threads: opts.threads,
        smart_store: opts.smart_store,
        comment,
    };
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tmp = tempfile::Builder::new().prefix(".astrazip-").suffix(".part").tempfile_in(dir).map_err(|e| Error::at(dir, e))?;
    let file = tmp.reopen()?;
    write_zip(std::io::BufWriter::with_capacity(1 << 20, file), items, &zo, progress)?;
    drop(src);
    replace(tmp, path)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Swaps the finished temp file in for the original.
fn replace(tmp: tempfile::NamedTempFile, path: &Path) -> Result<()> {
    // Windows can't rename over a file that is open; our readers are closed by now.
    tmp.persist(path).map_err(|e| Error::at(path, e.error))?;
    crate::util::normal_permissions(path);
    Ok(())
}

fn edit_rebuild(path: &Path, fmt: Format, ops: &[EditOp], opts: &EditOptions, progress: &Progress) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let work = tempfile::Builder::new().prefix(".astrazip-edit-").tempdir_in(dir).map_err(|e| Error::at(dir, e))?;
    let root = work.path().join("content");
    let (solid, encrypt_names) = {
        progress.set_phase("extract");
        let mut a = Archive::open(path, opts.password.as_deref())?;
        let info = a.info();
        let eo = ExtractOptions { dest: root.clone(), overwrite: Overwrite::Replace, threads: opts.threads, ..Default::default() };
        let report = a.extract(&eo, None, progress)?;
        // Rebuilding from a partial copy would silently drop files: refuse.
        if !report.warnings.is_empty() || report.skipped > 0 {
            return Err(Error::Corrupt(format!("some files could not be read, so the archive was left untouched ({})", report.warnings.join("; "))));
        }
        (info.solid, info.encrypted_names)
    };
    progress.reset_done();
    fs::create_dir_all(&root)?;
    for op in ops {
        progress.check()?;
        match op {
            EditOp::Delete { paths } => {
                for p in paths {
                    if let Ok(Some(t)) = crate::paths::safe_join(&root, p) {
                        let _ = if t.is_dir() { fs::remove_dir_all(&t) } else { fs::remove_file(&t) };
                    }
                }
            }
            EditOp::Rename { from, to } => {
                let (Ok(Some(a)), Ok(Some(b))) = (crate::paths::safe_join(&root, from), crate::paths::safe_join(&root, to)) else {
                    return Err(Error::Other("bad name".into()));
                };
                if b.exists() {
                    return Err(Error::Other(format!("“{to}” already exists in the archive")));
                }
                if let Some(parent) = b.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::rename(&a, &b).map_err(|e| Error::at(&a, e))?;
            }
            EditOp::NewFolder { path: p } => {
                if let Ok(Some(t)) = crate::paths::safe_join(&root, p) {
                    fs::create_dir_all(&t)?;
                }
            }
            EditOp::Comment { .. } => {}
            EditOp::Add { sources, into } => {
                let target = match crate::paths::safe_join(&root, into) {
                    Ok(Some(t)) => t,
                    _ => root.clone(),
                };
                fs::create_dir_all(&target)?;
                for s in sources {
                    let name = s.file_name().ok_or_else(|| Error::Other("no name".into()))?;
                    copy_tree(s, &target.join(name))?;
                }
            }
        }
    }
    let sources: Vec<PathBuf> = fs::read_dir(&root)?.flatten().map(|e| e.path()).collect();
    if sources.is_empty() {
        return Err(Error::Other("the archive would be empty".into()));
    }
    let out = work.path().join(format!("new.{}", fmt.extension()));
    let co = CreateOptions {
        output: out.clone(),
        format: fmt,
        sources,
        level: opts.level,
        password: opts.password.clone(),
        solid,
        encrypt_names,
        threads: opts.threads,
        smart_store: opts.smart_store,
        overwrite: true,
        ..Default::default()
    };
    create(&co, progress)?;
    // Same folder, so an atomic rename: never a copy over the original.
    fs::rename(&out, path).map_err(|e| Error::at(path, e))?;
    crate::util::normal_permissions(path);
    Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(from).map_err(|e| Error::at(from, e))?;
    if meta.file_type().is_symlink() {
        // Links to files are copied as files; links to folders are skipped (they can loop).
        if fs::metadata(from).is_ok_and(|m| m.is_file()) {
            fs::copy(from, to).map_err(|e| Error::at(from, e))?;
        }
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(to)?;
        for e in fs::read_dir(from)?.flatten() {
            copy_tree(&e.path(), &to.join(e.file_name()))?;
        }
    } else {
        fs::copy(from, to).map_err(|e| Error::at(from, e))?;
    }
    Ok(())
}

/// An append in place, journaled so a crash can be undone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppendJob {
    pub archive: PathBuf,
}

pub(crate) fn undo_append(journal: crate::journal::Journal, j: AppendJob) -> Result<PathBuf> {
    journal.finish();
    Ok(j.archive)
}
