//! The job journal: what lets a long extraction or compression continue
//! after the computer was switched off, crashed or ran out of space.
//!
//! Each job keeps, in the journal folder the app chooses (`set_dir`):
//! - `<id>.json`: what the job is (archive, destination, options, the plan),
//!   written once, atomically;
//! - `<id>.log`: one JSON line per step made durable (files written and
//!   flushed to the disk, archive space given back, entries committed),
//!   appended and flushed before anything that depends on it happens;
//! - `<id>.lock`: held while a process works on the job (released by the
//!   system if that process dies), so two never run the same job;
//! - `<id>.tail`: when an archive is shortened from its end, the index that
//!   was there (the archive is still read through it when continuing).
//!
//! A torn last line (power cut in the middle of a write) is ignored.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, BufRead, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};

use parking_lot::Mutex;
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::error::{Error, Result};

static DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<PathBuf>> {
    DIR.get_or_init(|| Mutex::new(None))
}

/// Where journals live (the app's data folder). Without it, jobs can't be
/// continued after a crash and space-saving modes are not offered.
pub fn set_dir(dir: impl Into<PathBuf>) {
    *slot().lock() = Some(dir.into());
}

pub fn dir() -> Option<PathBuf> {
    slot().lock().clone()
}

/// Where Astra Zip keeps journals: next to its settings (%APPDATA%\AstraZip
/// on Windows), so the app and `az` see each other's interrupted jobs.
pub fn default_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }?;
    Some(base.join("AstraZip").join("jobs"))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn new_id() -> String {
    let mut r = [0u8; 6];
    let _ = getrandom::fill(&mut r);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    format!("{t:x}-{}", r.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() < 64 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Writes a small file so that after a crash it is either the old or the new
/// content, never half of each.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
    }
    crate::fsx::rename_durable(&tmp, path)
}

/// Exclusive hold on a job by this process; dropped (or the process gone) = free.
pub struct JobLock {
    _file: File,
    path: PathBuf,
}

impl JobLock {
    fn take(path: &Path) -> Result<JobLock> {
        #[cfg(windows)]
        let file = {
            use std::os::windows::fs::OpenOptionsExt;
            OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(path).map_err(|e| {
                if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(33) {
                    Error::Busy
                } else {
                    Error::at(path, e)
                }
            })?
        };
        #[cfg(unix)]
        let file = {
            use std::os::fd::AsRawFd;
            use std::os::unix::fs::MetadataExt;
            let f = OpenOptions::new().write(true).create(true).truncate(false).open(path).map_err(|e| Error::at(path, e))?;
            if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
                return Err(Error::Busy);
            }
            // The holder may have removed the file between our open and our
            // lock: then we hold a lock nobody else sees. Take it again.
            let same = match (f.metadata(), fs::metadata(path)) {
                (Ok(a), Ok(b)) => a.ino() == b.ino() && a.dev() == b.dev(),
                _ => false,
            };
            if !same {
                drop(f);
                return JobLock::take(path);
            }
            f
        };
        #[cfg(not(any(windows, unix)))]
        let file = OpenOptions::new().write(true).create(true).truncate(false).open(path).map_err(|e| Error::at(path, e))?;
        Ok(JobLock { _file: file, path: path.to_path_buf() })
    }

    /// Whether another process holds the job right now.
    fn is_held(path: &Path) -> bool {
        matches!(JobLock::take(path), Err(Error::Busy))
    }
}

impl Drop for JobLock {
    fn drop(&mut self) {
        // Removing it while still open is fine everywhere we run; a job that
        // finished has no journal left to lock anyway.
        let _ = fs::remove_file(&self.path);
    }
}

/// One job's journal, open for appending.
pub struct Journal {
    pub id: String,
    dir: PathBuf,
    /// The log, and the length of its last complete line (None once a write
    /// failed and couldn't be cut back: nothing more is written).
    log: Mutex<(File, Option<u64>)>,
    _lock: JobLock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope<T> {
    version: u32,
    created: i64,
    job: T,
}

const VERSION: u32 = 1;

impl Journal {
    /// Starts a journal for a new job. None when no journal folder is set.
    pub fn create<T: Serialize>(job: &T) -> Result<Option<Journal>> {
        let Some(dir) = dir() else { return Ok(None) };
        fs::create_dir_all(&dir).map_err(|e| Error::at(&dir, e))?;
        let id = new_id();
        let lock = JobLock::take(&dir.join(format!("{id}.lock")))?;
        let env = Envelope { version: VERSION, created: now(), job };
        let json = serde_json::to_vec(&env).map_err(|e| Error::Other(e.to_string()))?;
        let log_path = dir.join(format!("{id}.log"));
        let log = OpenOptions::new().create(true).append(true).open(&log_path).map_err(|e| Error::at(&log_path, e))?;
        // The record last: a job is listed only once it is complete.
        write_atomic(&dir.join(format!("{id}.json")), &json).map_err(|e| Error::at(&dir, e))?;
        Ok(Some(Journal { id, dir, log: Mutex::new((log, Some(0))), _lock: lock }))
    }

