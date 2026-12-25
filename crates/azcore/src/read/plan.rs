//! Deciding, before any byte is written, where each selected entry goes and
//! what happens with files that already exist. Doing this up front lets the
//! format readers extract in parallel without ever stopping to ask.

use std::{fs, path::PathBuf};

use serde::{Deserialize, Serialize};

use super::{ExtractOptions, Overwrite};
use crate::{
    entry::Entry,
    error::{Error, Result},
    paths::{safe_join, sanitize_component, unique_path},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Target {
    /// The entry this target is for (`Entry::index`).
    #[serde(rename = "i")]
    pub index: usize,
    #[serde(rename = "p")]
    pub path: PathBuf,
    #[serde(rename = "a")]
    pub archive_path: String,
    #[serde(rename = "d", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_dir: bool,
    #[serde(rename = "l", default, skip_serializing_if = "std::ops::Not::not")]
    pub is_symlink: bool,
    #[serde(rename = "s")]
    pub size: u64,
    #[serde(rename = "m", default)]
    pub modified: Option<i64>,
    #[serde(rename = "o", default)]
    pub mode: Option<u32>,
    /// The file exists and the user chose to replace it.
    #[serde(rename = "r", default, skip_serializing_if = "std::ops::Not::not")]
    pub replace: bool,
}

#[derive(Debug, Default)]
pub struct Plan {
    /// Indexed by `Entry::index`; None = not extracted.
    pub targets: Vec<Option<Target>>,
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    /// Entries left out because a file of that name was kept (they hold data
    /// the user didn't take: a space-saving job never gives them up).
    pub held: Vec<usize>,
}

impl Plan {
    pub fn get(&self, index: usize) -> Option<&Target> {
        self.targets.get(index).and_then(|t| t.as_ref())
    }

    pub fn wanted(&self) -> usize {
        self.targets.iter().filter(|t| t.as_ref().is_some_and(|t| !t.is_dir)).count()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub path: PathBuf,
    pub archive_path: String,
    pub existing_size: u64,
    pub existing_modified: Option<i64>,
    pub new_size: u64,
    pub new_modified: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConflictChoice {
    Replace,
    Skip,
    Rename,
    Cancel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictAnswer {
    pub choice: ConflictChoice,
    pub apply_to_all: bool,
}

pub type AskFn<'a> = dyn Fn(&Conflict) -> ConflictAnswer + Send + Sync + 'a;

fn selected(path: &str, selection: &[String]) -> bool {
    selection.is_empty()
        || selection.iter().any(|s| {
            let s = s.trim_matches('/');
            s.is_empty() || path == s || (path.len() > s.len() && path.starts_with(s) && path.as_bytes()[s.len()] == b'/')
        })
}

pub fn plan(entries: &[Entry], opts: &ExtractOptions, ask: Option<&AskFn<'_>>) -> Result<Plan> {
    let max_index = entries.iter().map(|e| e.index).max().map_or(0, |m| m + 1);
    let mut plan = Plan { targets: vec![None; max_index], ..Default::default() };
    let base = opts.base.as_deref().map(|b| b.trim_matches('/')).filter(|b| !b.is_empty());
    let mut sticky: Option<ConflictChoice> = None;
    let mut claimed: std::collections::HashSet<String> = std::collections::HashSet::new();

    for e in entries {
        if !selected(&e.path, &opts.selection) {
            continue;
        }
        let rel = match base {
            Some(b) => match e.path.strip_prefix(b).and_then(|r| r.strip_prefix('/')) {
                Some(r) => r,
                None => continue, // outside the folder being viewed, or the folder itself
            },
            None => e.path.as_str(),
        };
        if opts.flatten && e.is_dir {
            continue;
        }
        let path = if opts.flatten {
            match sanitize_component(rel.rsplit('/').next().unwrap_or(rel)) {
                Some(n) => opts.dest.join(n),
                None => continue,
            }
        } else {
            match safe_join(&opts.dest, rel) {
                Ok(Some(p)) => p,
                Ok(None) => continue,
                Err(bad) => return Err(Error::UnsafePath(bad)),
            }
        };

        let mut target = Target {
            index: e.index,
            path,
            archive_path: e.path.clone(),
            is_dir: e.is_dir,
            is_symlink: e.is_symlink,
            size: e.size,
            modified: e.modified,
            mode: e.mode,
            replace: false,
        };

        if !e.is_dir {
            // Two entries landing on the same name (duplicates in the archive,
            // or flattening): the later one gets a new name, never clobbers.
            if claimed.contains(&key(&target.path)) {
                target.path = unique_claimed(&target.path, &claimed);
            } else if let Ok(meta) = fs::symlink_metadata(&target.path) {
                if meta.is_dir() {
                    target.path = unique_path(&target.path);
                } else {
                    let decision = match opts.overwrite {
                        Overwrite::Replace => ConflictChoice::Replace,
                        Overwrite::Skip => ConflictChoice::Skip,
                        Overwrite::Rename => ConflictChoice::Rename,
                        Overwrite::Newer => {
                            let existing = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
                            match (e.modified, existing) {
                                (Some(n), Some(o)) if n > o => ConflictChoice::Replace,
                                _ => ConflictChoice::Skip,
                            }
                        }
                        Overwrite::Ask => match (sticky, ask) {
                            (Some(c), _) => c,
                            (None, Some(ask)) => {
                                let answer = ask(&Conflict {
                                    path: target.path.clone(),
                                    archive_path: e.path.clone(),
                                    existing_size: meta.len(),
                                    existing_modified: meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64),
                                    new_size: e.size,
                                    new_modified: e.modified,
                                });
                                if answer.apply_to_all {
                                    sticky = Some(answer.choice);
                                }
                                answer.choice
                            }
                            (None, None) => ConflictChoice::Rename,
                        },
                    };
                    match decision {
                        ConflictChoice::Replace => target.replace = true,
                        ConflictChoice::Skip => {
                            plan.skipped += 1;
                            plan.held.push(e.index);
                            continue;
                        }
                        ConflictChoice::Rename => target.path = unique_claimed(&target.path, &claimed),
                        ConflictChoice::Cancel => return Err(Error::Cancelled),
                    }
                }
            }
            claimed.insert(key(&target.path));
            plan.bytes += e.size;
            plan.files += 1;
        }
        plan.targets[e.index] = Some(target);
    }
    Ok(plan)
}

/// Windows and macOS file names ignore case: "Readme" and "README" are one file there.
fn key(p: &std::path::Path) -> String {
    let s = p.to_string_lossy();
    if cfg!(any(windows, target_os = "macos")) {
        s.to_lowercase()
    } else {
        s.into_owned()
    }
}

fn unique_claimed(p: &std::path::Path, claimed: &std::collections::HashSet<String>) -> PathBuf {
    let parent = p.parent().unwrap_or(std::path::Path::new(""));
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let (stem, ext) = crate::paths::split_ext(name);
    for i in 2.. {
        let c = parent.join(format!("{stem} ({i}){ext}"));
        if !c.exists() && !claimed.contains(&key(&c)) {
            return c;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(i: usize, p: &str, dir: bool) -> Entry {
        Entry { index: i, path: p.into(), is_dir: dir, size: 1, packed: None, modified: None, crc32: None, method: None, encrypted: false, is_symlink: false, mode: None }
    }

    #[test]
    fn selection_and_base() {
        let entries = vec![e(0, "docs", true), e(1, "docs/a.txt", false), e(2, "docs/2024/b.txt", false), e(3, "other.txt", false)];
        let dir = tempfile::tempdir().unwrap();
        let opts = ExtractOptions { dest: dir.path().into(), selection: vec!["docs/2024".into()], base: Some("docs".into()), ..Default::default() };
        let p = plan(&entries, &opts, None).unwrap();
        assert!(p.get(0).is_none() && p.get(1).is_none() && p.get(3).is_none());
        assert_eq!(p.get(2).unwrap().path, dir.path().join("2024/b.txt"));
    }

    #[test]
    fn duplicates_get_new_names() {
        let entries = vec![e(0, "a/x.txt", false), e(1, "b/x.txt", false)];
        let dir = tempfile::tempdir().unwrap();
        let opts = ExtractOptions { dest: dir.path().into(), flatten: true, ..Default::default() };
        let p = plan(&entries, &opts, None).unwrap();
        assert_eq!(p.get(0).unwrap().path, dir.path().join("x.txt"));
        assert_eq!(p.get(1).unwrap().path, dir.path().join("x (2).txt"));
    }
}
