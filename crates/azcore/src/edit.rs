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
        raw, ZipOut,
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
    let (entries, comment, cd_start) = raw::read_central_full(&src)?;
    let all_bytes: u64 = entries.iter().map(|e| e.h.csize).sum();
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

    // Only adding: the new files go after the existing ones, in place, with
    // no copy of the archive (a crash is undone from the journal). Replaced
    // files leave their old bytes behind, so that is only done when they are
    // few, or when there is no room for a rewrite.
    let append_only = ops.iter().all(|o| matches!(o, EditOp::Add { .. } | EditOp::NewFolder { .. } | EditOp::Comment { .. }));
    let kept: u64 = items.iter().filter_map(|i| if let ItemData::Raw(_, e) = &i.data { Some(e.h.csize) } else { None }).sum();
    let garbage = all_bytes.saturating_sub(kept);
    let room_for_rewrite = crate::fsx::free_space(dir).is_none_or(|free| free > src.len() + total);
    // Every entry must lie before the old index (it gets overwritten).
    let all_before = items.iter().all(|i| match &i.data {
        ItemData::Raw(_, e) => raw::local_data(&src, e).is_ok_and(|(d, _)| d.checked_add(e.h.csize).is_some_and(|end| end <= cd_start)),
        _ => true,
    });
    if append_only && all_before && crate::journal::dir().is_some() && (garbage <= src.len() / 10 || !room_for_rewrite) {
        let in_order = items.iter().take_while(|i| matches!(i.data, ItemData::Raw(..))).count();
        if items[in_order..].iter().all(|i| !matches!(i.data, ItemData::Raw(..))) {
            let (old, new): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| matches!(i.data, ItemData::Raw(..)));
            let old: Vec<(crate::zipw::Header, u64)> = old
                .into_iter()
                .filter_map(|i| match i.data {
                    ItemData::Raw(_, e) => Some((e.h, e.offset)),
                    _ => None,
                })
                .collect();
            drop(src);
            return append_in_place(path, cd_start, old, new, &zo, progress);
        }
    }
    if !room_for_rewrite {
        let free = crate::fsx::free_space(dir).unwrap_or(0);
        return Err(Error::NoSpace { path: dir.to_path_buf(), needed: src.len() + total, free });
    }
    let tmp = tempfile::Builder::new().prefix(".astrazip-").suffix(".part").tempfile_in(dir).map_err(|e| Error::at(dir, e))?;
    let file = tmp.reopen()?;
    let w = write_zip(std::io::BufWriter::with_capacity(1 << 20, file), items, &zo, progress)?;
    w.into_inner().map_err(|e| Error::from_io(e.into_error()))?;
    drop(src);
    replace(tmp, path)
}

/// Writes new entries over the old central directory and a new one after
/// them. The old directory is saved in the journal first; any failure (or a
/// crash, when the job is continued) puts it back.
fn append_in_place(path: &Path, cd_start: u64, old: Vec<(crate::zipw::Header, u64)>, new: Vec<Item>, zo: &ZipOptions, progress: &Progress) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let len = fs::metadata(path).map_err(|e| Error::at(path, e))?.len();
    let job = AppendJob { archive: path.to_path_buf(), cd_start, len, id: crate::fsx::file_id(path) };
    let journal = crate::journal::Journal::create(&crate::resume::JobRecord::Append(Box::new(job.clone())))?.ok_or_else(|| Error::Other("no journal folder".into()))?;
    let tail_path = journal.side_path("tail");
    {
        let src = Source::open(path)?;
        crate::read::consume::save_tail(&tail_path, &src, &[(cd_start, len)]).map_err(|e| Error::at(&tail_path, e))?;
    }
    let res = (|| -> Result<()> {
        let mut f = fs::OpenOptions::new().read(true).write(true).open(path).map_err(|e| Error::at(path, e))?;
        f.seek(SeekFrom::Start(cd_start)).map_err(|e| Error::at(path, e))?;
        let mut out = ZipOut::resume(std::io::BufWriter::with_capacity(1 << 20, f), cd_start, old);
        crate::zipw::build::write_items(&mut out, new, zo, progress, None)?;
        let mut w = out.finish(zo.comment.as_bytes()).map_err(|e| Error::at(path, e))?;
        w.flush().map_err(|e| Error::at(path, e))?;
        let mut f = w.into_inner().map_err(|e| Error::at(path, e.into_error()))?;
        let end = f.metadata().map(|m| m.len()).unwrap_or(0);
        let pos = f.stream_position().map_err(|e| Error::at(path, e))?;
        // A shorter result than before: cut the old bytes left past the end.
        if end > pos {
            f.set_len(pos).map_err(|e| Error::at(path, e))?;
        }
        f.sync_all().map_err(|e| Error::at(path, e))
    })();
    match res {
        Ok(()) => {
            // Done: a crash from here on must not undo it.
            let _ = journal.append(&[serde_json::json!({ "done": true })]);
            journal.finish();
            Ok(())
        }
        Err(e) => {
            restore(&job, &tail_path)?;
            journal.finish();
            Err(e)
        }
    }
}

