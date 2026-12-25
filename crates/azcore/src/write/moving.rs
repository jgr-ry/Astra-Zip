//! "Move into the archive": compressing into a ZIP while deleting each
//! original once its copy is safely in the archive, so the disk never needs
//! room for both. Every few seconds (or 64 MB, or 256 files):
//!
//! 1. the archive is flushed to the disk;
//! 2. the new entries are read back and checked byte for byte;
//! 3. they are recorded in the journal (flushed too);
//! 4. only then are their originals deleted (if they didn't change meanwhile).
//!
//! The archive has no index until it is finished, so the journal is what
//! makes the moved files recoverable: after a crash the job continues (or is
//! settled: the archive is finished with what it holds) from it. The
//! unfinished archive is never deleted by an error.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufWriter, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use serde::{Deserialize, Serialize};

use super::{collect, CreateOptions, CreateReport, Level};
use crate::{
    error::{Error, Result},
    journal::{hex, unhex, Journal, Pending},
    progress::Progress,
    volumes::SplitFile,
    zipw::{
        build::{write_items, Origin, ZipMethod, ZipOptions},
        Header, Written, ZipOut,
    },
};

const BATCH_BYTES: u64 = 64 << 20;
const BATCH_FILES: usize = 256;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateJob {
    /// The request (without its password, which is never written to disk).
    pub options: CreateOptions,
    pub had_password: bool,
    /// Where the finished archive goes.
    pub output: PathBuf,
    /// The archive being written (its pieces when split: `tmp.001`…).
    pub tmp: PathBuf,
    pub bytes: u64,
    pub files: u64,
    /// The self-extractor in front of the ZIP (its length).
    #[serde(default)]
    pub prefix: u64,
}

/// The archive is complete and is getting its name: `n` pieces, named after `o`.
#[derive(Serialize, Deserialize)]
struct Finishing {
    f: usize,
    o: PathBuf,
}

/// One committed entry in the journal.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Rec {
    n: String,
    f: u16,
    m: u16,
    t: u16,
    d: u16,
    k: u32,
    cs: u64,
    us: u64,
    xl: String,
    xc: String,
    mb: u16,
    nd: u16,
    ia: u16,
    ea: u32,
    o: u64,
    /// The original's size and time when it was read (deleted only if still so).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sz: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mt: Option<i64>,
}

impl Rec {
    fn new(w: &Written, origin: Option<&Origin>) -> Rec {
        let h = &w.h;
        Rec {
            n: hex(&h.name),
            f: h.flags,
            m: h.method,
            t: h.dos_time,
            d: h.dos_date,
            k: h.crc,
            cs: h.csize,
            us: h.usize,
            xl: hex(&h.extra_local),
            xc: hex(&h.extra_central),
            mb: h.made_by,
            nd: h.needed,
            ia: h.int_attr,
            ea: h.ext_attr,
            o: w.offset,
            sz: origin.map(|o| o.size),
            mt: origin.map(|o| o.mtime),
        }
    }

    fn header(&self) -> Option<(Header, u64)> {
        Some((
            Header {
                name: unhex(&self.n)?,
                flags: self.f,
                method: self.m,
                dos_time: self.t,
                dos_date: self.d,
                crc: self.k,
                csize: self.cs,
                usize: self.us,
                extra_local: unhex(&self.xl)?,
                extra_central: unhex(&self.xc)?,
                comment: Vec::new(),
                made_by: self.mb,
                needed: self.nd,
                int_attr: self.ia,
                ext_attr: self.ea,
            },
            self.o,
        ))
    }

    fn name(&self) -> String {
        String::from_utf8_lossy(&unhex(&self.n).unwrap_or_default()).trim_end_matches('/').to_string()
    }
}

#[derive(Serialize, Deserialize)]
struct Step {
    c: Vec<Rec>,
    /// Everything before this offset is complete and committed.
    e: u64,
}

/// What the journal says was committed: entries in order, and where they end.
fn committed(steps: &[serde_json::Value]) -> (Vec<Rec>, u64) {
    let mut recs = Vec::new();
    let mut end = 0;
    for s in steps {
        if let Ok(step) = serde_json::from_value::<Step>(s.clone()) {
            recs.extend(step.c);
            end = step.e;
        }
    }
    (recs, end)
}

