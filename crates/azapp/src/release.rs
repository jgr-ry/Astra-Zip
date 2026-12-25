//! The latest release of a GitHub repository as an update for this program:
//! which version it is, which file installs it, and a download that is only
//! accepted when its size and SHA-256 are the ones GitHub gives for it.
//!
//! No keys and nothing to set up: publishing a version is making a release
//! with a `v<version>` tag and its installer attached. What is trusted is the
//! repository: only https, only files of its own releases, never a draft or a
//! pre-release. This file is the same in JG Reboots, Astra Zip and Astra Video
//! Editor.

use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// How the installers kept on disk are named, after the version.
const INSTALLER: &str = "-setup.exe";

/// An installer larger than this is not ours.
const MAX_SIZE: u64 = 500 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Release {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    size: u64,
    /// "uploaded" once it is all there.
    #[serde(default)]
    state: String,
    /// `sha256:<hex>`, worked out by GitHub.
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

/// A newer version and the file that installs it.
#[derive(Debug, Clone)]
pub struct Update {
    pub version: Version,
    pub notes: Option<String>,
    pub date: Option<String>,
    asset: Asset,
}

/// The version a tag names, however it was typed by hand: `v0.7.0`, `0.7` or `App v0.7.0`.
fn tag_version(tag: &str) -> Option<Version> {
    let from = tag.find(|c: char| c.is_ascii_digit())?;
    let text = tag[from..].split_whitespace().next()?;
    if let Ok(v) = Version::parse(text) {
        return Some(v);
    }
    // "0.7" or "1": the missing parts are zeros.
    let dots = text.matches('.').count();
    if dots < 2 && text.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return Version::parse(&format!("{text}{}", ".0".repeat(2 - dots))).ok();
    }
    None
}

/// The Windows x64 installer among a release's files.
fn pick<'a>(assets: &'a [Asset], repo: &str) -> Option<&'a Asset> {
    let from = format!("https://github.com/{repo}/releases/download/").to_ascii_lowercase();
    assets.iter().find(|a| {
        let name = a.name.to_ascii_lowercase();
        let other_cpu = ["arm64", "aarch64", "i686", "x86-setup"].iter().any(|c| name.contains(c));
        name.ends_with(".exe")
            && name.contains("setup")
            && !other_cpu
            && a.state == "uploaded"
            && (1..=MAX_SIZE).contains(&a.size)
            && a.browser_download_url.to_ascii_lowercase().starts_with(&from)
    })
}

/// The release as an update for `current`: `None` when it is not newer.
pub fn newer(release: Release, repo: &str, current: &str, lang: &str) -> Result<Option<Update>, &'static str> {
    let current = Version::parse(current).map_err(|_| "server")?;
    let version = tag_version(&release.tag_name).ok_or("server")?;
    if version <= current {
        return Ok(None);
    }
    let asset = pick(&release.assets, repo).ok_or("noBuild")?.clone();
    Ok(Some(Update { version, notes: release.body.as_deref().and_then(|b| notes_for(b, lang)), date: release.published_at, asset }))
}

/// The release's notes as plain text: Spanish under "## Novedades", English under
/// "## What's new", nothing from the `---` on. Notes in any other shape are shown whole.
fn notes_for(body: &str, lang: &str) -> Option<String> {
    let body = body.replace("\r\n", "\n");
    let body = body.split("\n---").next().unwrap_or_default();
    let part = match (body.find("## Novedades"), body.find("## What's new")) {
        (Some(es), Some(en)) => {
            let first = if lang == "es" { es } else { en };
            let end = [es, en].into_iter().filter(|p| *p > first).min().unwrap_or(body.len());
            body[first..end].split_once('\n').map_or("", |(_, rest)| rest)
        }
        _ => body,
    };
    let lines: Vec<&str> = part.lines().map(|l| l.trim_start_matches('#').trim()).map(|l| l.strip_prefix("- ").unwrap_or(l)).filter(|l| !l.is_empty()).collect();
    let text = lines.join("\n").replace("**", "").replace('`', "");
    (!text.is_empty()).then_some(text)
}

fn agent(name: &str) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(20 * 60)))
        .user_agent(name)
        .build()
        .into()
}

/// Asks GitHub for the latest release. Blocking.
pub fn latest(repo: &str, user_agent: &str) -> Result<Release, &'static str> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let mut answer = agent(user_agent).get(&url).header("Accept", "application/vnd.github+json").call().map_err(|e| match e {
        // Nothing published yet (or a repository that isn't public).
        ureq::Error::StatusCode(404) => "noRelease",
        // 403 and 429 are GitHub's hourly limit for this connection.
        ureq::Error::StatusCode(_) => "server",
        _ => "network",
    })?;
    let body = answer.body_mut().read_to_string().map_err(|_| "network")?;
    serde_json::from_str(&body).map_err(|_| "server")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a file of this size and SHA-256 is the one GitHub has. A file GitHub
