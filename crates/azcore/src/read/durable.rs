//! Making extracted files durable in the background.
//!
//! Each file a job writes is handed here (with its open handle). A worker
//! flushes batches of them to the disk, then records them as done in the
//! journal (flushed too), then lets the space-saving releaser give the
//! archive's copy back. Only that order is safe against a power cut.
//!
//! A normal extraction never waits for this: if the worker falls behind, a
//! file is simply not recorded (a continued job writes it again). A
//! space-saving one does wait, so the archive is never released ahead of
//! what is safely on the disk, and holds at most `MAX_PENDING` bytes unflushed.

#[cfg(unix)]
use std::collections::BTreeSet;
use std::{
    fs::File,
    path::PathBuf,
    sync::{
        mpsc::{self, Receiver, SyncSender, TrySendError},
        Arc,
    },
    thread::JoinHandle,
    time::Duration,
};

use parking_lot::{Condvar, Mutex};

use super::consume::Releaser;
use crate::journal::Journal;

const MAX_PENDING: u64 = 256 << 20;
const BATCH: usize = 512;

pub(crate) struct Written {
    pub index: usize,
    pub file: Option<File>,
    /// Its folder is flushed too where names need that (Unix).
    #[cfg_attr(not(unix), allow(dead_code))]
    pub path: PathBuf,
    pub bytes: u64,
    /// Nothing to flush but the folder entry (a symbolic link).
    pub meta: bool,
}

#[derive(serde::Serialize)]
struct DoneStep<'a> {
    d: &'a [usize],
}

pub(crate) struct Syncer {
    tx: Option<SyncSender<Written>>,
    worker: Option<JoinHandle<(Option<Releaser>, Option<String>)>>,
    strict: bool,
    pending: Arc<(Mutex<u64>, Condvar)>,
}

impl Syncer {
    pub fn start(journal: Arc<Journal>, releaser: Option<Releaser>) -> Syncer {
        let strict = releaser.is_some();
        let (tx, rx) = mpsc::sync_channel::<Written>(if strict { 4096 } else { 8192 });
        let pending = Arc::new((Mutex::new(0u64), Condvar::new()));
        let p = Arc::clone(&pending);
        let worker = std::thread::Builder::new().name("az-sync".into()).spawn(move || work(rx, journal, releaser, p)).expect("spawn sync worker");
        Syncer { tx: Some(tx), worker: Some(worker), strict, pending }
    }

    /// Hands over a finished file. A space-saving job waits here when too
    /// much is written but not yet flushed.
    pub fn submit(&self, w: Written) {
        let Some(tx) = &self.tx else { return };
        if self.strict {
            {
                let (lock, cv) = &*self.pending;
                let mut n = lock.lock();
                while *n > MAX_PENDING {
                    cv.wait_for(&mut n, Duration::from_millis(200));
                }
                *n += w.bytes;
            }
            let _ = tx.send(w);
        } else if let Err(TrySendError::Full(_)) = tx.try_send(w) {
            // Behind: this file just won't count as saved (a continued job
            // writes it again).
        }
    }

    /// Waits for everything handed over to be flushed and recorded.
    pub fn finish(mut self) -> (Option<Releaser>, Option<String>) {
        self.tx = None;
        self.worker.take().and_then(|w| w.join().ok()).unwrap_or((None, Some("the sync worker stopped".into())))
    }
}

fn work(rx: Receiver<Written>, journal: Arc<Journal>, mut releaser: Option<Releaser>, pending: Arc<(Mutex<u64>, Condvar)>) -> (Option<Releaser>, Option<String>) {
    let mut error: Option<String> = None;
    while let Ok(first) = rx.recv() {
        let mut batch = vec![first];
        while batch.len() < BATCH {
            match rx.try_recv() {
                Ok(w) => batch.push(w),
                Err(_) => break,
            }
        }
        let bytes: u64 = batch.iter().map(|w| w.bytes).sum();
        if error.is_none() {
            match flush(&batch) {
                Ok(()) => {
                    let done: Vec<usize> = batch.iter().filter(|w| w.file.is_some() || w.meta).map(|w| w.index).collect();
                    match journal.append(&[DoneStep { d: &done }]) {
                        Ok(()) => {
                            if let Some(r) = releaser.as_mut() {
                                r.done(&done);
                            }
                        }
                        Err(e) => error = Some(format!("journal: {e}")),
                    }
                }
                Err(e) => error = Some(e.to_string()),
            }
        }
        drop(batch);
        let (lock, cv) = &*pending;
        let mut n = lock.lock();
        *n = n.saturating_sub(bytes);
        cv.notify_all();
    }
    if let Some(r) = releaser.as_mut() {
        r.retry_deletes();
    }
    (releaser, error)
}

/// Flushes a batch of files (and, on Unix, the folders their names are in).
fn flush(batch: &[Written]) -> std::io::Result<()> {
    #[cfg(target_os = "linux")]
    if batch.len() > 8 {
        // One call per file system flushes all of it: far cheaper than one
        // per file. Grouped by device, as a destination can span several.
        use std::os::{fd::AsRawFd, unix::fs::MetadataExt};
        let mut devices: std::collections::HashMap<u64, File> = std::collections::HashMap::new();
        let mut all = true;
        for w in batch {
            let handle = match &w.file {
                Some(f) => f.try_clone().ok(),
                None => w.path.parent().and_then(|d| File::open(d).ok()),
            };
            match handle.and_then(|h| h.metadata().ok().map(|m| (m.dev(), h))) {
                Some((dev, h)) => {
                    devices.entry(dev).or_insert(h);
                }
                None => all = false,
            }
        }
        if all && devices.values().all(|f| unsafe { libc::syncfs(f.as_raw_fd()) } == 0) {
            return Ok(());
        }
    }
    let files: Vec<&File> = batch.iter().filter_map(|w| w.file.as_ref()).collect();
    let workers = files.len().clamp(1, 8);
    let chunk = files.len().div_ceil(workers).max(1);
    let result: Mutex<std::io::Result<()>> = Mutex::new(Ok(()));
    std::thread::scope(|s| {
        for part in files.chunks(chunk) {
            let result = &result;
            s.spawn(move || {
                for f in part {
                    if let Err(e) = f.sync_data() {
                        let mut r = result.lock();
                        if r.is_ok() {
                            *r = Err(e);
                        }
                    }
                }
            });
        }
    });
    result.into_inner()?;
    #[cfg(unix)]
    {
        let dirs: BTreeSet<PathBuf> = batch.iter().filter_map(|w| w.path.parent().map(|p| p.to_path_buf())).collect();
        for d in dirs {
            crate::fsx::sync_dir(&d)?;
        }
    }
    Ok(())
}
