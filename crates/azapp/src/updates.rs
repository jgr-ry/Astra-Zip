//! Updates: Astra Zip asks GitHub which is the latest release of its own
//! repository, downloads that release's installer, checks it (`release.rs`) and
//! hands over to it (Astra Zip exits, the installer reopens it).

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};

use crate::{
    release::{self, Update},
    AppState,
};

const REPO: &str = "jgr-ry/Astra-Zip";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
const USER_AGENT: &str = concat!("Astra-Zip/", env!("CARGO_PKG_VERSION"));

/// Windows (the installer replaces the app). Elsewhere, the package manager.
fn self_updating() -> bool {
    cfg!(windows)
}

fn folder() -> std::path::PathBuf {
    std::env::temp_dir().join("astra-zip-update")
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    pub supported: bool,
}

#[tauri::command]
pub fn update_info() -> UpdatesInfo {
    UpdatesInfo { current: CURRENT, supported: self_updating() }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    version: String,
    notes: Option<String>,
    date: Option<String>,
}

static FOUND: Mutex<Option<Update>> = Mutex::new(None);
static BUSY: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static INSTALLING: AtomicBool = AtomicBool::new(false);

struct Installing;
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

/// Settings › Updates › "Buscar actualizaciones".
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<Option<Available>, String> {
    if INSTALLING.load(Ordering::Relaxed) {
        return Err("busy".into());
    }
    let _busy = BUSY.lock().await;
    check(&app).await
}

/// Downloads the version found, checks it and starts its installer. Progress
/// goes out as `app://update-progress`. Only comes back when it could not.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _busy = BUSY.try_lock().map_err(|_| "busy".to_string())?;
    if working(&app) {
        return Err("jobsRunning".into());
    }
    let update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    INSTALLING.store(true, Ordering::Relaxed);
    let _done = Installing;
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut told: Option<std::time::Instant> = None;
        let path = release::download(&update, &folder(), USER_AGENT, |done, total| {
            if done >= total || told.is_none_or(|t| t.elapsed() >= Duration::from_millis(120)) {
                told = Some(std::time::Instant::now());
                let _ = handle.emit("app://update-progress", Progress::Downloading { done, total: Some(total) });
            }
        })?;
        // The download takes a while: something may have started meanwhile.
        if working(&handle) {
            return Err("jobsRunning");
        }
        let _ = handle.emit("app://update-progress", Progress::Installing);
        if !release::still_good(&update, &path) {
            return Err("corrupt");
        }
        // Only a progress bar, over the installed copy, and it opens the app again.
        std::process::Command::new(&path).args(["/P", "/UPDATE", "/R"]).current_dir(std::env::temp_dir()).spawn().map_err(|_| "install")?;
        handle.exit(0);
        Ok(())
    })
    .await
    .map_err(|_| "install".to_string())?
    .map_err(str::to_string)
}

/// A quiet look a little after start and every 6 hours (wall clock, so a PC
/// that slept looks when it wakes). A new version is announced once.
pub fn start(app: &AppHandle) {
    // The installer of the last update, already used.
    std::thread::spawn(|| std::fs::remove_dir_all(folder()));
    if !self_updating() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(40)).await;
        let mut last: Option<std::time::SystemTime> = None;
        let mut told: Option<String> = None;
        loop {
            let due = last.is_none_or(|t| t.elapsed().map_or(true, |e| e >= Duration::from_secs(6 * 3600)));
            let wanted = app.state::<AppState>().settings.lock().check_updates;
            if due && wanted {
                if let Ok(_busy) = BUSY.try_lock() {
                    match check(&app).await {
                        Ok(found) => {
                            last = Some(std::time::SystemTime::now());
                            if let Some(found) = found {
                                if told.as_deref() != Some(found.version.as_str()) {
                                    let lang = crate::i18n::resolve(&app.state::<AppState>().settings.lock().language);
                                    let c = crate::i18n::Catalog::new(lang);
                                    let _ = app.emit(
                                        "app://update-available",
                                        json!({
                                            "version": found.version,
                                            "notes": found.notes,
                                            "title": c.t("updates.noticeTitle", &[]),
                                            "text": c.t("updates.noticeText", &[("version", &found.version)]),
                                        }),
                                    );
                                    told = Some(found.version.clone());
                                }
                            }
                        }
                        // No connection yet (Wi-Fi coming up): try again soon.
                        Err(e) if e == "network" => last = None,
                        Err(_) => last = Some(std::time::SystemTime::now()),
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(10 * 60)).await;
        }
    });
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