pub(crate) fn describe(id: &str, created: i64, j: &CreateJob, steps: &[serde_json::Value]) -> Pending {
    let (recs, _) = committed(steps);
    let files_done = recs.iter().filter(|r| r.sz.is_some()).count() as u64;
    let bytes_done = recs.iter().filter_map(|r| r.sz).sum();
    Pending {
        id: id.to_string(),
        created,
        kind: "create".into(),
        archive: j.output.clone(),
        target: j.options.sources.first().cloned().unwrap_or_default(),
        bytes_total: j.bytes,
        bytes_done,
        files_total: j.files,
        files_done,
        consuming: false,
        moving: true,
        needs_password: j.had_password,
    }
}

fn zip_options(opts: &CreateOptions, password: Option<&str>, threads: usize) -> ZipOptions {
    ZipOptions {
        method: if opts.level == Level::Store { ZipMethod::Store } else { opts.zip_method },
        level: if opts.zip_method == ZipMethod::Zstd { opts.level.zstd() } else { opts.level.deflate() },
        password: password.filter(|p| !p.is_empty()).map(str::to_string),
        threads,
        smart_store: opts.smart_store,
        comment: opts.comment.clone(),
    }
}

/// Commits finished entries in batches and deletes their originals.
struct Mover<'a> {
    journal: &'a Journal,
    tmp: PathBuf,
    committed: usize,
    pending: Vec<Option<Origin>>,
    pending_bytes: u64,
    last: Instant,
    moved: u64,
    warnings: Vec<String>,
}

impl Mover<'_> {
    fn after(&mut self, out: &mut ZipOut<BufWriter<SplitFile>>, origin: Option<&Origin>) -> Result<()> {
        self.pending_bytes += origin.map_or(0, |o| o.size);
        self.pending.push(origin.cloned());
        if self.pending_bytes >= BATCH_BYTES || self.pending.len() >= BATCH_FILES || self.last.elapsed().as_secs() >= 2 {
            self.commit(out)?;
        }
        Ok(())
    }

    fn commit(&mut self, out: &mut ZipOut<BufWriter<SplitFile>>) -> Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let end = out.position();
        let written = out.written_since(self.committed);
        let w = out.writer_mut();
        w.flush().map_err(|e| Error::at(&self.tmp, e))?;
        w.get_mut().sync().map_err(|e| Error::at(&self.tmp, e))?;
        if written.len() != self.pending.len() {
            return Err(Error::Other("the archive's entries and the files moved into it don't match".into()));
        }
        verify(w.get_ref(), &self.tmp, &written)?;
        let recs: Vec<Rec> = written.iter().zip(&self.pending).map(|(w, o)| Rec::new(w, o.as_ref())).collect();
        self.journal.append(&[Step { c: recs, e: end }]).map_err(|e| Error::at(self.journal.side_path("log"), e))?;
        for o in self.pending.drain(..).flatten() {
            match delete_original(&o) {
                Ok(true) => self.moved += 1,
                Ok(false) => self.warnings.push(format!("{} changed while it was being compressed, so it was kept", o.path.display())),
                Err(e) => self.warnings.push(format!("{} could not be deleted: {e}", o.path.display())),
            }
        }
        self.committed += written.len();
        self.pending_bytes = 0;
        self.last = Instant::now();
        Ok(())
    }
}

/// Reads entries back from the archive and checks them against what was written.
fn verify(f: &SplitFile, tmp: &Path, written: &[Written]) -> Result<()> {
    let mut buf = vec![0u8; 1 << 20];
    for w in written {
        if w.data_start == 0 {
            continue;
        }
        let mut at = w.data_start;
        let mut left = w.h.csize;
        let mut crc = crc32fast::Hasher::new();
        while left > 0 {
            let n = left.min(buf.len() as u64) as usize;
            f.read_exact_at(at, &mut buf[..n]).map_err(|e| Error::at(tmp, e))?;
            crc.update(&buf[..n]);
            left -= n as u64;
            at += n as u64;
        }
        if crc.finalize() != w.raw_crc {
            return Err(Error::Corrupt(format!("{}: the archive didn't read back as it was written; the original was kept", String::from_utf8_lossy(&w.h.name))));
        }
        // And unpacked again, against the original's own checksum.
        if w.h.flags & 1 == 0 && w.h.usize > 0 {
            let raw = Range { f, at: w.data_start, left: w.h.csize };
            let mut sink = Crc(crc32fast::Hasher::new(), 0);
            let res = match w.h.method {
                crate::zipw::METHOD_STORE => io::copy(&mut io::BufReader::new(raw), &mut sink).map(|_| ()),
                crate::zipw::METHOD_DEFLATE => io::copy(&mut flate2::bufread::DeflateDecoder::new(io::BufReader::new(raw)), &mut sink).map(|_| ()),
                crate::zipw::METHOD_ZSTD => zstd::stream::read::Decoder::new(raw).and_then(|mut d| io::copy(&mut d, &mut sink).map(|_| ())),
                _ => {
                    sink = Crc(crc32fast::Hasher::new(), u64::MAX);
                    Ok(())
                }
            };
            let checked = sink.1 != u64::MAX;
            if checked && (res.is_err() || sink.1 != w.h.usize || sink.0.finalize() != w.h.crc) {
                return Err(Error::Corrupt(format!("{}: the archive's copy doesn't unpack to the original; the original was kept", String::from_utf8_lossy(&w.h.name))));
            }
        }
    }
    Ok(())
}

