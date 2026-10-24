//! Walking the files and folders to compress.

use std::{
    fs,
    path::{Path, PathBuf},
};

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::{
    error::{Error, Result},
    progress::Progress,
    util::{mtime_secs, unix_mode},
    zipw::build::{Item, ItemData},
};

pub struct CollectedItem {
    /// Archive path ('/'-separated, no trailing '/').
    pub name: String,
    /// None for a folder.
    pub path: Option<PathBuf>,
    pub dir_path: Option<PathBuf>,
    pub size: u64,
    pub mtime: i64,
    pub mode: u32,
}

pub struct Collected {
    pub items: Vec<CollectedItem>,
    pub files: u64,
    pub bytes: u64,
}

impl Collected {
    pub fn into_zip_items(self) -> Vec<Item> {
        self.items
            .into_iter()
            .map(|c| Item {
                name: c.name,
                data: match c.path {
                    Some(p) => ItemData::File(p),
                    None => ItemData::Dir,
                },
                size: c.size,
                mtime: c.mtime,
                mode: c.mode,
            })
            .collect()
    }
}

fn globs(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        b.add(Glob::new(p).map_err(|e| Error::Other(format!("pattern {p}: {e}")))?);
        // "node_modules" should also match "a/b/node_modules"
        if !p.contains('/') {
            b.add(Glob::new(&format!("**/{p}")).map_err(|e| Error::Other(e.to_string()))?);
        }
    }
    b.build().map_err(|e| Error::Other(e.to_string()))
}

/// Lists everything under `sources`. Folders keep their name as the top
/// level; `skip` holds paths never to include (the archive being written).
pub fn collect(sources: &[PathBuf], exclude: &[String], root: Option<&str>, skip: &[PathBuf], progress: &Progress) -> Result<Collected> {
    let set = globs(exclude)?;
    // Nor the job journals (they may live inside a folder being compressed).
    let skip: Vec<PathBuf> = skip.iter().cloned().chain(crate::journal::dir()).map(|p| fs::canonicalize(&p).unwrap_or(p)).collect();
    let mut out = Collected { items: Vec::new(), files: 0, bytes: 0 };
    let prefix = root.map(crate::entry::normalize_path).filter(|r| !r.is_empty());
    if let Some(r) = &prefix {
        out.items.push(CollectedItem { name: r.clone(), path: None, dir_path: None, size: 0, mtime: now(), mode: 0o040755 });
    }
    for src in sources {
        let name = src.file_name().and_then(|s| s.to_str()).map(str::to_string).ok_or_else(|| Error::Other(format!("{}: no file name", src.display())))?;
        let name = match &prefix {
            Some(r) => format!("{r}/{name}"),
            None => name,
        };
        walk(src, &name, &set, &skip, &mut out, progress)?;
    }
    Ok(out)
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn walk(path: &Path, name: &str, set: &GlobSet, skip: &[PathBuf], out: &mut Collected, progress: &Progress) -> Result<()> {
    progress.check()?;
    let leaf = name.rsplit('/').next().unwrap_or(name);
    // Astra Zip's own unfinished files (archives being written, parts) never go in.
    if leaf.starts_with(".astrazip-") || set.is_match(name) || set.is_match(leaf) {
        return Ok(());
    }
    let link_meta = fs::symlink_metadata(path).map_err(|e| Error::at(path, e))?;
    // Follow links to files; never links to folders (they can loop).
    let meta = if link_meta.file_type().is_symlink() {
        match fs::metadata(path) {
            Ok(m) if m.is_file() => m,
            _ => return Ok(()),
        }
    } else {
        link_meta
    };
    if !skip.is_empty() {
        if let Ok(canon) = fs::canonicalize(path) {
            if skip.contains(&canon) {
                return Ok(());
            }
        }
    }
    if meta.is_dir() {
        out.items.push(CollectedItem { name: name.to_string(), path: None, dir_path: Some(path.to_path_buf()), size: 0, mtime: mtime_secs(&meta), mode: unix_mode(&meta) });
        let mut children: Vec<_> = fs::read_dir(path).map_err(|e| Error::at(path, e))?.flatten().collect();
        children.sort_by_key(|e| e.file_name());
        for child in children {
            let Some(child_name) = child.file_name().to_str().map(str::to_string) else {
                continue;
            };
            walk(&child.path(), &format!("{name}/{child_name}"), set, skip, out, progress)?;
        }
    } else if meta.is_file() {
        out.files += 1;
        out.bytes += meta.len();
        out.items.push(CollectedItem {
            name: name.to_string(),
            path: Some(path.to_path_buf()),
            dir_path: None,
            size: meta.len(),
            mtime: mtime_secs(&meta),
            mode: unix_mode(&meta),
        });
    }
    Ok(())
}
