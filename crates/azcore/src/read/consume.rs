//! Extracting without needing room for the archive *and* its contents.
//!
//! As files come out, the parts of the archive that held them are given back
//! to the disk, so the archive shrinks while the extracted files grow. The
//! order is always: the file is written and flushed to the disk, that fact
//! is in the journal (flushed too), and only then is the archive's copy
//! released. A power cut at any point leaves either the archive's copy or a
//! complete, durable file, never neither; the job continues from the journal.
//!
//! Three ways to give space back, chosen by what the disk and archive allow:
//! - **Punch** (NTFS, ReFS, ext4, XFS, Btrfs, APFS…): the released ranges
//!   become holes; the archive keeps its length and its index, any order works.
//! - **Truncate** (FAT32, exFAT…): files come out from the end of the archive
//!   backwards and the archive is cut shorter behind them. Its index (at the
//!   end) is saved in the journal first, and read from there afterwards.
//! - **Volumes** (multi-part RAR): each part is deleted once every file in it
//!   is out.
//!
//! What is released is decided per *unit*: a ZIP entry, a 7z block, a RAR
//! volume. A unit goes only when every file in it is safely out; damaged
//! files are never released, so nothing is lost that wasn't already lost.

use std::{
    collections::{HashMap, HashSet},
    fs::{File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    entry::{normalize_path, Entry},
    fsx,
    source::Source,
    zipw::raw,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConsumeMode {
    Punch,
    Truncate,
    Volumes,
}

/// A piece of the archive that is released as a whole.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Unit {
    /// Logical byte ranges (over all volumes) the unit occupies.
    #[serde(rename = "r")]
    pub ranges: Vec<(u64, u64)>,
    /// Entries (by index) that must all be out before it goes.
    #[serde(rename = "m")]
    pub members: Vec<usize>,
    /// Volumes mode: the volume this unit is.
    #[serde(rename = "v", default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<usize>,
    /// Bytes its files take once extracted.
    #[serde(rename = "s")]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub mode: ConsumeMode,
    /// Every physical file of the archive with its original length.
    pub volumes: Vec<(PathBuf, u64)>,
    pub units: Vec<Unit>,
    /// Ranges that are never released while the job runs (headers, the
    /// self-extractor in front of a ZIP…).
    pub keep: Vec<(u64, u64)>,
    /// Truncate mode: the archive's index at its end, saved in the journal
    /// before the archive is first cut.
    pub tail: Vec<(u64, u64)>,
}

impl Layout {
    pub fn total_len(&self) -> u64 {
        self.volumes.iter().map(|(_, l)| l).sum()
    }

    /// The most extra disk space the job should need at any moment: what is
    /// written but not yet released, at its worst, plus some slack for the
    /// files in flight.
    /// Replays the job unit by unit (as HatchZip's check does) and returns
    /// the worst moment; `threads` units can be in flight at once.
    pub fn peak(&self, order: &[usize], threads: usize) -> u64 {
        let mut balance: i128 = 0;
        let mut worst: i128 = 0;
        for &u in order {
            let unit = &self.units[u];
            let packed: u64 = unit.ranges.iter().map(|(a, b)| b - a).sum();
            worst = worst.max(balance + unit.size as i128);
            balance += unit.size as i128 - packed as i128;
        }
        // Other units being written at the same time, and files done but
        // not yet flushed and released (the journal holds at most 256 MB back).
        let mut sizes: Vec<u64> = self.units.iter().map(|u| u.size).collect();
        sizes.sort_unstable_by(|a, b| b.cmp(a));
        let in_flight: u64 = sizes.iter().skip(1).take(threads.saturating_sub(1)).sum();
        worst.max(0) as u64 + in_flight + (256 << 20)
    }

    /// The order units should come out in (Truncate: from the end backwards).
    pub fn order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.units.len()).collect();
        match self.mode {
            ConsumeMode::Truncate => order.sort_by_key(|&u| std::cmp::Reverse(self.units[u].ranges.iter().map(|r| r.0).min().unwrap_or(0))),
            ConsumeMode::Volumes => {}
            // Big first keeps every core busy; any order frees space.
            ConsumeMode::Punch => order.sort_by_key(|&u| std::cmp::Reverse(self.units[u].size)),
        }
        order
    }

    /// Entry indices in the order the units come out.
    pub fn entry_order(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for u in self.order() {
            for &m in &self.units[u].members {
                if seen.insert(m) {
                    out.push(m);
                }
            }
        }
        out
    }

    /// Checks that units, kept ranges and the saved index cover the archive
    /// exactly once (anything else means we misread its structure).
    fn check(&self) -> bool {
        let mut all: Vec<(u64, u64)> = self.units.iter().flat_map(|u| u.ranges.iter().copied()).chain(self.keep.iter().copied()).filter(|(a, b)| b > a).collect();
        if self.mode == ConsumeMode::Volumes {
            return true;
        }
        all.sort();
        let mut at = 0;
        for (a, b) in all {
            if a != at {
                return false;
            }
            at = b;
        }
        at == self.total_len() && self.tail.iter().all(|t| self.keep.contains(t))
    }
}

