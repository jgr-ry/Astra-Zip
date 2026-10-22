//! Astra Zip's desktop shell: Tauri commands over the `azcore` engine.
//! The full contract with the UI is in docs/API.md.

mod extras;
mod i18n;
mod jobs;
mod preview;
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

struct Opened {
    /// None while an edit has the file (Windows can't replace an open file).
    archive: Option<Archive>,
    path: PathBuf,
    password: Option<String>,
}

pub struct AppState {
    archives: Mutex<HashMap<u32, Arc<Mutex<Opened>>>>,
    next_archive: AtomicU32,
    jobs: Arc<Jobs>,
    startup: Mutex<(StartupRequest, bool)>,
    pending: Mutex<Option<StartupRequest>>,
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
    let can_edit = info.format.can_edit() && info.volumes <= 1;
    OpenedArchive { id, info, entries: a.entries().to_vec(), can_edit }
}

fn get(state: &AppState, id: u32) -> CmdResult<Arc<Mutex<Opened>>> {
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
    settings::push_recent(&path, out.info.archive_size, out.info.format);
    state.archives.lock().insert(id, Arc::new(Mutex::new(Opened { archive: Some(a), path: p, password })));
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
fn close_archive(state: State<'_, AppState>, id: u32) {
    state.archives.lock().remove(&id);
}

#[tauri::command(rename_all = "camelCase")]
async fn set_password(state: State<'_, AppState>, id: u32, password: String) -> CmdResult<OpenedArchive> {
    let o = get(&state, id)?;
    let mut g = o.lock();
    let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
    a.set_password(Some(&password))?;
    let out = describe(id, a);
    g.password = Some(password);
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
async fn reload_archive(state: State<'_, AppState>, id: u32) -> CmdResult<OpenedArchive> {
    let o = get(&state, id)?;
    let mut g = o.lock();
    g.archive = None;
    let a = open_with_password(&g.path, g.password.as_deref())?;
    let out = describe(id, &a);
    g.archive = Some(a);
    Ok(out)
}

#[tauri::command(rename_all = "camelCase")]
fn extract(app: AppHandle, state: State<'_, AppState>, id: u32, options: ExtractOptions, delete_after: Option<bool>) -> CmdResult<u32> {
    let o = get(&state, id)?;
    let threads = state.settings.lock().threads;
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut g = o.lock();
        let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
        let mut options = options;
        if options.threads == 0 {
            options.threads = threads;
        }
        let ask = |c: &azcore::read::Conflict| ctx.ask(c);
        let report = a.extract(&options, Some(&ask), &ctx.progress)?;
        // "Delete the archive after extracting": only after a clean, complete run.
        if delete_after.unwrap_or(false) && report.warnings.is_empty() && report.skipped == 0 && options.selection.is_empty() {
            g.archive = None;
            extras::delete_archive(&g.path).map_err(|e| Error::at(&g.path, e))?;
        }
        Ok(report)
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn extract_files(app: AppHandle, state: State<'_, AppState>, paths: Vec<String>, dest: Option<String>, smart: bool, folder: Option<bool>) -> u32 {
    let into = match (folder, smart) {
        (Some(true), _) => extras::Into::Folder,
        (_, true) => extras::Into::Smart,
        _ => extras::Into::Here,
    };
    jobs::spawn(&app, &state.jobs, move |ctx| extras::extract_many(&paths, dest.as_deref().map(Path::new), into, &ctx.progress))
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
        let mut g = o.lock();
        let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
        extras::scan(a, &ctx.progress)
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
    let mut g = o.lock();
    let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
    Ok(extras::extract_to_temp(a, &paths, "out")?.into_iter().map(|p| p.to_string_lossy().into_owned()).collect())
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
    let mut g = o.lock();
    let saved = extras::saved_passwords();
    let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
    for pw in saved {
        if extras::password_works(a, &pw) {
            let out = describe(id, a);
            g.password = Some(pw);
            return Ok(Some(out));
        }
    }
    let _ = a.set_password(None);
    Ok(None)
}

#[tauri::command(rename_all = "camelCase")]
async fn smart_destination(state: State<'_, AppState>, id: u32, parent: String) -> CmdResult<String> {
    let o = get(&state, id)?;
    let g = o.lock();
    let a = g.archive.as_ref().ok_or(Error::Other("busy".into()))?;
    Ok(a.smart_destination(Path::new(&parent)).to_string_lossy().into_owned())
}

#[tauri::command(rename_all = "camelCase")]
fn test_archive(app: AppHandle, state: State<'_, AppState>, id: u32) -> CmdResult<u32> {
    let o = get(&state, id)?;
    Ok(jobs::spawn(&app, &state.jobs, move |ctx| {
        let mut g = o.lock();
        let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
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
        let mut g = o.lock();
        let password = password.or_else(|| g.password.clone());
        let path = g.path.clone();
        // Close our handles on the file so it can be replaced.
        g.archive = None;
        let opts = EditOptions { password: password.clone(), level: s.default_level, zip_method: s.default_zip_method, threads: s.threads, smart_store: s.smart_store };
        let result = azcore::edit(&path, &ops, &opts, &ctx.progress);
        let reopened = open_with_password(&path, password.as_deref());
        match (result, reopened) {
            (Ok(()), Ok(a)) => {
                let out = describe(id, &a);
                g.archive = Some(a);
                g.password = password;
                Ok(out)
            }
            (Err(e), Ok(a)) => {
                g.archive = Some(a);
                Err(e)
            }
            (_, Err(e)) => Err(e),
        }
    }))
}

#[tauri::command(rename_all = "camelCase")]
fn convert_archive(app: AppHandle, state: State<'_, AppState>, id: u32, options: CreateOptions) -> CmdResult<u32> {
    let o = get(&state, id)?;
    let (path, password) = {
        let g = o.lock();
        (g.path.clone(), g.password.clone())
    };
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
    let mut g = o.lock();
    let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
    let e = a.entries().iter().find(|e| e.index == index).cloned().ok_or(Error::Other("no such entry".into()))?;
    let data = a.read_entry(index, preview::limit_for(&e.path))?;
    Ok(preview::build(e.name(), e.size, data))
}

/// Extracts one entry to a private temp folder and opens it with its app.
#[tauri::command(rename_all = "camelCase")]
async fn open_entry(app: AppHandle, state: State<'_, AppState>, id: u32, index: usize) -> CmdResult<()> {
    let o = get(&state, id)?;
    let mut g = o.lock();
    let a = g.archive.as_mut().ok_or(Error::Other("busy".into()))?;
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
    let (old_lang, old_format) = {
        let s = state.settings.lock();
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

#[tauri::command(rename_all = "camelCase")]
fn startup_request(state: State<'_, AppState>) -> StartupRequest {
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
    shell::set(context_menu, &associations, &prefs)
}

#[tauri::command(rename_all = "camelCase")]
fn make_default_app(state: State<'_, AppState>) -> Result<shell::MakeDefault, String> {
    let prefs = state.settings.lock().clone();
    shell::make_default(&prefs)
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
fn on_second_instance(app: &AppHandle, argv: Vec<String>, cwd: String) {
    let req = startup::parse(&argv, Some(Path::new(&cwd)));
    if req.action == startup::Action::None {
        focus(app);
        return;
    }
    let state = app.state::<AppState>();
    {
        let mut s = state.startup.lock();
        if !s.1 {
            // The UI hasn't asked yet: it will get everything at once.
            startup::merge(&mut s.0, req);
            return;
        }
    }
    let first = {
        let mut p = state.pending.lock();
        let first = p.is_none();
        match p.as_mut() {
            Some(cur) => startup::merge(cur, req),
            None => *p = Some(req),
        }
        first
    };
    if first {
        let app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(900));
            let state = app.state::<AppState>();
            if let Some(req) = state.pending.lock().take() {
                let _ = app.emit("app://open", req);
            }
            focus(&app);
        });
    }
}

fn focus(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

pub fn run() {
    azcore::util::init();
    let args: Vec<String> = std::env::args().collect();
    // Installer hooks
    if args.iter().any(|a| a == "--register") {
        // First install: the menu and every archive format but disc images.
        // An update keeps what the user chose and only refreshes the paths
        // (the program may have moved) and the menu extension.
        let prefs = settings::load();
        let st = shell::status();
        let _ = if settings::fresh_install() || (!st.context_menu && st.associations.is_empty() && !prefs.setup_done) {
            shell::set(true, &shell::DEFAULT_SET, &prefs)
        } else {
            shell::set(st.context_menu, &st.associations, &prefs)
        };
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
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(AppState {
            archives: Mutex::new(HashMap::new()),
            next_archive: AtomicU32::new(0),
            jobs: Arc::new(Jobs::default()),
            startup: Mutex::new((startup, false)),
            pending: Mutex::new(None),
            settings: Mutex::new(settings::load()),
            mica: Mutex::new(false),
            whats_new: Mutex::new(whats_new),
        })
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                #[cfg(windows)]
                {
                    // Mica on Windows 11; Windows 10 keeps an opaque window.
                    let ok = window_vibrancy::apply_mica(&window, None).is_ok();
                    *app.state::<AppState>().mica.lock() = ok;
                }
                #[cfg(target_os = "macos")]
                {
                    let ok = window_vibrancy::apply_vibrancy(&window, window_vibrancy::NSVisualEffectMaterial::Sidebar, None, None).is_ok();
                    *app.state::<AppState>().mica.lock() = ok;
                }
                let _ = window.show();
            }
            updates::start(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(e) = event {
                match e {
                    tauri::DragDropEvent::Enter { paths, .. } => {
                        let _ = window.emit("app://drag-enter", json!({ "paths": paths }));
                    }
                    tauri::DragDropEvent::Leave => {
                        let _ = window.emit("app://drag-leave", json!({}));
                    }
                    tauri::DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit("app://drop", json!({ "paths": paths }));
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
            updates::whats_new,
            updates::whats_new_seen,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Astra Zip");
}
