//! Continuing (or settling) jobs that stopped before their end: the computer
//! went off, the app crashed, the disk filled up, the user paused.

use std::{collections::HashSet, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{
    error::{Error, Result},
    journal::{Journal, Pending},
    progress::Progress,
    read::{
        consume::{ConsumeMode, Releaser},
        job::{self, ExtractJob, Setup},
        part_path, Archive, ExtractReport, Plan,
    },
    source::Source,
};

/// Every kind of job the journal can hold.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum JobRecord {
    Extract(Box<ExtractJob>),
    Create(Box<crate::write::moving::CreateJob>),
    Append(Box<crate::edit::AppendJob>),
    Pieces(Box<crate::volumes::PieceJob>),
}

/// What continuing a job gave.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Outcome {
    Extract(ExtractReport),
    Create(crate::write::CreateReport),
    /// An interrupted edit was undone: the archive is as it was before.
    Restored {
        archive: std::path::PathBuf,
    },
    /// A split or join finished.
    Pieces {
        paths: Vec<std::path::PathBuf>,
    },
}

pub use crate::journal::pending;

fn done_set(steps: &[serde_json::Value]) -> HashSet<usize> {
    let mut out = HashSet::new();
    for s in steps {
        if let Some(d) = s.get("d").and_then(|d| d.as_array()) {
            out.extend(d.iter().filter_map(|v| v.as_u64()).map(|v| v as usize));
        }
    }
    out
}

pub(crate) fn describe(id: &str, record: &Path, log: &Path) -> Option<Pending> {
    let (created, job, steps) = crate::journal::peek::<JobRecord>(record, log)?;
    Some(match job {
        JobRecord::Extract(j) => {
            let done = done_set(&steps);
            let (mut files_done, mut bytes_done) = (0, 0);
            for t in j.targets.iter().filter(|t| !t.is_dir && done.contains(&t.index)) {
                files_done += 1;
                bytes_done += t.size;
            }
            Pending {
                id: id.to_string(),
                created,
                kind: "extract".into(),
                archive: j.archive.clone(),
                target: j.opts.dest.clone(),
                bytes_total: j.bytes,
                bytes_done,
                files_total: j.files,
                files_done,
                consuming: j.layout.is_some(),
                moving: false,
                needs_password: j.encrypted,
            }
        }
        JobRecord::Create(j) => crate::write::moving::describe(id, created, &j, &steps),
        JobRecord::Pieces(j) => Pending {
            id: id.to_string(),
            created,
            kind: if j.join { "join" } else { "split" }.into(),
            archive: j.first.clone(),
            target: j.output.clone(),
            bytes_total: j.total,
            bytes_done: 0,
            files_total: 0,
            files_done: 0,
            consuming: true,
            moving: false,
            needs_password: false,
        },
        JobRecord::Append(j) => Pending {
            id: id.to_string(),
            created,
            kind: "append".into(),
            archive: j.archive.clone(),
            target: j.archive.clone(),
            bytes_total: 0,
            bytes_done: 0,
            files_total: 0,
            files_done: 0,
            consuming: false,
            moving: false,
            needs_password: false,
        },
    })
}

/// Continues a job where it stopped.
pub fn resume(id: &str, password: Option<&str>, progress: &Progress) -> Result<Outcome> {
    crate::util::init();
    let (journal, record, steps) = Journal::reopen::<JobRecord>(id)?;
    match record {
        JobRecord::Extract(j) => resume_extract(journal, *j, &steps, password, progress).map(Outcome::Extract),
        JobRecord::Create(j) => crate::write::moving::resume(journal, *j, &steps, password, progress).map(Outcome::Create),
        JobRecord::Append(j) => crate::edit::undo_append(journal, *j, &steps).map(|archive| Outcome::Restored { archive }),
        JobRecord::Pieces(j) => crate::volumes::resume(journal, *j, progress).map(|paths| Outcome::Pieces { paths }),
    }
}

/// Settles a job without continuing it, losing nothing: a half-done
/// extraction's partial files go; a used-up archive becomes a normal one
/// holding whatever wasn't extracted yet; an archive being filled is
/// finished with what it holds (originals not moved yet stay where they are).
pub fn discard(id: &str, password: Option<&str>) -> Result<()> {
    let (journal, record, steps) = Journal::reopen::<JobRecord>(id)?;
    match record {
        JobRecord::Extract(j) => {
            let done = done_set(&steps);
            for t in j.targets.iter().filter(|t| !t.is_dir && !done.contains(&t.index)) {
                if let Some(p) = part_path(&t.path) {
                    let _ = std::fs::remove_file(p);
                }
            }
            if let Some(layout) = &j.layout {
                same_files(&j)?;
                if j.encrypted && j.format == crate::Format::SevenZ && password.is_none_or(str::is_empty) {
                    return Err(Error::PasswordRequired);
                }
                let out = out_of(&j, &done);
                let prior = job::settle_state(&steps);
                if prior.0.is_some() || prior.1 {
                    job::settle_kept(&journal, layout, &job::left_from(layout, &out), j.format, password, prior)?;
                } else {
                    let r = Releaser::new(layout.clone(), &out);
                    job::settle(&journal, r, j.format, password, None)?;
                }
            }
            journal.finish();
            Ok(())
        }
        JobRecord::Create(j) => crate::write::moving::settle(journal, *j, &steps),
        JobRecord::Append(j) => crate::edit::undo_append(journal, *j, &steps).map(|_| ()),
        // Half a split or join can't be left half: it is finished.
        JobRecord::Pieces(j) => crate::volumes::resume(journal, *j, &Progress::new()).map(|_| ()),
    }
}