/// Why an archive can't be extracted this way (codes the UI explains).
pub type Reason = &'static str;

/// Units, ranges kept while extracting, index ranges saved for Truncate mode.
pub type Parts = (Vec<Unit>, Vec<(u64, u64)>, Vec<(u64, u64)>);

/// Units of a ZIP: one per local header (entries sharing a header together),
/// from that header to the next one. Fails on anything unusual (entries
/// whose data runs into the next one, an index the reader saw differently).
pub(crate) fn zip_units(src: &Arc<Source>, entries: &[Entry]) -> Result<Parts, Reason> {
    let (cd, _, cd_start) = raw::read_central_full(src).map_err(|_| "layout")?;
    let by_index: HashMap<usize, &Entry> = entries.iter().map(|e| (e.index, e)).collect();
    for (i, e) in cd.iter().enumerate() {
        let name = normalize_path(&e.name_lossy());
        match by_index.get(&i) {
            Some(entry) if entry.path == name => {}
            None if name.is_empty() => {}
            _ => return Err("layout"),
        }
    }
    let mut offsets: Vec<u64> = cd.iter().map(|e| e.offset).collect();
    offsets.sort_unstable();
    offsets.dedup();
    let len = src.len();
    if offsets.last().is_some_and(|&o| o >= cd_start) || cd_start > len {
        return Err("layout");
    }
    let next = |off: u64| -> u64 {
        match offsets.binary_search(&off) {
            Ok(i) if i + 1 < offsets.len() => offsets[i + 1],
            _ => cd_start,
        }
    };
    let mut units: HashMap<u64, Unit> = HashMap::new();
    for (i, e) in cd.iter().enumerate() {
        let end = next(e.offset);
        let (data, _) = raw::local_data(src, e).map_err(|_| "layout")?;
        if data.checked_add(e.h.csize).is_none_or(|d| d > end) {
            return Err("layout");
        }
        // Two entries sharing one local header: a crafted archive; not touched.
        if units.contains_key(&e.offset) {
            return Err("layout");
        }
        let u = units.entry(e.offset).or_insert_with(|| Unit { ranges: vec![(e.offset, end)], members: Vec::new(), volume: None, size: 0 });
        u.members.push(i);
        u.size += e.h.usize;
    }
    let mut units: Vec<Unit> = units.into_values().collect();
    units.sort_by_key(|u| u.ranges[0].0);
    let mut keep = Vec::new();
    let first = offsets.first().copied().unwrap_or(cd_start);
    if first > 0 {
        keep.push((0, first)); // a self-extractor or other prefix
    }
    keep.push((cd_start, len));
    Ok((units, keep, vec![(cd_start, len)]))
}

/// Units of a 7z: one per block (a solid block is one unit).
pub(crate) fn sevenz_units(a: &sevenz_rust2::Archive, len: u64) -> Result<Parts, Reason> {
    let start = 32 + a.pack_pos();
    let offs = a.stream_map.pack_stream_offsets();
    let sizes = a.pack_sizes();
    let first = a.stream_map.block_first_pack_stream_index();
    if a.blocks.is_empty() {
        return Ok((Vec::new(), vec![(0, len)], Vec::new()));
    }
    if offs.len() != sizes.len() || offs.is_empty() || first.len() < a.blocks.len() {
        return Err("layout");
    }
    let packs_end = start + offs[offs.len() - 1] + sizes[sizes.len() - 1];
    if packs_end > len {
        return Err("layout");
    }
    let mut units = Vec::with_capacity(a.blocks.len());
    for b in 0..a.blocks.len() {
        let s = if b == 0 { 32 } else { start + *offs.get(first[b]).ok_or("layout")? };
        let e = if b + 1 < a.blocks.len() { start + *offs.get(first[b + 1]).ok_or("layout")? } else { packs_end };
        if e < s {
            return Err("layout");
        }
        units.push(Unit { ranges: vec![(s, e)], members: Vec::new(), volume: None, size: a.blocks[b].get_unpack_size() });
    }
    for (i, blk) in a.stream_map.file_block_index.iter().enumerate() {
        if let Some(b) = *blk {
            units.get_mut(b).ok_or("layout")?.members.push(i);
        }
    }
    Ok((units, vec![(0, 32), (packs_end, len)], vec![(packs_end, len)]))
}

