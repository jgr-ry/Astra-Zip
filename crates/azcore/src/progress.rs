//! Shared progress and cancellation. One `Progress` is created per job and
//! cloned into every worker thread; the UI reads `snapshot()` on a timer.

use std::{
    io::{self, Read, Write},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc,
    },
    time::Instant,
};

use parking_lot::Mutex;
use serde::Serialize;

use crate::error::{cancel_io, Error, Result};

#[derive(Clone)]
pub struct Progress(Arc<Inner>);

struct Inner {
    bytes_total: AtomicU64,
    bytes_done: AtomicU64,
    files_total: AtomicU64,
    files_done: AtomicU64,
    cancelled: AtomicBool,
    current: Mutex<String>,
    phase: Mutex<String>,
    started: Instant,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProgressSnapshot {
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub files_total: u64,
    pub files_done: u64,
    pub current: String,
    pub phase: String,
    pub elapsed_ms: u64,
    /// Bytes per second since the start.
    pub speed: u64,
}

impl Default for Progress {
    fn default() -> Self {
        Self::new()
    }
}

impl Progress {
    pub fn new() -> Self {
        Progress(Arc::new(Inner {
            bytes_total: AtomicU64::new(0),
            bytes_done: AtomicU64::new(0),
            files_total: AtomicU64::new(0),
            files_done: AtomicU64::new(0),
            cancelled: AtomicBool::new(false),
            current: Mutex::new(String::new()),
            phase: Mutex::new(String::new()),
            started: Instant::now(),
        }))
    }

    pub fn set_totals(&self, bytes: u64, files: u64) {
        self.0.bytes_total.store(bytes, Relaxed);
        self.0.files_total.store(files, Relaxed);
    }

    pub fn add_bytes(&self, n: u64) {
        self.0.bytes_done.fetch_add(n, Relaxed);
    }

    pub fn file_done(&self) {
        self.0.files_done.fetch_add(1, Relaxed);
    }

    pub fn reset_done(&self) {
        self.0.bytes_done.store(0, Relaxed);
        self.0.files_done.store(0, Relaxed);
    }

    pub fn set_current(&self, name: &str) {
        let mut c = self.0.current.lock();
        c.clear();
        c.push_str(name);
    }

    pub fn set_phase(&self, phase: &str) {
        *self.0.phase.lock() = phase.to_string();
    }

    pub fn cancel(&self) {
        self.0.cancelled.store(true, Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Relaxed)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        let elapsed = self.0.started.elapsed();
        let done = self.0.bytes_done.load(Relaxed);
        let secs = elapsed.as_secs_f64();
        ProgressSnapshot {
            bytes_total: self.0.bytes_total.load(Relaxed),
            bytes_done: done,
            files_total: self.0.files_total.load(Relaxed),
            files_done: self.0.files_done.load(Relaxed),
            current: self.0.current.lock().clone(),
            phase: self.0.phase.lock().clone(),
            elapsed_ms: elapsed.as_millis() as u64,
            speed: if secs > 0.05 { (done as f64 / secs) as u64 } else { 0 },
        }
    }
}

/// Counts bytes read into the progress and stops when cancelled.
pub struct ProgressReader<'p, R> {
    inner: R,
    progress: &'p Progress,
}

impl<'p, R> ProgressReader<'p, R> {
    pub fn new(inner: R, progress: &'p Progress) -> Self {
        Self { inner, progress }
    }
}

impl<R: Read> Read for ProgressReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.progress.is_cancelled() {
            return Err(cancel_io());
        }
        let n = self.inner.read(buf)?;
        self.progress.add_bytes(n as u64);
        Ok(n)
    }
}

/// Counts bytes written into the progress and stops when cancelled.
pub struct ProgressWriter<'p, W> {
    inner: W,
    progress: &'p Progress,
}

impl<'p, W> ProgressWriter<'p, W> {
    pub fn new(inner: W, progress: &'p Progress) -> Self {
        Self { inner, progress }
    }

    pub fn into_inner(self) -> W {
        self.inner
    }
}

impl<W: Write> Write for ProgressWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.progress.is_cancelled() {
            return Err(cancel_io());
        }
        let n = self.inner.write(buf)?;
        self.progress.add_bytes(n as u64);
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// A large-buffer copy (the std default is 8 KiB, too small for archives).
pub fn copy_big<R: Read + ?Sized, W: Write + ?Sized>(r: &mut R, w: &mut W) -> io::Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = match r.read(&mut buf) {
            Ok(0) => return Ok(total),
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        w.write_all(&buf[..n])?;
        total += n as u64;
    }
}