/// The entries out of a space-saving job so far.
fn out_of(j: &ExtractJob, done: &HashSet<usize>) -> HashSet<usize> {
    let pending: HashSet<usize> = j.targets.iter().filter(|t| !t.is_dir && !done.contains(&t.index)).map(|t| t.index).collect();
    j.layout.as_ref().map(|l| job::out_set(l, &pending, &j.held)).unwrap_or_default()
}

/// Refuses an archive that isn't the one the job started with (a new
/// download under the same name): its bytes must not be given back.
fn same_files(j: &ExtractJob) -> Result<()> {
    for ((p, _), id) in j.volumes.iter().zip(&j.ids) {
        if let (Some(id), Some(now)) = (id, crate::fsx::file_id(p)) {
            if *id != now {
                return Err(Error::Other(format!("{} is not the file this job started with; it was left untouched", p.display())));
            }
        }
    }
    Ok(())
}

fn resume_extract(journal: Journal, j: ExtractJob, steps: &[serde_json::Value], password: Option<&str>, progress: &Progress) -> Result<ExtractReport> {
    if j.encrypted && password.is_none_or(str::is_empty) {
        return Err(Error::PasswordRequired);
    }
    let done = done_set(steps);
    if j.layout.is_some() {
        same_files(&j)?;
    }
    // Everything was out and what is left of the archive was being rebuilt: finish that.
    if let Some(layout) = &j.layout {
        let prior = job::settle_state(steps);
        if prior.0.is_some() || prior.1 {
            let out = out_of(&j, &done);
            let damaged = job::settle_kept(&journal, layout, &job::left_from(layout, &out), j.format, password, prior)?;
            journal.finish();
            let mut r = ExtractReport { dest: j.opts.dest.clone(), files: done.len() as u64, save_space: true, ..Default::default() };
            r.warnings.extend(damaged.into_iter().map(|d| format!("{d}: damaged; kept as far as it could be read")));
            return Ok(r);
        }
    }
    let mut archive = match &j.layout {
        Some(l) if l.mode != ConsumeMode::Volumes => Archive::open_source(&j.archive, j.format, Source::open_consumed(&l.volumes, job::saved_index(&journal, l)?)?, password)?,
        Some(l) => crate::read::open_rar_volumes(l, password)?,
        None => {
            let same = j.volumes.iter().all(|(p, len)| std::fs::metadata(p).is_ok_and(|m| m.len() == *len)) && job::mtime_of(&j.archive) == j.mtime;
            if !same {
                return Err(Error::Other("the archive changed or is missing since the job started, so it can't continue".into()));
            }
            Archive::open_as(&j.archive, j.format, password)?
        }
    };
    let entries = archive.entries().to_vec();
    let by_index: std::collections::HashMap<usize, &crate::Entry> = entries.iter().map(|e| (e.index, e)).collect();
    let max = j.targets.iter().map(|t| t.index + 1).max().unwrap_or(0).max(entries.iter().map(|e| e.index + 1).max().unwrap_or(0));
    let mut plan = Plan { targets: vec![None; max], skipped: j.skipped, ..Default::default() };
    let (mut done_files, mut done_bytes) = (0, 0);
    for t in &j.targets {
        let pending = !t.is_dir && !done.contains(&t.index);
        // Every file still to write must be exactly where the job left it.
        if pending && by_index.get(&t.index).is_none_or(|e| e.path != t.archive_path) {
            return Err(Error::Other("the archive no longer matches the interrupted job".into()));
        }
        if t.is_dir {
            plan.targets[t.index] = Some(t.clone());
        } else if !pending {
            done_files += 1;
            done_bytes += t.size;
            // Flushed under its temporary name, renamed when the power went.
            if !t.path.exists() {
                if let Some(p) = part_path(&t.path).filter(|p| p.exists()) {
                    let _ = std::fs::rename(p, &t.path);
                }
            }
        } else {
            let mut t = t.clone();
            t.replace = true;
            plan.bytes += t.size;
            plan.files += 1;
            let i = t.index;
            plan.targets[i] = Some(t);
        }
    }
    job::preflight(&plan, &j.opts)?;
    let releaser = j.layout.clone().map(|l| Releaser::new(l, &out_of(&j, &done)));
    let setup = Setup { journal: Some(Arc::new(journal)), releaser, done_files, done_bytes };
    let path = archive.path().to_path_buf();
    job::run(archive.reader_mut(), &path, &plan, &j.opts, progress, setup)
}
