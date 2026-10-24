//! An extraction as a job: planned, journaled (so it can continue after a
//! crash or a full disk), optionally using the archive up as it goes.

use std::{
    collections::HashSet,
    fs,
    io::BufWriter,
    path::{Path, PathBuf},
    sync::Arc,
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use super::{
    consume::{self, ConsumeMode, Layout, Releaser},
    create_links,
    durable::Syncer,
    plan::{Plan, Target},
    threads, Ctx, ExtractOptions, ExtractReport, Reader,
};
use crate::{
    error::{Error, Result},
    format::Format,
    fsx,
    journal::Journal,
    progress::Progress,
    source::Source,
    zipw::{raw, ZipOut},
};

/// Extractions smaller than this finish too fast to be worth continuing.
pub(crate) static JOURNAL_MIN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(256 << 20);

/// What the journal keeps about an extraction.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExtractJob {
    pub archive: PathBuf,
    pub format: Format,
    pub volumes: Vec<(PathBuf, u64)>,
    /// The archive's modification time when the job started (a normal job
    /// refuses to continue on an archive that changed since).
    pub mtime: i64,
    pub opts: ExtractOptions,
    pub targets: Vec<Target>,
    pub bytes: u64,
    pub files: u64,
    pub skipped: u64,
    pub encrypted: bool,
    pub layout: Option<Layout>,
}

pub(crate) fn mtime_of(p: &Path) -> i64 {
    fs::metadata(p).map(|m| crate::util::mtime_secs(&m)).unwrap_or(0)
}

pub(crate) fn volume_lens(paths: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    paths.iter().map(|p| (p.clone(), fs::metadata(p).map(|m| m.len()).unwrap_or(0))).collect()
}

/// Checks made before anything is written: a file too big for FAT32, and
/// (unless saving space) whether the destination has room at all.
pub(crate) fn preflight(plan: &Plan, opts: &ExtractOptions) -> Result<()> {
    if fsx::fs_kind(&opts.dest) == fsx::FsKind::Fat32 {
        if let Some(t) = plan.targets.iter().flatten().find(|t| !t.is_dir && t.size > fsx::FAT32_MAX_FILE) {
            return Err(Error::FileTooLarge(t.archive_path.clone()));
        }
    }
    if !opts.save_space {
        if let Some(free) = fsx::free_space(&opts.dest) {
            // Files being replaced give their space back.
            let replaced: u64 = plan.targets.iter().flatten().filter(|t| t.replace).filter_map(|t| fs::metadata(&t.path).ok()).map(|m| m.len()).sum();
            let needed = plan.bytes.saturating_sub(replaced);
            if needed > free.saturating_add(1 << 20) {
                return Err(Error::NoSpace { path: opts.dest.clone(), needed, free });
            }
        }
    }
    Ok(())
}

/// Entries that need no writing count as out from the start: folders, and
/// entries not extracted (skipped conflicts: their copy goes with the archive).
pub(crate) fn initially_out(entries: &[crate::Entry], plan: &Plan) -> HashSet<usize> {
    entries.iter().filter(|e| plan.get(e.index).is_none_or(|t| t.is_dir)).map(|e| e.index).collect()
}

/// Decides whether and how this extraction can use the archive up.
pub(crate) fn layout_for(reader: &dyn Reader, archive: &Path, volumes: &[(PathBuf, u64)], opts: &ExtractOptions, plan: &Plan) -> std::result::Result<Layout, consume::Reason> {
    if !opts.selection.is_empty() || opts.base.as_deref().is_some_and(|b| !b.trim_matches('/').is_empty()) {
        return Err("selection");
    }
    if crate::journal::dir().is_none() {
        return Err("noJournal");
    }
    if !fsx::same_volume(archive, &opts.dest) {
        return Err("otherDisk");
    }
    if volumes.iter().any(|(p, _)| fs::OpenOptions::new().write(true).open(p).is_err()) {
        return Err("readOnly");
    }
    let parts = reader.consume_units()?;
    let mode = if reader.format() == Format::Rar {
        ConsumeMode::Volumes
    } else {
        consume::mode_for(archive.parent().unwrap_or(Path::new(".")))
    };
    let layout = consume::build(mode, volumes.to_vec(), parts)?;
    // No gain: one solid block (or volume) holds nearly everything.
    let peak = layout.peak(&layout.order());
    if layout.units.is_empty() || peak >= plan.bytes + (256 << 20) && layout.units.len() <= 1 {
        return Err("solid");
    }
    Ok(layout)
}

pub(crate) struct Setup {
    pub journal: Option<Arc<Journal>>,
    pub releaser: Option<Releaser>,
    /// Counted before this run (a continued job).
    pub done_files: u64,
    pub done_bytes: u64,
}