    /// Takes over an interrupted job: its record and every step logged so far.
    pub fn reopen<T: DeserializeOwned>(id: &str) -> Result<(Journal, T, Vec<serde_json::Value>)> {
        let dir = dir().ok_or_else(|| Error::Other("no journal folder".into()))?;
        if !valid_id(id) {
            return Err(Error::Other("unknown job".into()));
        }
        let lock = JobLock::take(&dir.join(format!("{id}.lock")))?;
        let record = dir.join(format!("{id}.json"));
        let data = fs::read(&record).map_err(|e| Error::at(&record, e))?;
        let env: Envelope<T> = serde_json::from_slice(&data).map_err(|e| Error::Other(format!("job record: {e}")))?;
        let log_path = dir.join(format!("{id}.log"));
        let steps = read_log(&log_path);
        // Cut a torn last line away so new lines start clean.
        let good: u64 = steps.1;
        let log = OpenOptions::new().create(true).write(true).truncate(false).open(&log_path).map_err(|e| Error::at(&log_path, e))?;
        log.set_len(good).map_err(|e| Error::at(&log_path, e))?;
        drop(log);
        let log = OpenOptions::new().append(true).open(&log_path).map_err(|e| Error::at(&log_path, e))?;
        Ok((Journal { id: id.to_string(), dir, log: Mutex::new((log, Some(good))), _lock: lock }, env.job, steps.0))
    }

    /// Appends steps and returns only once they are on the disk.
    pub fn append<S: Serialize>(&self, steps: &[S]) -> io::Result<()> {
        if steps.is_empty() {
            return Ok(());
        }
        let mut buf = Vec::with_capacity(steps.len() * 16);
        for s in steps {
            serde_json::to_writer(&mut buf, s).map_err(io::Error::other)?;
            buf.push(b'\n');
        }
        let mut g = self.log.lock();
        let (f, good) = &mut *g;
        let Some(len) = *good else { return Err(io::Error::other("the job journal can't be written any more")) };
        match f.write_all(&buf).and_then(|_| f.sync_data()) {
            Ok(()) => {
                *good = Some(len + buf.len() as u64);
                Ok(())
            }
            Err(e) => {
                // A half line must not glue onto the next one: cut it off,
                // or stop writing at all.
                *good = f.set_len(len).and_then(|_| f.sync_data()).ok().map(|_| len);
                Err(e)
            }
        }
    }

    pub fn side_path(&self, ext: &str) -> PathBuf {
        self.dir.join(format!("{}.{ext}", self.id))
    }

    /// The job is over (done, or given up): its journal goes.
    pub fn finish(self) {
        for ext in ["json", "log", "tail", "json.tmp", "tmp"] {
            let _ = fs::remove_file(self.dir.join(format!("{}.{ext}", self.id)));
        }
        // The lock file goes when `_lock` drops.
    }
}

/// The steps of a log, and the length of its intact part.
fn read_log(path: &Path) -> (Vec<serde_json::Value>, u64) {
    let Ok(f) = File::open(path) else { return (Vec::new(), 0) };
    let mut r = io::BufReader::new(f);
    let mut out = Vec::new();
    let mut good = 0u64;
    let mut line = Vec::new();
    loop {
        line.clear();
        match r.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                if line.last() != Some(&b'\n') {
                    break; // torn
                }
                match serde_json::from_slice::<serde_json::Value>(&line[..n - 1]) {
                    Ok(v) => {
                        out.push(v);
                        good += n as u64;
                    }
                    Err(_) => break,
                }
            }
        }
    }
    (out, good)
}

/// A job that stopped before its end, as the "Continue" list shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pending {
    pub id: String,
    pub created: i64,
    /// "extract", "create", "append", "split", "join".
    pub kind: String,
    /// The archive (extracting) or the archive being made.
    pub archive: PathBuf,
    /// Where files go (extracting) or the first source (creating).
    pub target: PathBuf,
    pub bytes_total: u64,
    pub bytes_done: u64,
    pub files_total: u64,
    pub files_done: u64,
    /// The archive is being used up as it is extracted (it can't be "discarded" back).
    pub consuming: bool,
    /// Originals are deleted as they go into the archive.
    pub moving: bool,
    pub needs_password: bool,
}

/// Every interrupted job (none running in any process).
pub fn pending() -> Vec<Pending> {
    let Some(dir) = dir() else { return Vec::new() };
    let Ok(rd) = fs::read_dir(&dir) else { return Vec::new() };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(id) = name.strip_suffix(".json") else { continue };
        if !valid_id(id) || JobLock::is_held(&dir.join(format!("{id}.lock"))) {
            continue;
        }
        if let Some(p) = crate::resume::describe(id, &e.path(), &dir.join(format!("{id}.log"))) {
            out.push(p);
        }
    }
    out.sort_by_key(|p| p.created);
    out
}

/// Loads a record without taking the job (for listing).
pub(crate) fn peek<T: DeserializeOwned>(record: &Path, log: &Path) -> Option<(i64, T, Vec<serde_json::Value>)> {
    let data = fs::read(record).ok()?;
    let env: Envelope<T> = serde_json::from_slice(&data).ok()?;
    Some((env.created, env.job, read_log(log).0))
}

/// Bytes as a short hex string (for names and extra fields in the log).
pub(crate) fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub(crate) fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// One journal folder for all unit tests (the folder is global).
#[cfg(test)]
pub(crate) fn test_dir() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| set_dir(tempfile::tempdir().unwrap().keep().join("jobs")));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torn_lines_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.log");
        fs::write(&p, b"{\"d\":1}\n{\"d\":2}\n{\"d\":").unwrap();
        let (steps, good) = read_log(&p);
        assert_eq!(steps.len(), 2);
        assert_eq!(good, 16);
    }

    #[test]
    fn hex_round_trip() {
        assert_eq!(unhex(&hex(b"\x00\xffAz")).unwrap(), b"\x00\xffAz");
        assert!(unhex("abc").is_none());
    }
}
