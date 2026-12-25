//! Updates, the way ASTRA does them: Astra Zip asks GitHub which is the latest
//! release of its own repository, downloads that release's installer in the
//! background, checks it (`release.rs`) and hands over to it at the first quiet
//! moment (`quiet.rs`) or when the user says so. Astra Zip exits, the installer
//! reopens it on the new version and it shows what's new.

use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    quiet,
    release::{self, Update},
    settings, AppState,
};

const REPO: &str = "jgr-ry/Astra-Zip";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("Astra-Zip/", env!("CARGO_PKG_VERSION"));

/// Windows (the installer replaces the app). Elsewhere, the package manager.
fn self_updating() -> bool {
    cfg!(windows)
}

/// Only the installed copy updates by itself.
fn automatic() -> bool {
    release::installed()
}

fn folder() -> PathBuf {
    settings::dir().join("updates")
}

fn tried_note() -> PathBuf {
    settings::dir().join("update-tried.txt")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    pub supported: bool,
    /// Whether this copy can install its updates by itself.
    pub automatic: bool,
}

#[tauri::command]
pub fn update_info() -> UpdatesInfo {
    UpdatesInfo { current: CURRENT, supported: self_updating(), automatic: automatic() }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

static FOUND: Mutex<Option<Update>> = Mutex::new(None);
/// Downloaded and checked, waiting for a quiet moment.
static READY: Mutex<Option<(Update, PathBuf)>> = Mutex::new(None);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static INSTALLING: AtomicBool = AtomicBool::new(false);
/// The window has something the user would lose if the app restarted now. Until
/// it says otherwise, it has.
static HOLD: AtomicBool = AtomicBool::new(true);

struct Installing;
impl Installing {
    fn begin() -> Self {
        INSTALLING.store(true, Ordering::Relaxed);
        Installing
    }
}
impl Drop for Installing {
    fn drop(&mut self) {
        INSTALLING.store(false, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Progress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
}

async fn check(app: &AppHandle) -> Result<Option<Available>, String> {
    if !self_updating() {
        return Err("unsupported".into());
    }
    let lang = crate::i18n::resolve(&app.state::<AppState>().settings.lock().language);
    let found = tauri::async_runtime::spawn_blocking(move || release::newer(release::latest(REPO, USER_AGENT)?, REPO, CURRENT, lang)).await.map_err(|_| "server".to_string())??;
    let available = found.as_ref().map(|u| Available { version: u.version.to_string(), notes: u.notes.clone(), date: u.date.clone() });
    *FOUND.lock() = found;
    Ok(available)
}

/// The installer closes the app at once: a running extraction or edit would be
/// cut off and leave half-written files behind.
fn working(app: &AppHandle) -> bool {
    app.state::<AppState>().jobs.any_running()
}

/// Whether to install by itself right now: nobody is using the PC, and nothing
/// is running or open in the app, in its window or in the small ones.
fn quiet_moment(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    let open = !state.archives.lock().is_empty() || !state.minis.lock().is_empty() || state.opening.load(Ordering::Acquire) > 0;
    !HOLD.load(Ordering::Relaxed) && !open && !working(app) && app.get_webview_window("main").is_some() && quiet::now()
}

/// The window says whether restarting the app now would lose something.
#[tauri::command]
pub fn update_hold(hold: bool) {
    HOLD.store(hold, Ordering::Relaxed);
}

/// Settings › Updates › "Buscar actualizaciones".
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    let _busy = BUSY.lock().await;
    check(&app).await
}

/// Installs the version found, downloading it first if it isn't already here.
/// Progress goes out as `app://update-progress`. Only comes back when it could not.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    // The background download may have it half way: waiting is quicker than failing.
    let _busy = BUSY.lock().await;
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    if working(&app) {
        return Err("jobsRunning".into());
    }
    let update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    let _installing = Installing::begin();
    tauri::async_runtime::spawn_blocking(move || {
        let path = match release::kept(&update, &folder()) {
            Some(path) => path,
            None => {
                let mut told: Option<std::time::Instant> = None;
                release::download(&update, &folder(), USER_AGENT, |done, total| {
                    if done >= total || told.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
                        told = Some(std::time::Instant::now());
                        let _ = app.emit("app://update-progress", Progress::Downloading { done, total: Some(total) });
                    }
                })?
            }
        };
        hand_over(&app, &update, &path)
    })
    .await
    .map_err(|_| "install".to_string())?
    .map_err(str::to_string)
}

/// Checks the installer once more, starts it and leaves. It shows only a
/// progress bar, installs over this copy and opens the app again. Blocking.
fn hand_over(app: &AppHandle, update: &Update, installer: &Path) -> Result<(), &'static str> {
    // The download takes a while: something may have started meanwhile.
    if working(app) {
        return Err("jobsRunning");
    }
    let _ = app.emit("app://update-progress", Progress::Installing);
    if !release::still_good(update, installer) {
        return Err("corrupt");
    }
    std::process::Command::new(installer).args(["/P", "/UPDATE", "/R"]).current_dir(std::env::temp_dir()).spawn().map_err(|_| "install")?;
    app.exit(0);
    Ok(())
}

/// First look after start, and how often after that while the app is open.
const FIRST_LOOK: Duration = Duration::from_secs(45);
const EVERY: Duration = Duration::from_secs(6 * 3600);