/// Runs a planned extraction and settles the journal and the archive.
pub(crate) fn run(reader: &mut dyn Reader, archive: &Path, plan: &Plan, opts: &ExtractOptions, progress: &Progress, setup: Setup) -> Result<ExtractReport> {
    let consuming = setup.releaser.is_some();
    let report = Mutex::new(ExtractReport {
        dest: opts.dest.clone(),
        skipped: plan.skipped,
        files: setup.done_files,
        bytes: setup.done_bytes,
        save_space: consuming,
        ..Default::default()
    });
    progress.set_totals(plan.bytes + setup.done_bytes, plan.files + setup.done_files);
    progress.add_bytes(setup.done_bytes);
    for t in plan.targets.iter().flatten().filter(|t| t.is_dir) {
        fs::create_dir_all(&t.path).map_err(|e| Error::at(&t.path, e))?;
        report.lock().dirs += 1;
    }
    progress.set_phase("extract");
    let order = setup.releaser.as_ref().map(|r| r.layout().entry_order());
    let tail = setup.journal.as_ref().map(|j| j.side_path("tail"));
    let syncer = setup.journal.as_ref().map(|j| Syncer::start(Arc::clone(j), setup.releaser));
    let res = {
        let ctx = Ctx {
            progress,
            report: &report,
            // A damaged file is kept as far as it could be read: its archive
            // copy stays too, but the user gets what there is.
            keep_broken: opts.keep_broken || consuming,
            threads: threads(opts.threads),
            links: Mutex::new(Vec::new()),
            zone: super::zone_identifier(archive),
            durable: syncer.as_ref(),
            order: order.as_deref(),
        };
        let res = reader.extract(plan, &ctx);
        if res.is_ok() {
            create_links(&opts.dest, &ctx);
            // Folder times last: writing files inside a folder bumps its mtime.
            for t in plan.targets.iter().flatten().filter(|t| t.is_dir) {
                if let Some(m) = t.modified {
                    let _ = filetime::set_file_mtime(&t.path, filetime::FileTime::from_unix_time(m, 0));
                }
            }
        }
        res
    };
    if consuming {
        progress.set_phase("sync");
    }
    let (releaser, sync_error) = match syncer {
        Some(s) => s.finish(),
        None => (None, None),
    };
    let mut report = report.into_inner();
    report.elapsed_ms = progress.snapshot().elapsed_ms;
    let journal = setup.journal;
    match res {
        Ok(()) => {
            if let Some(mut r) = releaser {
                let (freed, total) = (r.freed_bytes, r.layout().total_len());
                if let Some(why) = &r.failed {
                    report.warnings.push(format!("space could not be given back while extracting ({why}); it was freed at the end"));
                }
                if r.all_out() {
                    match r.delete_all() {
                        Ok(()) => report.archive_removed = true,
                        Err(e) => report.warnings.push(format!("the archive could not be deleted: {e}")),
                    }
                } else {
                    let held = r.held_entries();
                    let layout = r.layout().clone();
                    drop(r);
                    match salvage(&layout, tail.as_deref(), &held, reader.format()) {
                        Ok(true) => report.warnings.push(format!("{} file(s) could not be extracted cleanly; the archive now holds only them", held.len())),
                        _ => report.warnings.push(format!("{} file(s) could not be extracted cleanly; what is left of the archive was kept", held.len())),
                    }
                }
                report.freed_bytes = if report.archive_removed { total } else { freed };
            }
            if let Some(e) = sync_error {
                report.warnings.push(format!("the job journal could not be updated: {e}"));
            }
            finish(journal);
            Ok(report)
        }
        Err(e) => {
            let resumable = consuming || e.is_disk_full() || matches!(e, Error::Io(_) | Error::IoAt { .. });
            if !resumable || journal.is_none() {
                finish(journal);
                return Err(e);
            }
            drop(journal);
            Err(match e {
                Error::Cancelled => Error::Paused,
                e => e,
            })
        }
    }
}

fn finish(journal: Option<Arc<Journal>>) {
    if let Some(j) = journal.and_then(|j| Arc::try_unwrap(j).ok()) {
        j.finish();
    }
}

/// What is left of a used-up ZIP becomes a small, valid ZIP holding just
/// the files that could not be extracted. Other formats stay as they are.
fn salvage(layout: &Layout, tail: Option<&Path>, held: &[usize], format: Format) -> Result<bool> {
    if format != Format::Zip || layout.mode == ConsumeMode::Volumes {
        return Ok(false);
    }
    let saved = match (layout.mode, tail) {
        (ConsumeMode::Truncate, Some(t)) => consume::load_tail(t).map_err(|e| Error::at(t, e))?,
        _ => Vec::new(),
    };
    let src = Source::open_consumed(&layout.volumes, saved)?;
    let (cd, comment, _) = raw::read_central_full(&src)?;
    let first = layout.volumes[0].0.clone();
    let out_path = if layout.volumes.len() > 1 {
        let name = first.file_name().and_then(|s| s.to_str()).unwrap_or("archive.zip");
        first.with_file_name(name.rsplit_once('.').map(|(h, _)| h).unwrap_or(name))
    } else {
        first.clone()
    };
    let dir = out_path.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let tmp = tempfile::Builder::new().prefix(".astrazip-").suffix(".part").tempfile_in(&dir).map_err(|e| Error::at(&dir, e))?;
    {
        let mut out = ZipOut::new(BufWriter::with_capacity(1 << 20, tmp.reopen().map_err(|e| Error::at(tmp.path(), e))?))?;
        let mut held = held.to_vec();
        held.sort_unstable();
        for i in held {
            if let Some(e) = cd.get(i) {
                raw::copy_entry(&mut out, &src, e, None)?;
            }
        }
        let w = out.finish(&comment)?;
        w.into_inner().map_err(|e| Error::Io(e.into_error()))?.sync_all()?;
    }
    drop(src);
    for (p, _) in &layout.volumes {
        let _ = fs::remove_file(p);
    }
    tmp.persist(&out_path).map_err(|e| Error::at(&out_path, e.error))?;
    crate::util::normal_permissions(&out_path);
    Ok(true)
}

/// `salvage` for a job being settled without continuing.
pub(crate) fn salvage_public(layout: &Layout, tail: Option<&Path>, held: &[usize]) -> Result<bool> {
    salvage(layout, tail, held, Format::Zip)
}