/// gives no digest for is refused: its size alone proves nothing.
fn matches(asset: &Asset, size: u64, sha256: &str) -> bool {
    let digest = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    size == asset.size && digest.is_some_and(|d| d.eq_ignore_ascii_case(sha256))
}

/// The file on disk is the one GitHub has.
pub fn still_good(update: &Update, path: &Path) -> bool {
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).is_ok_and(|size| matches(&update.asset, size, &hex(&hash.finalize())))
}

/// Where a version's installer is kept: our own name for it, never the one the
/// release gives.
fn installer(version: &Version, dir: &Path) -> PathBuf {
    dir.join(format!("{version}{INSTALLER}"))
}

/// This update's installer when it is already in `dir`, whole: downloaded
/// before, perhaps the last time the app was open.
pub fn kept(update: &Update, dir: &Path) -> Option<PathBuf> {
    let path = installer(&update.version, dir);
    still_good(update, &path).then_some(path)
}

/// Empties `dir` of what is no longer any use: installers of `current` or
/// older, and downloads cut short. One waiting to be installed stays.
pub fn sweep(dir: &Path, current: &str) {
    let (Ok(files), Ok(current)) = (std::fs::read_dir(dir), Version::parse(current)) else { return };
    for file in files.flatten() {
        let name = file.file_name();
        let version = name.to_str().and_then(|n| n.strip_suffix(INSTALLER)).and_then(|v| Version::parse(v).ok());
        if version.is_none_or(|v| v <= current) {
            let _ = std::fs::remove_file(file.path());
        }
    }
}

/// The version the app already tried to install by itself. If it is still being
/// offered, that install did not work, or the release carries an installer of
/// another version (easy to do by hand): trying again would close and reopen
/// the app for ever. From then on it only installs when the user says so.
pub fn tried(note: &Path) -> Option<String> {
    std::fs::read_to_string(note).ok()
}

/// Whether the attempt could be noted. Without the note it must not be made.
pub fn note_tried(note: &Path, version: &Version) -> bool {
    std::fs::write(note, version.to_string()).is_ok()
}

/// Whether this copy was put here by the installer (its uninstaller is beside
/// it). A portable copy or a build of one's own never updates by itself: the
/// installer would replace another copy, not this one.
pub fn installed() -> bool {
    cfg!(windows) && std::env::current_exe().is_ok_and(|exe| exe.with_file_name("uninstall.exe").is_file())
}

/// Downloads the installer into `dir` (made if needed) and checks it. Blocking.
pub fn download(update: &Update, dir: &Path, user_agent: &str, progress: impl FnMut(u64, u64)) -> Result<PathBuf, &'static str> {
    std::fs::create_dir_all(dir).map_err(|_| "disk")?;
    let mut answer = agent(user_agent).get(&update.asset.browser_download_url).call().map_err(|e| match e {
        ureq::Error::StatusCode(_) => "server",
        _ => "network",
    })?;
    save(update, dir, answer.body_mut().with_config().limit(MAX_SIZE + 1).reader(), progress)
}

