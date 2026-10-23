//! Updates, as in Astra: Astra Zip asks JoseGR's public updates repository
//! whether there is a newer version, downloads it, checks its signature and
//! installs it. Nothing unsigned is ever installed.
//!
//! Tauri's updater plugin does the work: the manifest (`latest.json`) names
//! the installer and its minisign signature, and a package whose signature
//! doesn't match the public key in `updater.json` is refused. The NSIS
//! installer then takes over (Astra Zip exits, the installer reopens it).
//!
//! Until `updater.json` has a key (tools/release/new-update-key.cmd), this
//! build has no update server and Settings says so: nothing is asked.

use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;

#[derive(Deserialize)]
struct Server {
    pubkey: String,
    endpoint: String,
}

fn server() -> Option<Server> {
    let s: Server = serde_json::from_str(include_str!("../updater.json").trim_start_matches('\u{feff}')).ok()?;
    (!s.pubkey.trim().is_empty() && s.endpoint.starts_with("https://")).then_some(s)
}

fn url_host(url: &str) -> Option<&str> {
    url.strip_prefix("https://")?.split('/').next().filter(|h| !h.is_empty())
}

/// Windows (the installer replaces the app). Elsewhere, the package manager.
fn self_updating() -> bool {
    cfg!(windows)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatesInfo {
    pub current: &'static str,
    pub configured: bool,
    pub host: Option<String>,
    pub supported: bool,
}

#[tauri::command]
pub fn update_info() -> UpdatesInfo {
    let s = server();
    UpdatesInfo {
        current: env!("CARGO_PKG_VERSION"),
        configured: s.is_some(),
        host: s.as_ref().and_then(|s| url_host(&s.endpoint)).map(str::to_string),
        supported: self_updating(),
    }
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
    let server = server().ok_or_else(|| "notConfigured".to_string())?;
    if !self_updating() {
        return Err("unsupported".into());
    }
    let endpoint = server.endpoint.parse().map_err(|_| "notConfigured".to_string())?;
    let updater =
        app.updater_builder().pubkey(server.pubkey).endpoints(vec![endpoint]).and_then(|b| b.timeout(Duration::from_secs(30)).build()).map_err(|_| "notConfigured".to_string())?;
    let found = updater.check().await.map_err(|e| check_error(&e).to_string())?;
    let lang = crate::i18n::resolve(&app.state::<AppState>().settings.lock().language);
    let available = found.as_ref().map(|u| Available {
        version: u.version.clone(),
        notes: u.body.as_deref().and_then(|b| localized_notes(b, lang)),
        date: u.raw_json.get("pub_date").and_then(|d| d.as_str()).map(str::to_string),
    });
    *FOUND.lock() = found;
    Ok(available)
}

/// Release notes are published as JSON with every language
/// (`{"es": ["…"], "en": ["…"]}`): this picks the app's, else English, else
/// Spanish, as one line per item. Plain text is shown as it is.
fn localized_notes(body: &str, lang: &str) -> Option<String> {
    let body = body.trim();
    if body.is_empty() {
        return None;
    }
    let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(body) else {
        return Some(body.to_string());
    };
    let pick = [lang, "en", "es"].iter().find_map(|l| map.get(*l)).and_then(|v| v.as_array()).cloned()?;
    let lines: Vec<String> = pick.iter().filter_map(|v| v.as_str()).map(str::to_string).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// No connection, or an answer that isn't a release for this PC.
fn check_error(e: &tauri_plugin_updater::Error) -> &'static str {
    use tauri_plugin_updater::Error as E;
    match e {
        E::Reqwest(r) if r.is_connect() || r.is_timeout() => "network",
        E::Reqwest(r) if r.status().is_some() || r.is_decode() => "server",
        E::Reqwest(_) | E::Network(_) | E::Io(_) => "network",
        E::TargetNotFound(_) | E::TargetsNotFound(_) => "noBuild",
        _ => "server",
    }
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

/// Downloads the version found, checks its signature, installs it and
/// restarts. Progress goes out as `app://update-progress`.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), String> {
    let _busy = BUSY.try_lock().map_err(|_| "busy".to_string())?;
    // The installer closes the app at once: a running extraction or edit
    // would be cut off and leave half-written files behind.
    if app.state::<crate::AppState>().jobs.any_running() {
        return Err("jobsRunning".into());
    }
    let mut update = FOUND.lock().clone().ok_or_else(|| "noUpdate".to_string())?;
    INSTALLING.store(true, Ordering::Relaxed);
    let _done = Installing;
    update.timeout = Some(Duration::from_secs(20 * 60));
    let emit = {
        let app = app.clone();
        move |p: Progress| {
            let _ = app.emit("app://update-progress", p);
        }
    };
    let mut done = 0u64;
    let mut told_at = std::time::Instant::now() - Duration::from_secs(1);
    update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                if total.is_some_and(|t| done >= t) || told_at.elapsed() >= Duration::from_millis(120) {
                    told_at = std::time::Instant::now();
                    emit(Progress::Downloading { done, total });
                }
            },
            || emit(Progress::Installing),
        )
        .await
        .map_err(|e| {
            use tauri_plugin_updater::Error as E;
            match e {
                E::Minisign(_) | E::SignatureUtf8(_) | E::SignedVersionMismatch { .. } => "signature",
                E::Reqwest(_) | E::Network(_) => "network",
                _ => "install",
            }
            .to_string()
        })?;
    app.restart();
}

/// A quiet look a little after start and every 6 hours (wall clock, so a PC
/// that slept looks when it wakes). A new version is announced once.
pub fn start(app: &AppHandle) {
    sweep_old_downloads(app);
    if server().is_none() || !self_updating() {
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

/// The updater leaves each downloaded installer in a temp folder of its own.
fn sweep_old_downloads(app: &AppHandle) {
    let prefix = format!("{}-", app.package_info().name);
    let Ok(dir) = std::fs::read_dir(std::env::temp_dir()) else { return };
    for entry in dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with(&prefix) && name.contains("-updater-") && entry.path().is_dir() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

// ── What's new ──────────────────────────────────────────────────────────

const CURRENT: &str = env!("CARGO_PKG_VERSION");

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_follow_the_language() {
        let body = r#"{"es":["Uno","Dos"],"de":["Eins"]}"#;
        assert_eq!(localized_notes(body, "de").as_deref(), Some("Eins"));
        assert_eq!(localized_notes(body, "fr").as_deref(), Some("Uno\nDos"));
        assert_eq!(localized_notes("Texto", "de").as_deref(), Some("Texto"));
        assert_eq!(localized_notes("  ", "de"), None);
    }

    #[test]
    fn hosts() {
        assert_eq!(url_host("https://raw.githubusercontent.com/jgr-ry/x/main/latest.json"), Some("raw.githubusercontent.com"));
        assert_eq!(url_host("http://example.com/latest.json"), None);
    }

    #[test]
    fn shipped_server_file_reads() {
        let s: Server = serde_json::from_str(include_str!("../updater.json").trim_start_matches('\u{feff}')).unwrap();
        assert!(s.pubkey.is_empty() || s.endpoint.starts_with("https://"));
    }
}
