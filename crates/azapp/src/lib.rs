//! Astra Zip's desktop shell: Tauri commands over the `azcore` engine.
//! The full contract with the UI is in docs/API.md.

mod dragout;
mod extras;
mod folders;
mod i18n;
mod jobs;
mod preview;
mod quiet;
mod release;
mod settings;
mod shell;
mod startup;
mod updates;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use azcore::{
    edit::{EditOp, EditOptions},
    read::{ConflictAnswer, ConflictChoice},
    Archive, ArchiveInfo, CreateOptions, Entry, Error, ExtractOptions, Format,
};
use jobs::Jobs;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::json;
use settings::Settings;
use startup::StartupRequest;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_opener::OpenerExt;

type CmdResult<T> = Result<T, Error>;

/// An open archive. Jobs hold `archive` for as long as they run; `meta` is
/// only ever held for a moment, so reading the path or the password never
/// waits for a job.
struct Opened {
    /// None while an edit has the file (Windows can't replace an open file).
    archive: Mutex<Option<Archive>>,
    meta: Mutex<Meta>,
}

struct Meta {
    path: PathBuf,
    password: Option<String>,
}

impl Opened {
    fn new(a: Archive, path: PathBuf, password: Option<String>) -> Self {
        Opened { archive: Mutex::new(Some(a)), meta: Mutex::new(Meta { path, password }) }
    }

    fn path(&self) -> PathBuf {
        self.meta.lock().path.clone()
    }

    fn password(&self) -> Option<String> {
        self.meta.lock().password.clone()
    }

    fn set_password(&self, pw: Option<String>) {
        self.meta.lock().password = pw;
    }

    /// For jobs: waits for whatever else is using the archive.
    fn wait(&self) -> CmdResult<parking_lot::MappedMutexGuard<'_, Archive>> {
        parking_lot::MutexGuard::try_map(self.archive.lock(), Option::as_mut).map_err(|_| Error::Busy)
    }

    /// For quick commands (preview, drag, destinations): gives up after a
    /// moment instead of freezing until a long job ends.
    fn now(&self) -> CmdResult<parking_lot::MappedMutexGuard<'_, Archive>> {
        self.within(Duration::from_millis(250))
    }

    fn within(&self, wait: Duration) -> CmdResult<parking_lot::MappedMutexGuard<'_, Archive>> {
        let g = self.archive.try_lock_for(wait).ok_or(Error::Busy)?;
        parking_lot::MutexGuard::try_map(g, Option::as_mut).map_err(|_| Error::Busy)
    }
}

/// Archives opened from inside another archive are temp copies: editing
/// them would change nothing the user can see, and they aren't "recent".
fn is_temp_copy(path: &Path) -> bool {
    let temp = std::env::temp_dir().join("AstraZip");
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(path).starts_with(canon(&temp))
}

