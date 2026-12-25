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
    /// Entries skipped because a file of that name was kept: their copy
    /// stays in the archive (a space-saving job never gives them up).
    #[serde(default)]
    pub held: Vec<usize>,
    /// Which files the volumes were (a different file under the same name is refused).
    #[serde(default)]
    pub ids: Vec<Option<(u64, u64)>>,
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

/// The entries a space-saving job counts as out from the start: every
/// entry of the archive except the files still to write and those `held`
/// (skipped conflicts keep their copy). Folders, names nothing is written
/// for, and files already done are out.
pub(crate) fn out_set(layout: &Layout, pending: &HashSet<usize>, held: &[usize]) -> HashSet<usize> {
    let held: HashSet<usize> = held.iter().copied().collect();
    layout.units.iter().flat_map(|u| u.members.iter().copied()).filter(|m| !pending.contains(m) && !held.contains(m)).collect()
}

/// The entries still to come out (pending or held): what a settled archive keeps.
pub(crate) fn left_from(layout: &Layout, out: &HashSet<usize>) -> Vec<usize> {
    let mut v: Vec<usize> = layout.units.iter().flat_map(|u| u.members.iter().copied()).filter(|m| !out.contains(m)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Room HatchZip-style: replays the job, and keeps a margin free so the disk never fills to zero.
pub(crate) fn fits(layout: &Layout, plan_bytes: u64, threads: usize, dest: &Path) -> Result<()> {
    let peak = layout.peak(&layout.order(), threads).min(plan_bytes + (256 << 20));
    let margin = (2u64 << 30).min(plan_bytes / 10 + (128 << 20));
    if let Some(free) = fsx::free_space(dest) {
        if peak + margin > free {
            return Err(Error::NoSpace { path: dest.to_path_buf(), needed: peak + margin, free });
        }
    }
    Ok(())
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
    // Another name for the same file would lose its copy too.
    if volumes.iter().any(|(p, _)| fsx::link_count(p).is_some_and(|n| n > 1)) {
        return Err("linked");
    }
    let parts = reader.consume_units()?;
    let mode = if reader.format() == Format::Rar {
        ConsumeMode::Volumes
    } else if reader.format() == Format::Tar {
        // A TAR is read from its start: holes in the middle would end it early.
        ConsumeMode::Truncate
    } else {
        consume::mode_for(archive.parent().unwrap_or(Path::new(".")))
    };
    let layout = consume::build(mode, volumes.to_vec(), parts)?;
    // No gain: one solid block (or volume) holds nearly everything.
    let peak = layout.peak(&layout.order(), 1);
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
    let password = reader.password();
    let password = password.as_deref();
    let consuming = setup.releaser.is_some();
    let report =
        Mutex::new(ExtractReport { dest: opts.dest.clone(), skipped: plan.skipped, files: setup.done_files, bytes: setup.done_bytes, save_space: consuming, ..Default::default() });
    progress.set_totals(plan.bytes + setup.done_bytes, plan.files + setup.done_files);
    progress.add_bytes(setup.done_bytes);
    for t in plan.targets.iter().flatten().filter(|t| t.is_dir) {
        fs::create_dir_all(&t.path).map_err(|e| Error::at(&t.path, e))?;
        report.lock().dirs += 1;
    }
    progress.set_phase("extract");
    let order = setup.releaser.as_ref().map(|r| r.layout().entry_order());
    let syncer = setup.journal.as_ref().map(|j| Syncer::start(Arc::clone(j), setup.releaser));
    let res = {
        let ctx = Ctx {
            progress,
            report: &report,
            // Saving space, a damaged file is not written at all: its copy
            // stays in the archive (which is never given up for it).
            keep_broken: opts.keep_broken && !consuming,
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
            if let Some(e) = sync_error {
                report.warnings.push(format!("the job journal could not be updated: {e}"));
            }
            let Some(r) = releaser else {
                finish(journal);
                return Ok(report);
            };
            if let Some(why) = &r.failed {
                report.warnings.push(format!("space could not be given back while extracting ({why}); it was freed at the end"));
            }
            let journal = journal.and_then(|j| Arc::try_unwrap(j).ok());
            let Some(journal) = journal else { return Ok(report) };
            match settle(&journal, r, reader.format(), password, None) {
                Ok(Settled::Removed { freed }) => {
                    report.archive_removed = true;
                    report.freed_bytes = freed;
                    journal.finish();
                }
                Ok(Settled::Kept { files, freed, damaged }) => {
                    report.freed_bytes = freed;
                    report.warnings.push(format!("{files} file(s) were not extracted (damaged or kept by choice); the archive now holds only them"));
                    report.warnings.extend(damaged.into_iter().map(|d| format!("{d}: damaged; kept as far as it could be read")));
                    journal.finish();
                }
                // The files are out; rebuilding what is left of the archive
                // failed (no room?). The job stays, to be continued later.
                Err(e) => report.warnings.push(format!("what is left of the archive could not be rebuilt yet ({e}); the job was kept to try again")),
            }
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

pub(crate) enum Settled {
    Removed { freed: u64 },
    Kept { files: usize, freed: u64, damaged: Vec<String> },
}

#[derive(Serialize, Deserialize)]
struct SettleStep {
    /// ZIP: where the new central directory goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    s: Option<u64>,
    /// 7z: the rebuilt archive is complete, only its rename may be missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    r: Option<bool>,
}

/// What a journal says about a settle already under way.
pub(crate) fn settle_state(steps: &[serde_json::Value]) -> (Option<u64>, bool) {
    let mut at = None;
    let mut repacked = false;
    for st in steps {
        if let Ok(x) = serde_json::from_value::<SettleStep>(st.clone()) {
            at = x.s.or(at);
            repacked |= x.r == Some(true);
        }
    }
    (at, repacked)
}

/// The end of a space-saving job: an archive fully extracted goes; what is
/// left of one that isn't (damaged files, conflicts kept) becomes a normal,
/// valid archive holding just that. The journal goes only once that is done.
pub(crate) fn settle(journal: &Journal, mut r: Releaser, format: Format, password: Option<&str>, prior: Option<(Option<u64>, bool)>) -> Result<Settled> {
    let total = r.layout().total_len();
    if r.all_out() && prior.is_none() {
        r.delete_all().map_err(Error::from_io)?;
        return Ok(Settled::Removed { freed: total });
    }
    let freed = r.freed_bytes;
    let mut kept = r.held_entries();
    kept.sort_unstable();
    let layout = r.layout().clone();
    drop(r);
    settle_kept(journal, &layout, &kept, format, password, prior.unwrap_or((None, false))).map(|damaged| Settled::Kept { files: kept.len(), freed, damaged })
}

pub(crate) fn settle_kept(journal: &Journal, layout: &Layout, kept: &[usize], format: Format, password: Option<&str>, prior: (Option<u64>, bool)) -> Result<Vec<String>> {
    match (layout.mode, format) {
        // The parts left are a valid set from the first one left.
        (ConsumeMode::Volumes, _) => Ok(Vec::new()),
        (_, Format::Zip) => rewrite_zip_index(journal, layout, kept, prior.0).map(|_| Vec::new()),
        (_, Format::SevenZ) => repack_7z(journal, layout, kept, password, prior.1),
        (_, Format::Tar) => end_tar(journal, layout, prior.0).map(|_| Vec::new()),
        _ => Ok(Vec::new()),
    }
}

pub(crate) fn saved_index(journal: &Journal, layout: &Layout) -> Result<Vec<(u64, Vec<u8>)>> {
    let p = journal.side_path("tail");
    match consume::load_tail(&p) {
        Ok(t) => Ok(t),
        // Never saved: the archive was never cut, its index is still in place.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && layout.volumes.iter().all(|(v, l)| fs::metadata(v).is_ok_and(|m| m.len() == *l)) => {
            let src = Source::open_consumed(&layout.volumes, Vec::new())?;
            let mut out = Vec::new();
            for &(a, b) in &layout.tail {
                let mut buf = vec![0u8; (b - a) as usize];
                raw::read_exact_at_pub(&src, a, &mut buf)?;
                out.push((a, buf));
            }
            Ok(out)
        }
        Err(e) => Err(Error::at(&p, e)),
    }
}

/// ZIP: a new central directory listing only the entries left, written in
/// place (no copy of anything): right after them when the archive was cut
/// from its end, over the old one when space was given back as holes.
fn rewrite_zip_index(journal: &Journal, layout: &Layout, kept: &[usize], prior: Option<u64>) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let src = Source::open_consumed(&layout.volumes, saved_index(journal, layout)?)?;
    let (cd, comment, cd_start) = raw::read_central_full(&src)?;
    // Where the new index goes, fixed once in the journal (a crash halfway
    // writes it again at the same place).
    let at = match prior {
        Some(p) => p,
        None => {
            let p = match layout.mode {
                ConsumeMode::Truncate => physical_end(layout).min(cd_start),
                _ => cd_start,
            };
            journal.append(&[SettleStep { s: Some(p), r: None }]).map_err(Error::from_io)?;
            p
        }
    };
    let entries: Vec<(crate::zipw::Header, u64)> = kept.iter().filter_map(|&i| cd.get(i)).map(|e| (e.h.clone(), e.offset)).collect();
    let bytes = ZipOut::resume(std::io::Cursor::new(Vec::new()), at, entries).finish(&comment).map_err(Error::from_io)?.into_inner();
    drop(src);
    // The volume `at` falls in (the last one starting at or before it).
    let mut start = 0;
    let mut target = None;
    for (v, (p, len)) in layout.volumes.iter().enumerate() {
        if start <= at && p.exists() {
            target = Some((v, start));
        }
        start += len;
    }
    let (v, vstart) = target.ok_or_else(|| Error::Other("the archive's parts are gone".into()))?;
    let path = &layout.volumes[v].0;
    let mut f = fs::OpenOptions::new().write(true).open(path).map_err(|e| Error::at(path, e))?;
    f.seek(SeekFrom::Start(at - vstart)).map_err(|e| Error::at(path, e))?;
    f.write_all(&bytes).map_err(|e| Error::at(path, e))?;
    f.set_len(at - vstart + bytes.len() as u64).map_err(|e| Error::at(path, e))?;
    f.sync_all().map_err(|e| Error::at(path, e))?;
    for (p, _) in &layout.volumes[v + 1..] {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

/// TAR: what is left from the start is already a TAR; it gets its end
/// marker back (two empty blocks) where it now ends.
fn end_tar(journal: &Journal, layout: &Layout, prior: Option<u64>) -> Result<()> {
    use std::io::{Seek, SeekFrom, Write};
    let at = match prior {
        Some(p) => p,
        None => {
            let p = physical_end(layout);
            journal.append(&[SettleStep { s: Some(p), r: None }]).map_err(Error::from_io)?;
            p
        }
    };
    let mut start = 0;
    let mut target = None;
    for (v, (p, len)) in layout.volumes.iter().enumerate() {
        if start <= at && p.exists() {
            target = Some((v, start));
        }
        start += len;
    }
    let (v, vstart) = target.ok_or_else(|| Error::Other("the archive's parts are gone".into()))?;
    let path = &layout.volumes[v].0;
    let mut f = fs::OpenOptions::new().write(true).open(path).map_err(|e| Error::at(path, e))?;
    f.seek(SeekFrom::Start(at - vstart)).map_err(|e| Error::at(path, e))?;
    f.write_all(&[0u8; 1024]).map_err(|e| Error::at(path, e))?;
    f.set_len(at - vstart + 1024).map_err(|e| Error::at(path, e))?;
    f.sync_all().map_err(|e| Error::at(path, e))?;
    for (p, _) in &layout.volumes[v + 1..] {
        let _ = fs::remove_file(p);
    }
    Ok(())
}

/// The logical end of what is still on the disk.
fn physical_end(layout: &Layout) -> u64 {
    let mut start = 0;
    let mut end = 0;
    for (p, len) in &layout.volumes {
        if let Ok(m) = fs::metadata(p) {
            if m.len() > 0 {
                end = start + m.len().min(*len);
            }
        }
        start += len;
    }
    end
}

/// 7z: the files left are decoded and packed into a new 7z that replaces the
/// old one (a 7z index can't be rewritten in place). Needs room for them.
fn repack_7z(journal: &Journal, layout: &Layout, kept: &[usize], password: Option<&str>, done: bool) -> Result<Vec<String>> {
    let first = layout.volumes[0].0.clone();
    let dir = first.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let tmp = dir.join(format!(".astrazip-{}.repack", journal.id));
    let mut damaged = Vec::new();
    if !done {
        let src = Source::open_consumed(&layout.volumes, saved_index(journal, layout)?)?;
        let reader = super::sevenz::SevenZReader::open(src, &first, password.map(str::to_string))?;
        let f = fs::File::create(&tmp).map_err(|e| Error::at(&tmp, e))?;
        let res = reader.repack_into(kept, BufWriter::with_capacity(1 << 20, f));
        match res {
            Ok(d) => damaged = d,
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                return Err(e);
            }
        }
        // Open for writing: Windows refuses to flush a file open only for reading.
        fs::OpenOptions::new().write(true).open(&tmp).and_then(|f| f.sync_all()).map_err(|e| Error::at(&tmp, e))?;
        journal.append(&[SettleStep { s: None, r: Some(true) }]).map_err(Error::from_io)?;
    }
    if tmp.exists() {
        fsx::rename_durable(&tmp, &first).map_err(|e| Error::at(&first, e))?;
    }
    for (p, _) in &layout.volumes[1..] {
        let _ = fs::remove_file(p);
    }
    Ok(damaged)
}

fn finish(journal: Option<Arc<Journal>>) {
    if let Some(j) = journal.and_then(|j| Arc::try_unwrap(j).ok()) {
        j.finish();
    }
}