/// Puts the archive back as it was before an in-place append.
fn restore(job: &AppendJob, tail_path: &Path) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let saved = crate::read::consume::load_tail(tail_path).map_err(|e| Error::at(tail_path, e))?;
    let mut f = fs::OpenOptions::new().write(true).open(&job.archive).map_err(|e| Error::at(&job.archive, e))?;
    f.set_len(job.cd_start).map_err(|e| Error::at(&job.archive, e))?;
    for (at, bytes) in saved {
        f.seek(SeekFrom::Start(at)).map_err(|e| Error::at(&job.archive, e))?;
        f.write_all(&bytes).map_err(|e| Error::at(&job.archive, e))?;
    }
    f.set_len(job.len).map_err(|e| Error::at(&job.archive, e))?;
    f.sync_all().map_err(|e| Error::at(&job.archive, e))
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
    // Rebuilding unpacks everything next to the archive and packs it again.
    if let (Some(free), Ok(a)) = (crate::fsx::free_space(dir), Archive::open(path, opts.password.as_deref())) {
        let needed = a.info().unpacked + fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if needed > free {
            return Err(Error::NoSpace { path: dir.to_path_buf(), needed, free });
        }
    }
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
    /// Where the old central directory started, and the old length.
    pub cd_start: u64,
    pub len: u64,
    #[serde(default)]
    pub id: Option<(u64, u64)>,
}

/// An append that didn't finish is undone: the archive is as it was. One
/// that finished (only its journal was left) is kept as it is.
pub(crate) fn undo_append(journal: crate::journal::Journal, j: AppendJob, steps: &[serde_json::Value]) -> Result<PathBuf> {
    if steps.iter().any(|s| s.get("done").is_some()) {
        journal.finish();
        return Ok(j.archive);
    }
    let now = fs::metadata(&j.archive).map_err(|e| Error::at(&j.archive, e))?;
    if j.id.is_some() && crate::fsx::file_id(&j.archive) != j.id || now.len() < j.cd_start {
        return Err(Error::Other(format!("{} is not the file the interrupted edit was changing; it was left untouched", j.archive.display())));
    }
    restore(&j, &journal.side_path("tail"))?;
    journal.finish();
    Ok(j.archive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crashed_append_is_undone() {
        let dir = tempfile::tempdir().unwrap();
        crate::journal::test_dir();
        let src = dir.path().join("a");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("x.txt"), "hola ".repeat(5000)).unwrap();
        let zip = dir.path().join("a.zip");
        crate::create(&CreateOptions { output: zip.clone(), sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
        let original = fs::read(&zip).unwrap();
        let (_, _, cd_start) = raw::read_central_full(&Source::open(&zip).unwrap()).unwrap();
        let job = AppendJob { archive: zip.clone(), cd_start, len: original.len() as u64, id: crate::fsx::file_id(&zip) };
        let journal = crate::journal::Journal::create(&crate::resume::JobRecord::Append(Box::new(job))).unwrap().unwrap();
        crate::read::consume::save_tail(&journal.side_path("tail"), &Source::open(&zip).unwrap(), &[(cd_start, original.len() as u64)]).unwrap();
        let id = journal.id.clone();
        drop(journal);
        // Half an append: new bytes over the old directory, and then some.
        let mut broken = original[..cd_start as usize].to_vec();
        broken.extend(std::iter::repeat_n(0xAB, 9000));
        fs::write(&zip, &broken).unwrap();
        let out = crate::resume::resume(&id, None, &Progress::new()).unwrap();
        assert!(matches!(out, crate::resume::Outcome::Restored { .. }));
        assert_eq!(fs::read(&zip).unwrap(), original);
        assert!(!crate::journal::pending().iter().any(|p| p.id == id));
    }

    #[test]
    fn adding_appends_in_place() {
        let dir = tempfile::tempdir().unwrap();
        crate::journal::test_dir();
        let src = dir.path().join("a");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("x.txt"), "hola ".repeat(5000)).unwrap();
        let zip = dir.path().join("a.zip");
        crate::create(&CreateOptions { output: zip.clone(), sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
        let before = fs::read(&zip).unwrap();
        let (_, _, cd_start) = raw::read_central_full(&Source::open(&zip).unwrap()).unwrap();
        let more = dir.path().join("nuevo.bin");
        fs::write(&more, vec![7u8; 100_000]).unwrap();
        edit(&zip, &[EditOp::Add { sources: vec![more.clone()], into: "a".into() }], &EditOptions::default(), &Progress::new()).unwrap();
        let after = fs::read(&zip).unwrap();
        // The old entries' bytes are untouched (nothing was copied).
        assert_eq!(&after[..cd_start as usize], &before[..cd_start as usize]);
        let mut a = Archive::open(&zip, None).unwrap();
        let names: Vec<String> = a.entries().iter().map(|e| e.path.clone()).collect();
        assert!(names.contains(&"a/nuevo.bin".to_string()) && names.contains(&"a/x.txt".to_string()), "{names:?}");
        assert!(a.test(&Progress::new()).unwrap().failed.is_empty());
    }
}