pub struct AppState {
    archives: Mutex<HashMap<u32, Arc<Opened>>>,
    next_archive: AtomicU32,
    jobs: Arc<Jobs>,
    /// The main window's request, and whether its UI has fetched it.
    startup: Mutex<(StartupRequest, bool)>,
    pending: Mutex<Option<StartupRequest>>,
    /// Small job windows ("mini-N"): their request, and whether fetched.
    minis: Mutex<HashMap<String, (StartupRequest, bool)>>,
    next_mini: AtomicU32,
    /// Serialises creating the main window, and the small ones.
    main_window: Mutex<()>,
    mini_lock: Mutex<()>,
    /// Windows being opened for another launch: the app must not quit
    /// meanwhile (e.g. the last small window closing just then).
    opening: AtomicU32,
    settings: Mutex<Settings>,
    mica: Mutex<bool>,
    /// The version whose "what's new" hasn't been seen yet.
    whats_new: Mutex<Option<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenedArchive {
    id: u32,
    info: ArchiveInfo,
    entries: Vec<Entry>,
    can_edit: bool,
}

fn describe(id: u32, a: &Archive) -> OpenedArchive {
    let info = a.info();
    let can_edit = info.format.can_edit() && info.volumes <= 1 && !is_temp_copy(Path::new(&info.path));
    OpenedArchive { id, info, entries: a.entries().to_vec(), can_edit }
}

fn get(state: &AppState, id: u32) -> CmdResult<Arc<Opened>> {
    state.archives.lock().get(&id).cloned().ok_or_else(|| Error::Other("this archive is no longer open".into()))
}

fn open_with_password(path: &Path, password: Option<&str>) -> CmdResult<Archive> {
    let mut a = Archive::open(path, password)?;
    if password.is_some() {
        a.set_password(password)?;
    }
    Ok(a)
}

// ── Archives ────────────────────────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
async fn open_archive(state: State<'_, AppState>, path: String, password: Option<String>) -> CmdResult<OpenedArchive> {
    let p = PathBuf::from(&path);
    let (a, password) = match open_with_password(&p, password.as_deref()) {
        // Hidden names: try the saved passwords before asking.
        Err(Error::PasswordRequired) if password.is_none() => {
            let found = extras::saved_passwords().into_iter().find_map(|pw| open_with_password(&p, Some(&pw)).ok().map(|a| (a, Some(pw))));
            found.ok_or(Error::PasswordRequired)?
        }
        other => (other?, password),
    };
    let id = state.next_archive.fetch_add(1, Ordering::Relaxed) + 1;
    let out = describe(id, &a);
    if !is_temp_copy(&p) {
        settings::push_recent(&path, out.info.archive_size, out.info.format);
    }
    state.archives.lock().insert(id, Arc::new(Opened::new(a, p, password)));
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
fn close_archive(state: State<'_, AppState>, id: u32) {
    state.archives.lock().remove(&id);
}

#[tauri::command(rename_all = "camelCase")]
async fn set_password(state: State<'_, AppState>, id: u32, password: String) -> CmdResult<OpenedArchive> {
    let o = get(&state, id)?;
    let mut a = o.now()?;
    a.set_password(Some(&password))?;
    let out = describe(id, &a);
    o.set_password(Some(password));
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
async fn reload_archive(state: State<'_, AppState>, id: u32) -> CmdResult<OpenedArchive> {
    let o = get(&state, id)?;
    let mut slot = o.archive.try_lock_for(Duration::from_millis(250)).ok_or(Error::Busy)?;
    // Open the new copy first: on failure the old one stays usable.
    let a = open_with_password(&o.path(), o.password().as_deref())?;
    let out = describe(id, &a);
    *slot = Some(a);
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
fn extract(app: AppHandle, state: State<'_, AppState>, id: u32, options: ExtractOptions, delete_after: Option<bool>) -> CmdResult<u32> {
    let o = get(&state, id)?;
    let threads = state.settings.lock().threads;
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut slot = o.archive.lock();
        let a = slot.as_mut().ok_or(Error::Busy)?;
        let mut options = options;
        if options.threads == 0 {
            options.threads = threads;
        }
        let ask = |c: &azcore::read::Conflict| ctx.ask(c);
        let report = a.extract(&options, Some(&ask), &ctx.progress)?;
        if report.archive_removed {
            // Used up while extracting: nothing left to show.
            slot.take();
            return Ok(report);
        }
        // "Delete the archive after extracting": only after a clean, complete run.
        if delete_after.unwrap_or(false) && report.warnings.is_empty() && report.skipped == 0 && options.selection.is_empty() {
            let path = o.path();
            let volumes = a.volume_paths();
            let old = slot.take();
            drop(old);
            if let Err(e) = extras::delete_archive(&volumes) {
                // Not deleted (in use, read-only…): keep the archive usable.
                *slot = open_with_password(&path, o.password().as_deref()).ok();
                return Err(Error::at(&path, e));
            }
        }
        Ok(report)
    }))
}

/// Room for an extraction, and whether it can be done saving space.
#[tauri::command(rename_all = "camelCase")]
async fn space_check(state: State<'_, AppState>, id: u32, options: ExtractOptions) -> CmdResult<azcore::read::SpaceCheck> {
    let o = get(&state, id)?;
    let a = o.within(Duration::from_secs(3))?;
    Ok(a.space_check(&options))
}

/// Room for extracting an archive that isn't open (the Explorer's menu).
#[tauri::command(rename_all = "camelCase")]
async fn space_check_file(path: String, dest: Option<String>, smart: bool, folder: Option<bool>) -> CmdResult<azcore::read::SpaceCheck> {
    let path = Path::new(&path);
    let a = Archive::open(path, None)?;
    let parent = dest.map(PathBuf::from).or_else(|| path.parent().map(Path::to_path_buf)).unwrap_or_default();
    let target = match (folder, smart) {
        (Some(true), _) => parent.join(azcore::paths::archive_stem(path)),
        (_, true) => a.smart_destination(&parent),
        _ => parent,
    };
    Ok(a.space_check(&ExtractOptions { dest: target, ..Default::default() }))
}

/// Jobs that stopped before their end (crash, power cut, full disk, paused).
#[tauri::command]
fn pending_jobs() -> Vec<azcore::journal::Pending> {
    azcore::journal::pending()
}

#[tauri::command(rename_all = "camelCase")]
fn resume_job(app: AppHandle, state: State<'_, AppState>, id: String, password: Option<String>) -> u32 {
    jobs::spawn(&app, &state.jobs, move |ctx| azcore::resume::resume(&id, password.as_deref(), &ctx.progress))
}

#[tauri::command(rename_all = "camelCase")]
fn discard_job(app: AppHandle, state: State<'_, AppState>, id: String, password: Option<String>) -> u32 {
    jobs::spawn(&app, &state.jobs, move |_ctx| azcore::resume::discard(&id, password.as_deref()))
}

#[tauri::command(rename_all = "camelCase")]
fn extract_files(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>, dest: Option<String>, smart: bool, folder: Option<bool>, save_space: Option<bool>) -> u32 {
    let into = match (folder, smart) {
        (Some(true), _) => extras::Into::Folder,
        (_, true) => extras::Into::Smart,
        _ => extras::Into::Here,
    };
    let overwrite = state.settings.lock().overwrite;
    jobs::spawn(&app, &state.jobs, move |ctx| {
        let ask = |c: &azcore::read::Conflict| ctx.ask(c);
        extras::extract_many(&paths, dest.as_deref().map(Path::new), into, overwrite, save_space.unwrap_or(false), Some(&ask), &ctx.progress)
    })
}

/// The folder named after an archive, next to it ("Extract to "Photos\"").
#[tauri::command(rename_all = "camelCase")]
fn folder_destination(path: String) -> String {
    let p = Path::new(&path);
    p.parent().unwrap_or(Path::new("")).join(azcore::paths::archive_stem(p)).to_string_lossy().into_owned()
}

#[tauri::command(rename_all = "camelCase")]
fn scan_archive(app: AppHandle, state: State<'_, AppState>, id: u32) -> CmdResult<u32> {
    let o = get(&state, id)?;
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut a = o.wait()?;
        extras::scan(&mut a, &ctx.progress)
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn find_in_archives(app: AppHandle, state: State<'_, AppState>, root: String, pattern: String, recursive: bool) -> u32 {
    jobs::spawn(&app, &state.jobs, move |ctx| azcore::find_in_archives(Path::new(&root), &pattern, recursive, &ctx.progress))
}

/// Extracts entries to a private temp folder: for dragging them out to the
/// Explorer, or for opening an archive that sits inside this one.
#[tauri::command(rename_all = "camelCase")]
async fn extract_to_temp(state: State<'_, AppState>, id: u32, paths: Vec<String>) -> CmdResult<Vec<String>> {
    let o = get(&state, id)?;
    let mut a = o.now()?;
    Ok(extras::extract_to_temp(&mut a, &paths, "out")?.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
}

/// Drags entries out to the Explorer (Windows): the drag starts now and the
/// files are extracted at the drop, with a job the UI shows as progress
/// (announced by `app://drag-job`). Returns whether something was dropped.
/// Elsewhere it answers Unsupported and the UI extracts first, then drags.
#[tauri::command(rename_all = "camelCase")]
async fn drag_out(app: AppHandle, window: tauri::WebviewWindow, state: State<'_, AppState>, id: u32, paths: Vec<String>) -> CmdResult<bool> {
    let o = get(&state, id)?;
    {
        let a = o.now()?;
        // The password can't be asked for in the middle of a drag: ask first.
        let inside = |e: &Entry| paths.iter().any(|p| e.path == *p || e.path.starts_with(&format!("{p}/")));
        if o.password().is_none() && a.entries().iter().any(|e| e.encrypted && inside(e)) {
            return Err(Error::PasswordRequired);
        }
    }
    native_drag(app, window.label().to_string(), state.jobs.clone(), o, paths).await
}

#[cfg(windows)]
async fn native_drag(app: AppHandle, label: String, jobs: Arc<Jobs>, o: Arc<Opened>, paths: Vec<String>) -> CmdResult<bool> {
    use std::sync::atomic::AtomicU8;
    let plan = dragout::plan(&paths);
    if plan.files.is_empty() {
        return Ok(false);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    let main = app.clone();
    main.run_on_main_thread(move || {
        let items = plan.items.clone();
        let name = paths.first().map(|p| p.rsplit('/').next().unwrap_or(p).to_string()).unwrap_or_default();
        let extract = move || {
            let outcome = Arc::new(AtomicU8::new(0));
            let (o, items, flag) = (Arc::clone(&o), items.clone(), Arc::clone(&outcome));
            let job = jobs::spawn(&app, &jobs, move |ctx| {
                // However the job ends (error, panic), the waiting drop must learn it.
                struct Ended(Arc<AtomicU8>);
                impl Drop for Ended {
                    fn drop(&mut self) {
                        let _ = self.0.compare_exchange(0, 2, Ordering::AcqRel, Ordering::Acquire);
                    }
                }
                let ended = Ended(flag);
                let r = (|| {
                    // The UI thread waits for this: never queue behind a long job.
                    let mut a = o.within(Duration::from_secs(3))?;
                    for (path, dir) in &items {
                        extras::extract_into(&mut a, std::slice::from_ref(path), dir, &ctx.progress)?;
                    }
                    Ok(())
                })();
                if r.is_ok() {
                    ended.0.store(1, Ordering::Release);
                }
                r
            });
            let _ = app.emit_to(label.as_str(), "app://drag-job", json!({ "jobId": job, "name": name }));
            let progress = jobs.progress(job);
            let (app, jobs, label) = (app.clone(), Arc::clone(&jobs), label.clone());
            dragout::Dropping {
                done: outcome,
                tick: Box::new(move || {
                    if let Some(p) = &progress {
                        let _ = app.emit_to(label.as_str(), "job://progress", json!({ "jobId": job, "progress": p.snapshot() }));
                    }
                }),
                cancel: Box::new(move || jobs.cancel(job)),
            }
        };
        let _ = tx.send(dragout::run(plan, extract));
    })
    .map_err(|e| Error::Other(e.to_string()))?;
    rx.await.map_err(|e| Error::Other(e.to_string()))?.map_err(Error::Other)
}

#[cfg(not(windows))]
async fn native_drag(_app: AppHandle, _label: String, _jobs: Arc<Jobs>, _o: Arc<Opened>, _paths: Vec<String>) -> CmdResult<bool> {
    Err(Error::Unsupported("native drag".into()))
}

/// The little picture shown under the pointer while dragging files out.
#[tauri::command(rename_all = "camelCase")]
async fn drag_icon() -> CmdResult<String> {
    let path = std::env::temp_dir().join("AstraZip").join("drag-icon.png");
    if !path.exists() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| Error::at(dir, e))?;
        }
        std::fs::write(&path, include_bytes!("../icons/128x128.png")).map_err(|e| Error::at(&path, e))?;
    }
    Ok(path.to_string_lossy().into_owned())
}

#[tauri::command(rename_all = "camelCase")]
async fn write_text_file(path: String, contents: String) -> CmdResult<()> {
    std::fs::write(&path, contents).map_err(|e| Error::at(&path, e))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SavedPasswords {
    supported: bool,
    passwords: Vec<String>,
}

#[tauri::command(rename_all = "camelCase")]
async fn saved_passwords() -> SavedPasswords {
    SavedPasswords { supported: extras::PASSWORDS_SUPPORTED, passwords: extras::saved_passwords() }
}

#[tauri::command(rename_all = "camelCase")]
async fn set_saved_passwords(passwords: Vec<String>) -> Result<SavedPasswords, String> {
    let mut list: Vec<String> = Vec::new();
    for p in passwords.into_iter().filter(|p| !p.is_empty()) {
        if !list.contains(&p) {
            list.push(p);
        }
    }
    extras::store_passwords(&list)?;
    Ok(SavedPasswords { supported: extras::PASSWORDS_SUPPORTED, passwords: list })
}

/// Tries every saved password on an open archive; the archive keeps the one
/// that works. Returns the refreshed archive, or null when none fits.
#[tauri::command(rename_all = "camelCase")]
async fn try_saved_passwords(state: State<'_, AppState>, id: u32) -> CmdResult<Option<OpenedArchive>> {
    let o = get(&state, id)?;
    let saved = extras::saved_passwords();
    let mut a = o.now()?;
    for pw in saved {
        if extras::password_works(&mut a, &pw) {
            let out = describe(id, &a);
            o.set_password(Some(pw));
            return Ok(Some(out));
        }
    }
    let _ = a.set_password(None);
    Ok(None)
}

#[tauri::command(rename_all = "camelCase")]
async fn smart_destination(state: State<'_, AppState>, id: u32, parent: String) -> CmdResult<String> {
    let o = get(&state, id)?;
    let a = o.now()?;
    Ok(a.smart_destination(Path::new(&parent)).to_string_lossy().into_owned())
}

#[tauri::command(rename_all = "camelCase")]
fn test_archive(app: AppHandle, state: State<'_, AppState>, id: u32) -> CmdResult<u32> {
    let o = get(&state, id)?;
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut a = o.wait()?;
        a.test(&ctx.progress)
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn create_archive(app: AppHandle, state: State<'_, AppState>, options: CreateOptions) -> CmdResult<u32> {
    let threads = state.settings.lock().threads;
    // The self-extractor ships as a resource next to the app.
    let stub = app.path().resource_dir().ok().map(|d| d.join("azsfx.exe")).filter(|p| p.exists());
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut options = options;
        if options.threads == 0 {
            options.threads = threads;
        }
        if options.sfx && options.sfx_stub.is_none() {
            options.sfx_stub = stub.clone();
        }
        azcore::create(&options, &ctx.progress)
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn suggest_output(sources: Vec<String>, format: Format) -> String {
    let sources: Vec<PathBuf> = sources.into_iter().map(PathBuf::from).collect();
    azcore::write::suggested_output(&sources, format).to_string_lossy().into_owned()
}

#[tauri::command(rename_all = "camelCase")]
fn edit_archive(app: AppHandle, state: State<'_, AppState>, id: u32, ops: Vec<EditOp>, password: Option<String>) -> CmdResult<u32> {
    let o = get(&state, id)?;
    let s = state.settings.lock().clone();
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut slot = o.archive.lock();
        let password = password.or_else(|| o.password());
        let path = o.path();
        // Close our handles on the file so it can be replaced.
        *slot = None;
        let opts = EditOptions { password: password.clone(), level: s.default_level, zip_method: s.default_zip_method, threads: s.threads, smart_store: s.smart_store };
        let result = azcore::edit(&path, &ops, &opts, &ctx.progress);
        // Reopen with the password that worked; if that fails, with the old one.
        let reopened = open_with_password(&path, password.as_deref()).or_else(|e| open_with_password(&path, o.password().as_deref()).map_err(|_| e));
        match (result, reopened) {
            (Ok(()), Ok(a)) => {
                let out = describe(id, &a);
                *slot = Some(a);
                o.set_password(password);
                Ok(out)
            }
            (Err(e), Ok(a)) => {
                *slot = Some(a);
                Err(e)
            }
            (_, Err(e)) => Err(e),
        }
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn convert_archive(app: AppHandle, state: State<'_, AppState>, id: u32, options: CreateOptions) -> CmdResult<u32> {
    let o = get(&state, id)?;
    let (path, password) = (o.path(), o.password());
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| azcore::convert(&path, password.as_deref(), &options, &ctx.progress)))
}

#[tauri::command(rename_all = "camelCase")]
fn repair_archive(app: AppHandle, state: State<'_, AppState>, path: String, output: Option<String>, keep_damaged: bool) -> CmdResult<u32> {
    let input = PathBuf::from(&path);
    let out = output.map(PathBuf::from).unwrap_or_else(|| {
        let stem = azcore::paths::archive_stem(&input);
        azcore::paths::unique_path(&input.with_file_name(format!("{stem} (reparado).zip")))
    });
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| azcore::repair_zip(&input, &out, keep_damaged, &ctx.progress)))
}

#[tauri::command(rename_all = "camelCase")]
async fn preview_entry(state: State<'_, AppState>, id: u32, index: usize) -> CmdResult<preview::Preview> {
    let o = get(&state, id)?;
    let mut a = o.now()?;
    let e = a.entries().iter().find(|e| e.index == index).cloned().ok_or(Error::Other("no such entry".into()))?;
    let data = a.read_entry(index, preview::limit_for(&e.path))?;
    Ok(preview::build(e.name(), e.size, data))
}

/// Extracts one entry to a private temp folder and opens it with its app.
#[tauri::command(rename_all = "camelCase")]
async fn open_entry(app: AppHandle, state: State<'_, AppState>, id: u32, index: usize) -> CmdResult<()> {
    let o = get(&state, id)?;
    let mut a = o.now()?;
    let e = a.entries().iter().find(|e| e.index == index).cloned().ok_or(Error::Other("no such entry".into()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let dest = std::env::temp_dir().join("AstraZip").join(format!("{id}-{index}-{stamp}"));
    let base = e.path.rsplit_once('/').map(|(p, _)| p.to_string());
    let opts = ExtractOptions { dest: dest.clone(), selection: vec![e.path.clone()], base, overwrite: azcore::Overwrite::Replace, ..Default::default() };
    a.extract(&opts, None, &azcore::Progress::new())?;
    let file = azcore::paths::safe_join(&dest, e.name()).ok().flatten().unwrap_or(dest);
    app.opener().open_path(file.to_string_lossy(), None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

// ── Tools ───────────────────────────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
fn hash_files(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>) -> u32 {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    jobs::spawn(&app, &state.jobs, move |ctx| Ok::<_, Error>(azcore::hash_files(&paths, &ctx.progress)))
}

#[tauri::command(rename_all = "camelCase")]
fn benchmark(app: AppHandle, state: State<'_, AppState>) -> u32 {
    jobs::spawn(&app, &state.jobs, move |ctx| azcore::benchmark(&ctx.progress))
}

#[tauri::command(rename_all = "camelCase")]
fn split_file(app: AppHandle, state: State<'_, AppState>, path: String, size: u64) -> u32 {
    jobs::spawn(&app, &state.jobs, move |ctx| azcore::volumes::split(Path::new(&path), size, &ctx.progress))
}

#[tauri::command(rename_all = "camelCase")]
fn join_files(app: AppHandle, state: State<'_, AppState>, path: String) -> u32 {
    jobs::spawn(&app, &state.jobs, move |ctx| azcore::volumes::join(Path::new(&path), &ctx.progress))
}

#[tauri::command(rename_all = "camelCase")]
fn cancel_job(state: State<'_, AppState>, job_id: u32) {
    state.jobs.cancel(job_id);
}

#[tauri::command(rename_all = "camelCase")]
fn answer_conflict(state: State<'_, AppState>, job_id: u32, choice: ConflictChoice, apply_to_all: bool) {
    state.jobs.answer(job_id, ConflictAnswer { choice, apply_to_all });
}

// ── App ─────────────────────────────────────────────────────────────────

#[tauri::command(rename_all = "camelCase")]
fn get_settings(state: State<'_, AppState>) -> Settings {
    state.settings.lock().clone()
}

#[tauri::command(rename_all = "camelCase")]
fn set_settings(state: State<'_, AppState>, settings: Settings) -> Settings {
    let mut settings = settings;
    let (old_lang, old_format) = {
        let s = state.settings.lock();
        // The Explorer choices are kept by the integration commands, not the UI.
        settings.shell_menu = s.shell_menu;
        settings.shell_formats = s.shell_formats.clone();
        (s.language.clone(), s.default_format)
    };
    settings::save(&settings);
    *state.settings.lock() = settings.clone();
    // The Explorer menu speaks the app's language and names "Add to "x.zip""
    // with the default format: rewrite it when either changes.
    if i18n::resolve(&old_lang) != i18n::resolve(&settings.language) || old_format != settings.default_format {
        let st = shell::status();
        if st.supported && (st.context_menu || !st.associations.is_empty()) {
            let _ = shell::set(st.context_menu, &st.associations, &settings);
        }
    }
    settings
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LanguageInfo {
    /// What is used now (the setting, or the system's when "system").
    current: &'static str,
    system: &'static str,
    available: Vec<(String, String)>,
}

/// The languages Astra Zip speaks, with their own names.
#[tauri::command(rename_all = "camelCase")]
fn languages(state: State<'_, AppState>) -> LanguageInfo {
    let current = i18n::resolve(&state.settings.lock().language);
    let available = i18n::LANGUAGES.iter().map(|c| (c.to_string(), i18n::Catalog::new(c).t("name", &[]))).collect();
    LanguageInfo { current, system: i18n::system(), available }
}

/// What this window was opened for (consumed once).
#[tauri::command(rename_all = "camelCase")]
fn startup_request(window: tauri::WebviewWindow, state: State<'_, AppState>) -> StartupRequest {
    if window.label().starts_with("mini-") {
        let mut m = state.minis.lock();
        return match m.get_mut(window.label()) {
            Some((req, fetched)) => {
                *fetched = true;
                std::mem::take(req)
            }
            None => StartupRequest::default(),
        };
    }
    let mut s = state.startup.lock();
    s.1 = true;
    std::mem::take(&mut s.0)
}

#[tauri::command(rename_all = "camelCase")]
fn recent_archives() -> Vec<settings::Recent> {
    settings::load_recent()
}

#[tauri::command(rename_all = "camelCase")]
fn clear_recent() {
    settings::clear_recent();
}

#[tauri::command(rename_all = "camelCase")]
fn reveal_path(app: AppHandle, path: String) -> CmdResult<()> {
    app.opener().reveal_item_in_dir(&path).map_err(|e| Error::Other(e.to_string()))
}

/// Shows a folder in the Explorer window that already has it (or its
/// parent) open; opens a new window only when there is none.
#[tauri::command(rename_all = "camelCase")]
fn show_folder(app: AppHandle, path: String) -> CmdResult<()> {
    if folders::show(Path::new(&path)) {
        return Ok(());
    }
    app.opener().open_path(path, None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

#[tauri::command(rename_all = "camelCase")]
fn open_path(app: AppHandle, path: String) -> CmdResult<()> {
    app.opener().open_path(path, None::<&str>).map_err(|e| Error::Other(e.to_string()))
}

#[tauri::command(rename_all = "camelCase")]
fn shell_integration() -> shell::ShellStatus {
    shell::status()
}

#[tauri::command(rename_all = "camelCase")]
fn set_shell_integration(state: State<'_, AppState>, context_menu: bool, associations: Vec<Format>) -> Result<shell::ShellStatus, String> {
    let prefs = state.settings.lock().clone();
    let now = shell::set(context_menu, &associations, &prefs)?;
    remember_shell(&state, &now);
    Ok(now)
}

/// Keeps the user's Explorer choices in the settings (installs restore them).
fn remember_shell(state: &AppState, now: &shell::ShellStatus) {
    if !now.supported {
        return;
    }
    let mut s = state.settings.lock();
    s.shell_menu = Some(now.context_menu);
    s.shell_formats = Some(now.associations.clone());
    settings::save(&s);
}

#[tauri::command(rename_all = "camelCase")]
fn make_default_app(state: State<'_, AppState>) -> Result<shell::MakeDefault, String> {
    let prefs = state.settings.lock().clone();
    let r = shell::make_default(&prefs)?;
    remember_shell(&state, &r.status);
    Ok(r)
}

#[tauri::command(rename_all = "camelCase")]
fn system_info(state: State<'_, AppState>) -> serde_json::Value {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    json!({
        "os": os,
        "threads": std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4),
        "version": env!("CARGO_PKG_VERSION"),
        "mica": *state.mica.lock(),
        "home": dirs::home_dir(),
        "desktop": dirs::desktop_dir(),
        "downloads": dirs::download_dir(),
        "documents": dirs::document_dir(),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PathInfo {
    path: String,
    name: String,
    is_dir: bool,
    size: u64,
    is_archive: bool,
}

#[tauri::command(rename_all = "camelCase")]
async fn path_info(paths: Vec<String>) -> Vec<PathInfo> {
    paths
        .into_iter()
        .map(|p| {
            let path = PathBuf::from(&p);
            let meta = std::fs::metadata(&path).ok();
            PathInfo {
                name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone()),
                is_dir: meta.as_ref().is_some_and(|m| m.is_dir()),
                size: meta.as_ref().map_or(0, |m| m.len()),
                is_archive: meta.as_ref().is_some_and(|m| m.is_file()) && startup::is_archive(&path),
                path: p,
            }
        })
        .collect()
}

/// A second launch (double-click while open, or a multi-select context
/// menu firing many processes): merge what arrives within a moment, then
/// hand it to the UI once.
/// Another launch (double click, Explorer menu) while Astra Zip runs. Jobs
/// from the Explorer menu get their own small window and never take over
/// the main one; anything else goes to the main window (created if needed).
/// Selecting 20 files launches 20 processes: requests arriving together are
/// merged into one job.
///
/// This runs inside the event loop, where creating a window could deadlock:
/// the work happens on a helper thread, and the app won't quit meanwhile.
fn on_second_instance(app: &AppHandle, argv: Vec<String>, cwd: String) {
    let req = startup::parse(&argv, Some(Path::new(&cwd)));
    app.state::<AppState>().opening.fetch_add(1, Ordering::AcqRel);
    let app = app.clone();
    std::thread::spawn(move || {
        deliver(&app, req);
        app.state::<AppState>().opening.fetch_sub(1, Ordering::AcqRel);
    });
}

fn deliver(app: &AppHandle, req: StartupRequest) {
    if req.action == startup::Action::None {
        focus(app);
        return;
    }
    let state = app.state::<AppState>();
    if req.standalone {
        // One at a time, so a burst ends up in one window.
        let _one = state.mini_lock.lock();
        // A small window that hasn't fetched its job yet takes this one too.
        {
            let mut m = state.minis.lock();
            if let Some((cur, _)) = m.values_mut().find(|(c, fetched)| !*fetched && c.action == req.action) {
                startup::merge(cur, req);
                return;
            }
        }
        open_mini(app, req);
        return;
    }
    let has_main = app.get_webview_window("main").is_some();
    {
        let mut s = state.startup.lock();
        if !has_main || !s.1 {
            // The main window's UI hasn't asked yet (or doesn't exist): it
            // gets everything at once when it does.
            startup::merge(&mut s.0, req);
            drop(s);
            focus(app);
            return;
        }
    }
    if queue(&state.pending, req) {
        std::thread::sleep(Duration::from_millis(900));
        let req = state.pending.lock().take();
        if let Some(req) = req {
            if app.get_webview_window("main").is_some() {
                let _ = app.emit_to("main", "app://open", req);
            } else {
                // Closed meanwhile: the next main window gets it.
                startup::merge(&mut state.startup.lock().0, req);
            }
        }
        focus(app);
    }
}

/// Adds a request to a waiting slot; true when the slot was empty (the
/// caller then schedules its delivery).
fn queue(slot: &Mutex<Option<StartupRequest>>, req: StartupRequest) -> bool {
    let mut p = slot.lock();
    match p.as_mut() {
        Some(cur) => {
            startup::merge(cur, req);
            false
        }
        None => {
            *p = Some(req);
            true
        }
    }
}

/// Shows the main window, creating it the first time (an app launched only
/// for an Explorer job never creates it).
fn focus(app: &AppHandle) {
    let w = app.get_webview_window("main").or_else(|| build_main(app));
    if let Some(w) = w {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn build_main(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    let state = app.state::<AppState>();
    let _one = state.main_window.lock();
    if let Some(w) = app.get_webview_window("main") {
        return Some(w);
    }
    // A new main window fetches its request again.
    state.startup.lock().1 = false;
    let config = app.config().app.windows.iter().find(|w| w.label == "main")?.clone();
    let w = tauri::WebviewWindowBuilder::from_config(app, &config).ok()?.build().ok()?;
    apply_material(app, &w);
    let _ = w.show();
    Some(w)
}

/// A small window for one Explorer job (extract here, compress to…), made at
/// its final size so nothing big flashes on screen.
fn open_mini(app: &AppHandle, req: StartupRequest) {
    let state = app.state::<AppState>();
    let label = format!("mini-{}", state.next_mini.fetch_add(1, Ordering::Relaxed) + 1);
    state.minis.lock().insert(label.clone(), (req, false));
    let built = tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::App("index.html".into()))
        .title("Astra Zip")
        .inner_size(440.0, 210.0)
        .resizable(false)
        .maximizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(true)
        .center()
        .focused(true)
        .disable_drag_drop_handler()
        .build();
    match built {
        Ok(w) => apply_material(app, &w),
        Err(_) => {
            state.minis.lock().remove(&label);
        }
    }
}

/// Mica on Windows 11 (Windows 10 keeps an opaque window), vibrancy on macOS.
fn apply_material(app: &AppHandle, window: &tauri::WebviewWindow) {
    #[cfg(windows)]
    {
        let ok = window_vibrancy::apply_mica(window, None).is_ok();
        *app.state::<AppState>().mica.lock() = ok;
    }
    #[cfg(target_os = "macos")]
    {
        let ok = window_vibrancy::apply_vibrancy(window, window_vibrancy::NSVisualEffectMaterial::Sidebar, None, None).is_ok();
        *app.state::<AppState>().mica.lock() = ok;
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = (app, window);
}

pub fn run() {
    azcore::util::init();
    // Interrupted jobs are kept here, next to the settings (`az` uses it too).
    azcore::journal::set_dir(settings::dir().join("jobs"));
    let args: Vec<String> = std::env::args().collect();
    // Installer hooks
    if args.iter().any(|a| a == "--register") {
        // What the user chose (kept in the settings, which an update or a
        // reinstall doesn't touch); on a first install, the menu and every
        // archive format but disc images; for settings from before choices
        // were kept, what the registry shows now.
        shell::migrate_installer_associations();
        let mut prefs = settings::load();
        let st = shell::status();
        // Nothing registered and no saved choice: an older uninstaller ran
        // first (manual upgrade), so the registry tells nothing; defaults.
        let nothing = !st.context_menu && st.associations.is_empty();
        let (menu, formats) = match (prefs.shell_menu, prefs.shell_formats.clone()) {
            (Some(m), Some(f)) => (m, f),
            _ if settings::fresh_install() || !prefs.setup_done || nothing => (true, shell::DEFAULT_SET.to_vec()),
            _ => (st.context_menu, st.associations.clone()),
        };
        if let Ok(now) = shell::set(menu, &formats, &prefs) {
            prefs.shell_menu = Some(now.context_menu);
            prefs.shell_formats = Some(now.associations);
            settings::save(&prefs);
        }
        return;
    }
    if args.iter().any(|a| a == "--unregister") {
        shell::unregister_all();
        return;
    }
    let startup = startup::parse(&args, std::env::current_dir().ok().as_deref());
    let fresh = settings::fresh_install();
    let whats_new = updates::init_whats_new(fresh);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(on_second_instance))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_drag::init())
        .manage(AppState {
            archives: Mutex::new(HashMap::new()),
            next_archive: AtomicU32::new(0),
            jobs: Arc::new(Jobs::default()),
            startup: Mutex::new((startup, false)),
            pending: Mutex::new(None),
            minis: Mutex::new(HashMap::new()),
            next_mini: AtomicU32::new(0),
            main_window: Mutex::new(()),
            mini_lock: Mutex::new(()),
            opening: AtomicU32::new(0),
            settings: Mutex::new(settings::load()),
            mica: Mutex::new(false),
            whats_new: Mutex::new(whats_new),
        })
        .setup(|app| {
            // Launched from the Explorer menu: only the small job window.
            let state = app.state::<AppState>();
            let explorer_job = state.startup.lock().0.standalone;
            if explorer_job {
                let req = std::mem::take(&mut state.startup.lock().0);
                open_mini(app.handle(), req);
            } else {
                build_main(app.handle());
            }
            updates::start(app.handle());
            std::thread::spawn(|| {
                extras::sweep_temp();
                shell::migrate_installer_associations();
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(e) = event {
                match e {
                    tauri::DragDropEvent::Enter { paths, .. } => {
                        let _ = window.emit_to(window.label(), "app://drag-enter", json!({ "paths": paths }));
                    }
                    tauri::DragDropEvent::Leave => {
                        let _ = window.emit_to(window.label(), "app://drag-leave", json!({}));
                    }
                    tauri::DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit_to(window.label(), "app://drop", json!({ "paths": paths }));
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_archive,
            close_archive,
            set_password,
            reload_archive,
            extract,
            smart_destination,
            show_folder,
            drag_out,
            folder_destination,
            test_archive,
            create_archive,
            suggest_output,
            edit_archive,
            convert_archive,
            repair_archive,
            preview_entry,
            open_entry,
            hash_files,
            benchmark,
            split_file,
            join_files,
            cancel_job,
            answer_conflict,
            get_settings,
            set_settings,
            startup_request,
            recent_archives,
            clear_recent,
            reveal_path,
            open_path,
            shell_integration,
            set_shell_integration,
            make_default_app,
            system_info,
            path_info,
            extract_files,
            space_check,
            space_check_file,
            pending_jobs,
            resume_job,
            discard_job,
            scan_archive,
            find_in_archives,
            extract_to_temp,
            write_text_file,
            drag_icon,
            saved_passwords,
            set_saved_passwords,
            try_saved_passwords,
            languages,
            updates::update_info,
            updates::update_check,
            updates::update_install,
            updates::update_hold,
            updates::whats_new,
            updates::whats_new_seen,
        ])
        .build(tauri::generate_context!())
        .expect("error while running Astra Zip")
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { api, code: None, .. } = event {
                // The last window closed while another launch is opening one.
                if app.state::<AppState>().opening.load(Ordering::Acquire) > 0 {
                    api.prevent_exit();
                }
            }
        });
}