pub(crate) fn build(mode: ConsumeMode, volumes: Vec<(PathBuf, u64)>, parts: Parts) -> Result<Layout, Reason> {
    let (units, keep, tail) = parts;
    // The index is saved in every mode: whatever happens to the archive, the
    // job can always read it (and rebuild a valid archive from what is left).
    let layout = Layout { mode, volumes, units, keep, tail };
    if !layout.check() {
        return Err("layout");
    }
    Ok(layout)
}

pub(crate) static FORCE_TRUNCATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Picks how space is given back for an archive in `dir`.
pub(crate) fn mode_for(dir: &Path) -> ConsumeMode {
    if !FORCE_TRUNCATE.load(std::sync::atomic::Ordering::Relaxed) && fsx::can_punch(dir) {
        ConsumeMode::Punch
    } else {
        ConsumeMode::Truncate
    }
}

/// Saves the index ranges of a Truncate-mode archive (offset, length, bytes…).
pub(crate) fn save_tail(path: &Path, src: &Source, ranges: &[(u64, u64)]) -> io::Result<()> {
    let mut out = Vec::new();
    for &(a, b) in ranges {
        let mut buf = vec![0u8; (b - a) as usize];
        let mut done = 0;
        while done < buf.len() {
            let n = src.read_at(a + done as u64, &mut buf[done..])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "archive index"));
            }
            done += n;
        }
        out.extend_from_slice(&a.to_le_bytes());
        out.extend_from_slice(&(b - a).to_le_bytes());
        out.extend_from_slice(&buf);
    }
    crate::journal::write_atomic(path, &out)
}

pub(crate) fn load_tail(path: &Path) -> io::Result<Vec<(u64, Vec<u8>)>> {
    let data = std::fs::read(path)?;
    let mut out = Vec::new();
    let mut i = 0;
    while i + 16 <= data.len() {
        let at = u64::from_le_bytes(data[i..i + 8].try_into().unwrap());
        let n = usize::try_from(u64::from_le_bytes(data[i + 8..i + 16].try_into().unwrap())).unwrap_or(usize::MAX);
        i += 16;
        if n > data.len() - i {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "saved archive index is damaged"));
        }
        out.push((at, data[i..i + n].to_vec()));
        i += n;
    }
    Ok(out)
}

/// Sorted, merged byte ranges.
#[derive(Debug, Default, Clone)]
struct Ranges(Vec<(u64, u64)>);

impl Ranges {
    fn add(&mut self, (a, b): (u64, u64)) {
        if b <= a {
            return;
        }
        let (mut a, mut b) = (a, b);
        let mut out = Vec::with_capacity(self.0.len() + 1);
        for &(x, y) in &self.0 {
            if y < a || x > b {
                out.push((x, y));
            } else {
                a = a.min(x);
                b = b.max(y);
            }
        }
        out.push((a, b));
        out.sort_unstable();
        self.0 = out;
    }

    /// The merged range that contains `r`.
    fn around(&self, r: (u64, u64)) -> (u64, u64) {
        self.0.iter().copied().find(|&(x, y)| x <= r.0 && y >= r.1).unwrap_or(r)
    }

    /// Lowest `x` such that [x, end) is covered.
    fn covered_down_from(&self, end: u64) -> u64 {
        let mut e = end;
        loop {
            match self.0.iter().find(|&&(x, y)| x < e && y >= e) {
                Some(&(x, _)) => e = x,
                None => return e,
            }
        }
    }
}

/// Gives space back as entries are reported done (durably).
pub(crate) struct Releaser {
    layout: Layout,
    handles: Vec<Option<File>>,
    left: Vec<usize>,
    of_entry: HashMap<usize, Vec<usize>>,
    released: Vec<bool>,
    freed: Ranges,
    /// Truncate: the logical end still on the disk.
    end: u64,
    deleted: Vec<bool>,
    /// Releasing failed (e.g. the archive became read-only): the job goes on
    /// without saving space, and says so.
    pub failed: Option<String>,
    pub freed_bytes: u64,
}

