//! Long operations run on their own thread as "jobs". The UI gets
//! `job://progress` about ten times a second, then `job://done` or
//! `job://error`. Conflicts during extraction pause the job and ask the UI.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc, Arc,
    },
    thread,
    time::Duration,
};

use azcore::{
    read::{Conflict, ConflictAnswer, ConflictChoice},
    Error, Progress,
};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

#[derive(Default)]
pub struct Jobs {
    next: AtomicU32,
    running: Mutex<HashMap<u32, Running>>,
}

struct Running {
    progress: Progress,
    answer: Option<mpsc::Sender<ConflictAnswer>>,
}

impl Jobs {
    /// The live progress of a running job.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn progress(&self, id: u32) -> Option<Progress> {
        self.running.lock().get(&id).map(|r| r.progress.clone())
    }

    /// Whether any job is still running (an update must not cut one short).
    pub fn any_running(&self) -> bool {
        !self.running.lock().is_empty()
    }

    pub fn cancel(&self, id: u32) {
        if let Some(r) = self.running.lock().get_mut(&id) {
            r.progress.cancel();
            // A job waiting on a conflict must wake up to notice.
            if let Some(tx) = r.answer.take() {
                let _ = tx.send(ConflictAnswer { choice: ConflictChoice::Cancel, apply_to_all: true });
            }
        }
    }

    pub fn answer(&self, id: u32, answer: ConflictAnswer) {
        if let Some(r) = self.running.lock().get(&id) {
            if let Some(tx) = &r.answer {
                let _ = tx.send(answer);
            }
        }
    }
}

/// What a job's body gets: progress and a way to ask about conflicts.
pub struct JobCtx {
    pub id: u32,
    pub progress: Progress,
    app: AppHandle,
    answers: Mutex<mpsc::Receiver<ConflictAnswer>>,
}

impl JobCtx {
    /// Blocks the job until the user answers in the UI.
    pub fn ask(&self, c: &Conflict) -> ConflictAnswer {
        if self.progress.is_cancelled() {
            return ConflictAnswer { choice: ConflictChoice::Cancel, apply_to_all: true };
        }
        let _ = self.app.emit("job://conflict", json!({ "jobId": self.id, "conflict": c }));
        self.answers.lock().recv().unwrap_or(ConflictAnswer { choice: ConflictChoice::Cancel, apply_to_all: true })
    }
}

/// Starts `body` on a worker thread and returns the job id right away.
pub fn spawn<T, F>(app: &AppHandle, jobs: &Arc<Jobs>, body: F) -> u32
where
    T: Serialize,
    F: FnOnce(&JobCtx) -> Result<T, Error> + Send + 'static,
{
    let id = jobs.next.fetch_add(1, Ordering::Relaxed) + 1;
    let progress = Progress::new();
    let (tx, rx) = mpsc::channel();
    jobs.running.lock().insert(id, Running { progress: progress.clone(), answer: Some(tx) });
    let ctx = JobCtx { id, progress: progress.clone(), app: app.clone(), answers: Mutex::new(rx) };

    // Progress pump
    let finished = Arc::new(AtomicBool::new(false));
    {
        let (app, progress, finished) = (app.clone(), progress.clone(), Arc::clone(&finished));
        thread::spawn(move || {
            while !finished.load(Ordering::Relaxed) {
                let _ = app.emit("job://progress", json!({ "jobId": id, "progress": progress.snapshot() }));
                thread::sleep(Duration::from_millis(100));
            }
        });
    }

    let (app, jobs) = (app.clone(), Arc::clone(jobs));
    thread::Builder::new()
        .name(format!("job-{id}"))
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| body(&ctx)));
            finished.store(true, Ordering::Relaxed);
            jobs.running.lock().remove(&id);
            let _ = app.emit("job://progress", json!({ "jobId": id, "progress": ctx.progress.snapshot() }));
            match result {
                Ok(Ok(v)) => {
                    let value = serde_json::to_value(v).unwrap_or(Value::Null);
                    let _ = app.emit("job://done", json!({ "jobId": id, "result": value }));
                }
                Ok(Err(e)) => {
                    let _ = app.emit("job://error", json!({ "jobId": id, "error": e }));
                }
                Err(panic) => {
                    let msg =
                        panic.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unexpected failure".into());
                    let _ = app.emit("job://error", json!({ "jobId": id, "error": { "kind": "other", "message": msg } }));
                }
            }
        })
        .expect("spawn job thread");
    id
}