fn save(update: &Update, dir: &Path, mut from: impl Read, mut progress: impl FnMut(u64, u64)) -> Result<PathBuf, &'static str> {
    let path = installer(&update.version, dir);
    let part = dir.join("download.part");
    let result = (|| {
        let mut out = std::fs::File::create(&part).map_err(|_| "disk")?;
        let (mut hash, mut done, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024]);
        loop {
            let n = from.read(&mut buf).map_err(|_| "network")?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > update.asset.size {
                return Err("corrupt");
            }
            hash.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|_| "disk")?;
            progress(done, update.asset.size);
        }
        out.sync_all().map_err(|_| "disk")?;
        drop(out);
        if !matches(&update.asset, done, &hex(&hash.finalize())) {
            return Err("corrupt");
        }
        let _ = std::fs::remove_file(&path);
        std::fs::rename(&part, &path).map_err(|_| "disk")
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPO: &str = "jgr-ry/App";

    fn release(tag: &str, name: &str, url_repo: &str, digest: &str) -> Release {
        serde_json::from_value(serde_json::json!({
            "tag_name": tag, "body": "", "published_at": "2026-12-25T00:00:00Z",
            "assets": [{ "name": name, "size": 4, "state": "uploaded", "digest": digest,
                "browser_download_url": format!("https://github.com/{url_repo}/releases/download/{tag}/{name}") }]
        }))
        .unwrap()
    }

    #[test]
    fn tags() {
        for (tag, v) in [("v1.4.0", "1.4.0"), ("1.4", "1.4.0"), ("App v2", "2.0.0"), ("v1.10.0", "1.10.0")] {
            assert_eq!(tag_version(tag).unwrap().to_string(), v);
        }
        assert!(tag_version("latest").is_none());
    }

    #[test]
    fn only_newer_versions_with_our_installer() {
        let r = |tag, name, repo| newer(release(tag, name, repo, "sha256:00"), REPO, "1.9.0", "es").map(|u| u.map(|u| u.version.to_string()));
        assert_eq!(r("v1.10.0", "App_1.10.0_x64-setup.exe", REPO), Ok(Some("1.10.0".into())));
        assert_eq!(r("v1.9.0", "App_1.9.0_x64-setup.exe", REPO), Ok(None));
        assert_eq!(r("v1.8.0", "App_1.8.0_x64-setup.exe", REPO), Ok(None));
        assert_eq!(r("v2.0.0", "app.exe", REPO), Err("noBuild"));
        assert_eq!(r("v2.0.0", "App_2.0.0_arm64-setup.exe", REPO), Err("noBuild"));
        assert_eq!(r("v2.0.0", "App_2.0.0_x64-setup.exe", "someone/App"), Err("noBuild"));
    }

    #[test]
    fn notes_follow_the_language() {
        let body = "## Novedades\r\n\r\n- Uno\r\n- **Dos**\r\n\r\n## What's new\r\n\r\n- One\r\n\r\n---\r\nInstall it so";
        assert_eq!(notes_for(body, "es").as_deref(), Some("Uno\nDos"));
        assert_eq!(notes_for(body, "en").as_deref(), Some("One"));
        assert_eq!(notes_for(body, "de").as_deref(), Some("One"));
        assert_eq!(notes_for("A mano", "es").as_deref(), Some("A mano"));
        assert_eq!(notes_for(" \n", "es"), None);
    }

    #[test]
    fn a_download_must_be_the_file_github_lists() {
        let dir = tempfile::tempdir().unwrap();
        let update = |digest: &str| newer(release("v2.0.0", "App_x64-setup.exe", REPO, digest), REPO, "1.0.0", "es").unwrap().unwrap();
        let good = update(&format!("sha256:{}", hex(&Sha256::digest(b"data"))));
        let path = save(&good, dir.path(), &b"data"[..], |_, _| {}).unwrap();
        assert!(still_good(&good, &path));
        std::fs::write(&path, b"dat4").unwrap();
        assert!(!still_good(&good, &path));
        assert_eq!(save(&good, dir.path(), &b"evil"[..], |_, _| {}), Err("corrupt"));
        assert_eq!(save(&good, dir.path(), &b"dat"[..], |_, _| {}), Err("corrupt"));
        assert_eq!(save(&good, dir.path(), &b"data and more"[..], |_, _| {}), Err("corrupt"));
        assert_eq!(save(&update("md5:x"), dir.path(), &b"data"[..], |_, _| {}), Err("corrupt"));
        assert!(!dir.path().join("download.part").exists());
    }

    #[test]
    fn an_installer_waits_between_launches_and_old_ones_go() {
        let dir = tempfile::tempdir().unwrap();
        let update = newer(release("v2.0.0", "App_x64-setup.exe", REPO, &format!("sha256:{}", hex(&Sha256::digest(b"data")))), REPO, "1.0.0", "es").unwrap().unwrap();
        assert!(kept(&update, dir.path()).is_none());
        let path = save(&update, dir.path(), &b"data"[..], |_, _| {}).unwrap();
        for old in ["1.0.0-setup.exe", "0.9.0-setup.exe", "download.part"] {
            std::fs::write(dir.path().join(old), b"x").unwrap();
        }
        sweep(dir.path(), "1.0.0");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(kept(&update, dir.path()), Some(path.clone()));
        // Once installed it goes too.
        sweep(dir.path(), "2.0.0");
        assert!(!path.exists());
    }

    #[test]
    fn an_attempt_is_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let note = dir.path().join("tried");
        assert_eq!(tried(&note), None);
        assert!(note_tried(&note, &Version::new(2, 0, 0)));
        assert_eq!(tried(&note).as_deref(), Some("2.0.0"));
        assert!(!note_tried(&dir.path().join("missing/tried"), &Version::new(2, 0, 0)));
    }

    /// Against the real thing (ASTRA's public releases): `cargo test -- --ignored real_release`
    #[test]
    #[ignore]
    fn real_release() {
        let repo = "jgr-ry/Astra";
        let update = newer(latest(repo, "JG-tests").unwrap(), repo, "0.0.1", "es").unwrap().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = download(&update, dir.path(), "JG-tests", |_, _| {}).unwrap();
        assert!(still_good(&update, &path));
    }
}