impl Releaser {
    /// `done`: entries already out (and anything not extracted at all, which
    /// counts as out: its copy goes with the archive).
    pub fn new(layout: Layout, done: &HashSet<usize>) -> Releaser {
        let mut of_entry: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut left = Vec::with_capacity(layout.units.len());
        for (u, unit) in layout.units.iter().enumerate() {
            let mut n = 0;
            for &m in &unit.members {
                if !done.contains(&m) {
                    of_entry.entry(m).or_default().push(u);
                    n += 1;
                }
            }
            left.push(n);
        }
        let end = layout
            .volumes
            .iter()
            .map(|(p, l)| match std::fs::metadata(p) {
                Ok(m) => m.len().min(*l),
                Err(_) => 0,
            })
            .collect::<Vec<u64>>();
        // The logical end on disk: the last volume that still has bytes.
        let mut logical_end = 0;
        let mut start = 0;
        for (i, (_, l)) in layout.volumes.iter().enumerate() {
            if end[i] > 0 {
                logical_end = start + end[i];
            }
            start += l;
        }
        let deleted = layout.volumes.iter().map(|(p, _)| !p.exists()).collect();
        let n = layout.units.len();
        let mut r = Releaser {
            handles: (0..layout.volumes.len()).map(|_| None).collect(),
            layout,
            left,
            of_entry,
            released: vec![false; n],
            freed: Ranges::default(),
            end: logical_end,
            deleted,
            failed: None,
            freed_bytes: 0,
        };
        if r.layout.mode == ConsumeMode::Truncate {
            for &t in &r.layout.tail.clone() {
                r.freed.add(t);
            }
        }
        let ready: Vec<usize> = (0..n).filter(|&u| r.left[u] == 0).collect();
        r.release(&ready);
        r
    }

    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// Entries now durably out.
    pub fn done(&mut self, indices: &[usize]) {
        let mut ready = Vec::new();
        for i in indices {
            if let Some(units) = self.of_entry.remove(i) {
                for u in units {
                    self.left[u] -= 1;
                    if self.left[u] == 0 {
                        ready.push(u);
                    }
                }
            }
        }
        self.release(&ready);
    }

    /// Every file of the archive is out: it can go.
    pub fn all_out(&self) -> bool {
        self.of_entry.is_empty()
    }

    /// Entries whose units are still held (damaged, or not reached).
    pub fn held_entries(&self) -> Vec<usize> {
        self.of_entry.keys().copied().collect()
    }


    fn handle(&mut self, v: usize) -> io::Result<&File> {
        if self.handles[v].is_none() {
            let f = OpenOptions::new().write(true).open(&self.layout.volumes[v].0)?;
            if self.layout.mode == ConsumeMode::Punch {
                fsx::prepare_sparse(&f)?;
            }
            self.handles[v] = Some(f);
        }
        Ok(self.handles[v].as_ref().expect("opened"))
    }

    /// Physical pieces (volume, start, end) of a logical range.
    fn pieces(&self, (a, b): (u64, u64)) -> Vec<(usize, u64, u64)> {
        let mut out = Vec::new();
        let mut start = 0;
        for (v, (_, l)) in self.layout.volumes.iter().enumerate() {
            let (s, e) = (start, start + l);
            if a < e && b > s {
                out.push((v, a.max(s) - s, b.min(e) - s));
            }
            start = e;
        }
        out
    }

    fn release(&mut self, units: &[usize]) {
        if units.is_empty() {
            return;
        }
        if self.failed.is_some() {
            // Out, but its space stays taken until the archive goes at the end.
            for &u in units {
                self.released[u] = true;
            }
            return;
        }
        let res = match self.layout.mode {
            ConsumeMode::Punch => self.punch(units),
            ConsumeMode::Truncate => self.truncate(units),
            ConsumeMode::Volumes => self.drop_volumes(units),
        };
        if let Err(e) = res {
            self.failed = Some(e.to_string());
        }
    }