/// When the user wants it (Settings › Updates, on by default): a quiet look a
/// little after start and every 6 hours (wall clock, so a PC that slept looks
/// when it wakes). A new version is announced once and, with "install by
/// itself" (on by default), downloaded and installed at the first quiet moment.
pub fn start(app: &AppHandle) {
    std::thread::spawn(|| {
        release::sweep(&folder(), CURRENT);
        // Where 0.3.2 and earlier kept it.
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("astra-zip-update"));
    });
    if !self_updating() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_LOOK).await;
        let mut last: Option<SystemTime> = None;
        let mut told: Option<String> = None;
        loop {
            let (checking, auto) = {
                let state = app.state::<AppState>();
                let s = state.settings.lock();
                (s.check_updates, s.check_updates && s.auto_update && automatic())
            };
            if auto && READY.lock().is_some() && quiet_moment(&app) {
                install_by_itself(&app).await;
            }
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= EVERY));
            if due && checking {
                if let Ok(_busy) = BUSY.try_lock() {
                    last = look(&app, auto, &mut told).await.then(SystemTime::now);
                }
            }
            // Short naps: the wall clock decides, so sleep is counted; a version
            // waiting to be installed looks for its moment every minute.
            let nap = if READY.lock().is_some() { 60 } else { 10 * 60 };
            tokio::time::sleep(Duration::from_secs(nap)).await;
        }
    });
}

async fn install_by_itself(app: &AppHandle) {
    let Ok(_busy) = BUSY.try_lock() else { return };
    let Some((update, path)) = READY.lock().take() else { return };
    let _installing = Installing::begin();
    // Without a note of the attempt it could repeat for ever.
    if !release::note_tried(&tried_note(), &update.version) {
        return;
    }
    // On success the app is leaving; a failure leaves the version for Settings.
    let app = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || hand_over(&app, &update, &path)).await;
}

/// One look by itself. `false` when it does not count (no connection yet, a
/// download cut short): the next nap tries again, not six hours from now.
async fn look(app: &AppHandle, auto: bool, told: &mut Option<String>) -> bool {
    let found = match check(app).await {
        Ok(Some(found)) => found,
        Ok(None) => return true,
        Err(e) => return e != "network",
    };
    let auto = auto && release::tried(&tried_note()).as_deref() != Some(found.version.as_str());
    if told.as_deref() != Some(found.version.as_str()) {
        let c = crate::i18n::Catalog::new(crate::i18n::resolve(&app.state::<AppState>().settings.lock().language));
        let text = if auto { "updates.noticeAuto" } else { "updates.noticeText" };
        let _ = app.emit(
            "app://update-available",
            json!({
                "version": found.version,
                "notes": found.notes,
                "date": found.date,
                "auto": auto,
                "title": c.t("updates.noticeTitle", &[]),
                "text": c.t(text, &[("version", &found.version)]),
            }),
        );
        *told = Some(found.version.clone());
    }
    let have = READY.lock().as_ref().is_some_and(|(u, _)| u.version.to_string() == found.version);
    let update = FOUND.lock().clone();
    let (true, Some(update)) = (auto && !have, update) else { return true };
    let downloaded = tauri::async_runtime::spawn_blocking(move || {
        let path = match release::kept(&update, &folder()) {
            Some(path) => path,
            None => release::download(&update, &folder(), USER_AGENT, |_, _| {})?,
        };
        Ok::<_, &'static str>((update, path))
    })
    .await
    .unwrap_or(Err("disk"));
    match downloaded {
        Ok(ready) => {
            *READY.lock() = Some(ready);
            true
        }
        Err(e) => e != "network",
    }
}

// ── What's new ──────────────────────────────────────────────────────────

#[derive(Serialize, Deserialize)]
struct Seen {
    seen: String,
}

fn seen_file() -> std::path::PathBuf {
    crate::settings::dir().join("version.json")
}

fn mark_seen() {
    if let Ok(b) = serde_json::to_vec(&Seen { seen: CURRENT.into() }) {
        let _ = std::fs::write(seen_file(), b);
    }
}

/// Called at start. A fresh install has nothing to announce (its version is
/// the one seen); an update has, until the user closes "what's new".
pub fn init_whats_new(fresh_install: bool) -> Option<String> {
    let seen = std::fs::read(seen_file()).ok().and_then(|b| serde_json::from_slice::<Seen>(&b).ok()).map(|s| s.seen);
    match seen {
        Some(v) if v == CURRENT => None,
        Some(_) if !fresh_install => Some(CURRENT.to_string()),
        _ => {
            mark_seen();
            None
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WhatsNew {
    version: String,
    items: Vec<String>,
}

/// The news of this version, in the app's language, if not seen yet.
#[tauri::command]
pub fn whats_new(state: tauri::State<'_, AppState>) -> Option<WhatsNew> {
    let pending = state.whats_new.lock().clone()?;
    let lang = crate::i18n::resolve(&state.settings.lock().language);
    let id = format!("v{}", pending.replace(|c: char| !c.is_ascii_alphanumeric(), "_"));
    let items = crate::i18n::Catalog::new(lang).list(&format!("whatsNew.{id}"));
    (!items.is_empty()).then_some(WhatsNew { version: pending, items })
}

#[tauri::command]
pub fn whats_new_seen(state: tauri::State<'_, AppState>) {
    if state.whats_new.lock().take().is_some() {
        mark_seen();
    }
}
