//! Preferences and recent archives, as small JSON files in the user's
//! config folder (%APPDATA%\AstraZip on Windows).

use std::{fs, path::PathBuf};

use azcore::{Format, Level, Overwrite, ZipMethod};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub accent: String,
    pub default_format: Format,
    pub default_level: Level,
    pub default_zip_method: ZipMethod,
    pub threads: usize,
    pub smart_store: bool,
    pub after_extract: String,
    pub overwrite: Overwrite,
    pub confirm_delete: bool,
    pub show_hidden: bool,
    /// Look for updates at start and every 6 hours.
    pub check_updates: bool,
    /// Download them and install them by itself when nobody is using the PC.
    pub auto_update: bool,
    /// The first-run setup was completed (or skipped).
    pub setup_done: bool,
    /// The Explorer integration the user chose, so installs and updates bring
    /// it back as it was (None = never chosen: the defaults apply).
    pub shell_menu: Option<bool>,
    pub shell_formats: Option<Vec<Format>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "system".into(),
            language: "system".into(),
            accent: "blue".into(),
            default_format: Format::Zip,
            default_level: Level::Normal,
            default_zip_method: ZipMethod::Deflate,
            threads: 0,
            smart_store: true,
            after_extract: "openFolder".into(),
            overwrite: Overwrite::Ask,
            confirm_delete: true,
            show_hidden: true,
            check_updates: true,
            auto_update: true,
            setup_done: false,
            shell_menu: None,
            shell_formats: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recent {
    pub path: String,
    pub opened_at: i64,
    pub size: u64,
    pub format: Format,
}

pub fn dir() -> PathBuf {
    let d = dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("AstraZip");
    let _ = fs::create_dir_all(&d);
    d
}

fn read<T: for<'a> Deserialize<'a> + Default>(name: &str) -> T {
    fs::read(dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write to a temp file and rename, so a crash never leaves half a file.
fn write<T: Serialize>(name: &str, v: &T) {
    let path = dir().join(name);
    let tmp = path.with_extension("tmp");
    if let Ok(bytes) = serde_json::to_vec_pretty(v) {
        if fs::write(&tmp, bytes).is_ok() {
            let _ = fs::rename(&tmp, &path);
        }
    }
}

pub fn load() -> Settings {
    read("settings.json")
}

/// True before the very first start (no settings saved yet).
pub fn fresh_install() -> bool {
    !dir().join("settings.json").exists()
}

pub fn save(s: &Settings) {
    write("settings.json", s);
}

pub fn load_recent() -> Vec<Recent> {
    read::<Vec<Recent>>("recent.json").into_iter().filter(|r| std::path::Path::new(&r.path).exists()).collect()
}

pub fn push_recent(path: &str, size: u64, format: Format) {
    let mut list: Vec<Recent> = read("recent.json");
    list.retain(|r| r.path != path);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    list.insert(0, Recent { path: path.to_string(), opened_at: now, size, format });
    list.truncate(20);
    write("recent.json", &list);
}

pub fn clear_recent() {
    write::<Vec<Recent>>("recent.json", &Vec::new());
}