    fn punch(&mut self, units: &[usize]) -> io::Result<()> {
        for &u in units {
            for r in self.layout.units[u].ranges.clone() {
                self.freed.add(r);
                self.freed_bytes += r.1 - r.0;
            }
            self.released[u] = true;
        }
        // Punch whole merged runs: NTFS frees only clusters wholly inside the range.
        let mut runs: Vec<(u64, u64)> = units.iter().flat_map(|&u| self.layout.units[u].ranges.clone()).map(|r| self.freed.around(r)).collect();
        runs.sort_unstable();
        runs.dedup();
        for run in runs {
            for (v, a, b) in self.pieces(run) {
                if self.deleted[v] {
                    continue;
                }
                let f = self.handle(v)?;
                fsx::punch_hole(f, a, b - a)?;
            }
        }
        Ok(())
    }

    fn truncate(&mut self, units: &[usize]) -> io::Result<()> {
        for &u in units {
            for r in self.layout.units[u].ranges.clone() {
                self.freed.add(r);
            }
            self.released[u] = true;
        }
        let new_end = self.freed.covered_down_from(self.end);
        if new_end >= self.end {
            return Ok(());
        }
        let mut start = 0;
        for v in 0..self.layout.volumes.len() {
            let l = self.layout.volumes[v].1;
            let (s, e) = (start, start + l);
            start = e;
            if self.deleted[v] || e <= new_end {
                continue;
            }
            if s >= new_end {
                // Nothing of this volume is needed any more.
                self.handles[v] = None;
                let p = self.layout.volumes[v].0.clone();
                match std::fs::remove_file(&p) {
                    Ok(()) => self.deleted[v] = true,
                    Err(_) => self.handle(v)?.set_len(0)?,
                }
            } else {
                let keep = new_end - s;
                let f = self.handle(v)?;
                f.set_len(keep)?;
            }
        }
        self.freed_bytes += self.end - new_end;
        self.end = new_end;
        Ok(())
    }

    fn drop_volumes(&mut self, units: &[usize]) -> io::Result<()> {
        for &u in units {
            self.released[u] = true;
        }
        self.retry_deletes();
        Ok(())
    }

    /// Volumes mode: deletes released volumes (one still open by the
    /// decoder is tried again later).
    pub fn retry_deletes(&mut self) {
        if self.layout.mode != ConsumeMode::Volumes {
            return;
        }
        // Only from the first part on, in order: UnRAR can't step over a
        // missing part, and a continued job opens the set at its first part.
        for u in 0..self.layout.units.len() {
            let Some(v) = self.layout.units[u].volume else { continue };
            if self.deleted[v] {
                continue;
            }
            if !self.released[u] {
                break;
            }
            let p = &self.layout.volumes[v].0;
            if std::fs::remove_file(p).is_ok() || !p.exists() {
                self.deleted[v] = true;
                self.freed_bytes += self.layout.volumes[v].1;
            } else {
                break;
            }
        }
    }

    /// Everything is out: the archive goes completely.
    pub fn delete_all(&mut self) -> io::Result<()> {
        self.handles.iter_mut().for_each(|h| *h = None);
        let mut first_err = None;
        for (v, (p, _)) in self.layout.volumes.iter().enumerate() {
            if self.deleted[v] {
                continue;
            }
            match std::fs::remove_file(p) {
                Ok(()) => self.deleted[v] = true,
                Err(e) if e.kind() == io::ErrorKind::NotFound => self.deleted[v] = true,
                Err(e) => {
                    first_err.get_or_insert(e);
                }
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_merge_and_cover() {
        let mut r = Ranges::default();
        r.add((10, 20));
        r.add((30, 40));
        r.add((20, 30));
        assert_eq!(r.0, vec![(10, 40)]);
        assert_eq!(r.covered_down_from(40), 10);
        assert_eq!(r.covered_down_from(50), 50);
        assert_eq!(r.around((25, 28)), (10, 40));
    }

    #[test]
    fn peak_counts_the_worst_moment() {
        let layout = Layout {
            mode: ConsumeMode::Truncate,
            volumes: vec![(PathBuf::from("x"), 100)],
            units: vec![
                Unit { ranges: vec![(0, 50)], members: vec![0], volume: None, size: 100 },
                Unit { ranges: vec![(50, 100)], members: vec![1], volume: None, size: 100 },
            ],
            keep: vec![],
            tail: vec![],
        };
        // Unit 1 first (from the end): +100 written, then 50 freed, then +100.
        assert_eq!(layout.peak(&layout.order(), 1), 150 + (256 << 20));
        assert_eq!(layout.peak(&layout.order(), 2), 250 + (256 << 20));
        assert_eq!(layout.entry_order(), vec![1, 0]);
    }
}