/// Reads `left` bytes of the archive being written, from `at`.
struct Range<'a> {
    f: &'a SplitFile,
    at: u64,
    left: u64,
}

impl io::Read for Range<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = (self.left.min(buf.len() as u64)) as usize;
        if n == 0 {
            return Ok(0);
        }
        self.f.read_exact_at(self.at, &mut buf[..n])?;
        self.at += n as u64;
        self.left -= n as u64;
        Ok(n)
    }
}

struct Crc(crc32fast::Hasher, u64);

impl Write for Crc {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.update(b);
        self.1 += b.len() as u64;
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Deletes an original that is still exactly what went into the archive.
pub(super) fn delete_original(o: &Origin) -> io::Result<bool> {
    let meta = match fs::symlink_metadata(&o.path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(true),
        Err(e) => return Err(e),
    };
    let target = if meta.file_type().is_symlink() { fs::metadata(&o.path)? } else { meta.clone() };
    if target.len() != o.size || crate::util::mtime_secs(&target) != o.mtime {
        return Ok(false);
    }
    if meta.permissions().readonly() {
        let mut p = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = fs::set_permissions(&o.path, p);
    }
    fs::remove_file(&o.path)?;
    Ok(true)
}

/// Removes the source folders that are empty now, deepest first.
fn remove_empty_dirs(mut dirs: Vec<PathBuf>) {
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for d in dirs {
        let _ = fs::remove_dir(&d);
    }
}

/// `create` with `move_files` (ZIP): see the module comment.
pub(crate) fn create_moving(opts: &CreateOptions, output: &Path, collected: super::Collected, stub: Option<&Path>, threads: usize, progress: &Progress) -> Result<CreateReport> {
    let dir = output.parent().filter(|p| !p.as_os_str().is_empty()).map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    if crate::journal::dir().is_none() {
        return Err(Error::Unsupported("moving files into an archive (noJournal)".into()));
    }
    let tmp = super::temp_base(&dir);
    let dirs: Vec<PathBuf> = collected.items.iter().filter_map(|i| i.dir_path.clone()).collect();
    let (files, bytes) = (collected.files, collected.bytes);
    let record = CreateJob {
        options: CreateOptions { password: None, ..opts.clone() },
        had_password: opts.password.as_deref().is_some_and(|p| !p.is_empty()),
        output: output.to_path_buf(),
        tmp: tmp.clone(),
        bytes,
        files,
        prefix: 0,
    };
    let journal = match Journal::create(&crate::resume::JobRecord::Create(Box::new(record.clone()))) {
        Ok(Some(j)) => j,
        Ok(None) => return Err(Error::Unsupported("moving files into an archive (noJournal)".into())),
        Err(e) => return Err(e),
    };
    let mut file = SplitFile::create(&tmp, opts.volume_size).map_err(|e| Error::at(&tmp, e))?;
    let mut record = record;
    if let Some(stub) = stub {
        let mut s = File::open(stub).map_err(|e| Error::at(stub, e))?;
        record.prefix = io::copy(&mut s, &mut file).map_err(|e| Error::at(stub, e))?;
        // Where an empty archive starts, should the job be continued.
        journal.append(&[Step { c: Vec::new(), e: record.prefix }]).map_err(Error::from_io)?;
    }
    let out = ZipOut::new(BufWriter::with_capacity(1 << 20, file))?;
    let zo = zip_options(opts, opts.password.as_deref(), threads);
    run(journal, &record, out, collected.into_zip_items(), &zo, dirs, (files, bytes), 0, progress)
}

#[allow(clippy::too_many_arguments)]
fn run(
    journal: Journal,
    job: &CreateJob,
    mut out: ZipOut<BufWriter<SplitFile>>,
    items: Vec<crate::zipw::build::Item>,
    zo: &ZipOptions,
    dirs: Vec<PathBuf>,
    (files, bytes): (u64, u64),
    already: usize,
    progress: &Progress,
) -> Result<CreateReport> {
    let mut mover =
        Mover { journal: &journal, tmp: job.tmp.clone(), committed: already, pending: Vec::new(), pending_bytes: 0, last: Instant::now(), moved: 0, warnings: Vec::new() };
    let res = {
        let mut after = |o: &mut ZipOut<BufWriter<SplitFile>>, origin: Option<&Origin>| mover.after(o, origin);
        write_items(&mut out, items, zo, progress, Some(&mut after))
    };
    if let Err(e) = res {
        // Keep what is complete; the job stays to be continued or settled.
        let _ = mover.commit(&mut out);
        drop(out);
        drop(journal);
        return Err(match e {
            Error::Cancelled => Error::Paused,
            e => e,
        });
    }
    if let Err(e) = mover.commit(&mut out) {
        drop(out);
        drop(journal);
        return Err(e);
    }
    let (moved, warnings) = (mover.moved, std::mem::take(&mut mover.warnings));
    let volumes = finish_archive(&journal, out, job)?;
    journal.finish();
    remove_empty_dirs(dirs);
    let output_bytes = volumes.iter().map(|v| fs::metadata(v).map(|m| m.len()).unwrap_or(0)).sum();
    Ok(CreateReport { output: volumes[0].clone(), volumes, files, input_bytes: bytes, output_bytes, elapsed_ms: progress.snapshot().elapsed_ms, moved_files: moved, warnings })
}

/// Writes the index, flushes, and gives the archive (or its pieces) its
/// name, recording first how many pieces get which name (a crash halfway
/// through the renames is completed from that).
fn finish_archive(journal: &Journal, out: ZipOut<BufWriter<SplitFile>>, job: &CreateJob) -> Result<Vec<PathBuf>> {
    let tmp = &job.tmp;
    let w = out.finish(job.options.comment.as_bytes()).map_err(|e| Error::at(tmp, e))?;
    let mut f = w.into_inner().map_err(|e| Error::at(tmp, e.into_error()))?;
    f.sync().map_err(|e| Error::at(tmp, e))?;
    // A file that took the name since the job started is never replaced.
    let taken = |p: &Path| p.exists() || crate::volumes::piece(p, 1).exists();
    let output = if !job.options.overwrite && taken(&job.output) { super::unique_output(&job.output, taken) } else { job.output.clone() };
    journal.append(&[Finishing { f: f.piece_count(), o: output.clone() }]).map_err(Error::from_io)?;
    f.finish(&output).map_err(|e| Error::at(&output, e))
}

/// A crash while the pieces were getting their names: finish the renames.
fn complete_finish(job: &CreateJob, steps: &[serde_json::Value]) -> Option<Result<Vec<PathBuf>>> {
    let fin = steps.iter().rev().find_map(|s| serde_json::from_value::<Finishing>(s.clone()).ok())?;
    let names = SplitFile::final_names(&job.tmp, job.options.volume_size, fin.f, &fin.o);
    for (from, to) in &names {
        if from.exists() {
            if let Err(e) = crate::fsx::rename_durable(from, to) {
                return Some(Err(Error::at(to, e)));
            }
        }
    }
    Some(Ok(names.into_iter().map(|(_, to)| to).collect()))
}

/// Opens the unfinished archive at its last committed point.
fn reopen(job: &CreateJob, steps: &[serde_json::Value]) -> Result<(ZipOut<BufWriter<SplitFile>>, Vec<Rec>)> {
    let (recs, end) = committed(steps);
    let mut f = SplitFile::open(&job.tmp, job.options.volume_size).map_err(|e| Error::at(&job.tmp, e))?;
    let len = f.len();
    let end = end.max(job.prefix);
    if len < end {
        return Err(Error::Corrupt("the unfinished archive is shorter than its journal says".into()));
    }
    // Whatever came after the last commit was not complete.
    f.set_len(end).map_err(|e| Error::at(&job.tmp, e))?;
    f.seek(SeekFrom::Start(end)).map_err(|e| Error::at(&job.tmp, e))?;
    let entries = recs.iter().map(|r| r.header().ok_or_else(|| Error::Corrupt("journal entry".into()))).collect::<Result<Vec<_>>>()?;
    Ok((ZipOut::resume(BufWriter::with_capacity(1 << 20, f), end, entries), recs))
}

pub(crate) fn resume(journal: Journal, job: CreateJob, steps: &[serde_json::Value], password: Option<&str>, progress: &Progress) -> Result<CreateReport> {
    if let Some(done) = complete_finish(&job, steps) {
        let volumes = done?;
        journal.finish();
        let len = volumes.iter().map(|v| fs::metadata(v).map(|m| m.len()).unwrap_or(0)).sum();
        return Ok(CreateReport {
            output: volumes[0].clone(),
            volumes,
            files: job.files,
            input_bytes: job.bytes,
            output_bytes: len,
            elapsed_ms: 0,
            moved_files: 0,
            warnings: Vec::new(),
        });
    }
    if job.had_password && password.is_none_or(str::is_empty) {
        return Err(Error::PasswordRequired);
    }
    let (out, recs) = reopen(&job, steps)?;
    // What is still to move: the originals that are left.
    let opts = &job.options;
    let sources: Vec<PathBuf> = opts.sources.iter().filter(|s| fs::symlink_metadata(s).is_ok()).cloned().collect();
    let skip = [job.output.clone(), job.tmp.clone()];
    let collected = if sources.is_empty() {
        super::Collected { items: Vec::new(), files: 0, bytes: 0 }
    } else {
        collect(&sources, &opts.exclude, opts.root_folder.as_deref(), &skip, progress)?
    };
    let by_name: HashMap<String, &Rec> = recs.iter().map(|r| (r.name(), r)).collect();
    let mut warnings = Vec::new();
    let mut items = Vec::new();
    let mut dirs = Vec::new();
    let (mut files, mut bytes) = (0, 0);
    for c in collected.items {
        if let Some(d) = &c.dir_path {
            dirs.push(d.clone());
        }
        match by_name.get(&c.name) {
            // Already in the archive: delete the original if the crash came before that.
            Some(r) => {
                if let (Some(p), Some(size), Some(mtime)) = (&c.path, r.sz, r.mt) {
                    match delete_original(&Origin { path: p.clone(), size, mtime }) {
                        Ok(true) => {}
                        Ok(false) => warnings.push(format!("{} changed after it was compressed, so it was kept", p.display())),
                        Err(e) => warnings.push(format!("{} could not be deleted: {e}", p.display())),
                    }
                }
            }
            None => {
                if c.path.is_some() {
                    files += 1;
                    bytes += c.size;
                }
                items.push(c);
            }
        }
    }
    let done_bytes: u64 = recs.iter().filter_map(|r| r.sz).sum();
    let done_files = recs.iter().filter(|r| r.sz.is_some()).count() as u64;
    progress.set_totals(bytes + done_bytes, files + done_files);
    progress.add_bytes(done_bytes);
    progress.set_phase("compress");
    let zo = zip_options(opts, password, crate::read::threads(opts.threads));
    let rest = super::Collected { items, files, bytes }.into_zip_items();
    let already = recs.len();
    let mut report = run(journal, &job, out, rest, &zo, dirs, (files + done_files, bytes + done_bytes), already, progress)?;
    report.moved_files += done_files;
    report.warnings.splice(0..0, warnings);
    Ok(report)
}

/// Finishes the archive with what it holds; originals not moved yet stay.
pub(crate) fn settle(journal: Journal, job: CreateJob, steps: &[serde_json::Value]) -> Result<()> {
    if let Some(done) = complete_finish(&job, steps) {
        done?;
        journal.finish();
        return Ok(());
    }
    let (out, recs) = reopen(&job, steps)?;
    if recs.is_empty() {
        // Nothing was moved: nothing to keep.
        if let Ok(f) = out.into_writer().into_inner() {
            f.discard();
        }
        journal.finish();
        return Ok(());
    }
    finish_archive(&journal, out, &job)?;
    // Originals the crash left behind after their commit.
    let names: HashSet<String> = recs.iter().map(Rec::name).collect();
    let sources: Vec<PathBuf> = job.options.sources.iter().filter(|s| fs::symlink_metadata(s).is_ok()).cloned().collect();
    if !sources.is_empty() {
        if let Ok(c) = collect(&sources, &job.options.exclude, job.options.root_folder.as_deref(), std::slice::from_ref(&job.output), &Progress::new()) {
            let by_name: HashMap<String, &Rec> = recs.iter().map(|r| (r.name(), r)).collect();
            for item in c.items.iter().filter(|i| names.contains(&i.name)) {
                if let (Some(p), Some(r)) = (&item.path, by_name.get(&item.name)) {
                    if let (Some(size), Some(mtime)) = (r.sz, r.mt) {
                        let _ = delete_original(&Origin { path: p.clone(), size, mtime });
                    }
                }
            }
        }
    }
    journal.finish();
    Ok(())
}
