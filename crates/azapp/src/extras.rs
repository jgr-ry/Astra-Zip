//! WinRAR's extra tools: antivirus scan, saved passwords, opening archives
//! inside archives, dragging out, batch extraction, reports.

use std::path::{Path, PathBuf};

use azcore::{Archive, Error, ExtractOptions, Overwrite, Progress};
use serde::Serialize;

/// Deletes what earlier runs left in the temp area (files opened from an
/// archive, dragged out, nested archives) once it is a day old: by then
/// whatever app opened them, or the drop that copied them, is long done.
pub fn sweep_temp() {
    let root = std::env::temp_dir().join("AstraZip");
    let Ok(dir) = std::fs::read_dir(&root) else { return };
    let day = std::time::Duration::from_secs(24 * 3600);
    for e in dir.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > day);
        if !old {
            continue;
        }
        let p = e.path();
        let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
    }
}

/// Folder for files extracted only to be opened, dragged or scanned.
pub fn temp_area(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join("AstraZip").join(format!("{tag}-{stamp}"))
}

/// Extracts some entries (by archive path) to a fresh temp folder, keeping
/// their names at the top: returns the paths created.
pub fn extract_to_temp(a: &mut Archive, paths: &[String], tag: &str) -> Result<Vec<PathBuf>, Error> {
    extract_into(a, paths, &temp_area(tag), &Progress::new())
}

/// Extracts some entries into `dest`, each by its own name at the top.
pub fn extract_into(a: &mut Archive, paths: &[String], dest: &Path, progress: &Progress) -> Result<Vec<PathBuf>, Error> {
    let dest = dest.to_path_buf();
    let mut out = Vec::new();
    for p in paths {
        let base = p.rsplit_once('/').map(|(b, _)| b.to_string());
        let opts = ExtractOptions { dest: dest.clone(), selection: vec![p.clone()], base, overwrite: Overwrite::Rename, ..Default::default() };
        a.extract(&opts, None, progress)?;
        progress.reset_done();
        let name = p.rsplit('/').next().unwrap_or(p);
        if let Ok(Some(path)) = azcore::paths::safe_join(&dest, name) {
            out.push(path);
        }
    }
    Ok(out)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    /// Microsoft Defender's command-line scanner was found and ran.
    pub available: bool,
    pub clean: bool,
    pub threats: Vec<String>,
    pub files: u64,
}

/// Extracts everything to a temp folder and scans it with Microsoft
/// Defender (what WinRAR's "Scan for viruses" does with your antivirus).
pub fn scan(a: &mut Archive, progress: &Progress) -> Result<ScanReport, Error> {
    let Some(scanner) = defender() else {
        return Ok(ScanReport { available: false, clean: false, threats: Vec::new(), files: 0 });
    };
    let dest = temp_area("scan");
    // The extracted copy goes away whatever happens (error, cancel, threats).
    struct Cleanup(PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _cleanup = Cleanup(dest.clone());
    progress.set_phase("extract");
    let opts = ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Rename, keep_broken: true, ..Default::default() };
    let rep = a.extract(&opts, None, progress)?;
    progress.set_phase("scan");
    progress.set_current("Microsoft Defender");
    let out = std::process::Command::new(scanner)
        .args(["-Scan", "-ScanType", "3", "-DisableRemediation", "-File"])
        .arg(&dest)
        .output()
        .map_err(|e| Error::Other(format!("Microsoft Defender: {e}")))?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    // Exit code 2 = threats found; their names follow "Threat".
    let threats: Vec<String> = text.lines().filter(|l| l.trim_start().starts_with("Threat")).map(|l| l.trim().to_string()).collect();
    let clean = out.status.code() == Some(0);
    Ok(ScanReport { available: true, clean, threats, files: rep.files })
}

fn defender() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let pf = std::env::var_os("ProgramFiles").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Program Files"));
    let classic = pf.join("Windows Defender").join("MpCmdRun.exe");
    if classic.exists() {
        return Some(classic);
    }
    // Newer platform versions live under ProgramData\Microsoft\Windows Defender\Platform\<version>.
    let pd = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let platform = pd.join(r"Microsoft\Windows Defender\Platform");
    let mut versions: Vec<PathBuf> = std::fs::read_dir(platform).ok()?.flatten().map(|e| e.path().join("MpCmdRun.exe")).filter(|p| p.exists()).collect();
    versions.sort();
    versions.pop()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchItem {
    pub archive: String,
    pub dest: Option<String>,
    pub files: u64,
    pub error: Option<Error>,
    /// Files that could not be extracted though the rest came out.
    pub warnings: Vec<String>,
}

/// Extracts several archives, each into its own folder ("smart") or all into
/// `dest`. One damaged archive doesn't stop the rest.
/// Where each archive goes: straight into the folder, the smart choice, or a
/// folder named after the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Into {
    Here,
    Smart,
    Folder,
}

pub fn extract_many(
    paths: &[String],
    dest: Option<&Path>,
    into: Into,
    overwrite: Overwrite,
    save_space: bool,
    ask: Option<&azcore::read::AskFn<'_>>,
    progress: &Progress,
) -> Result<Vec<BatchItem>, Error> {
    let mut out = Vec::new();
    for p in paths {
        progress.check()?;
        let path = Path::new(p);
        progress.set_current(p);
        // Encrypted names need the password up front: try the saved ones.
        let opened = match Archive::open(path, None) {
            Err(Error::PasswordRequired) => saved_passwords().into_iter().find_map(|pw| Archive::open(path, Some(&pw)).ok().map(|a| (a, Some(pw)))).ok_or(Error::PasswordRequired),
            other => other.map(|a| (a, None)),
        };
        let item = match opened {
            Ok((mut a, known)) => {
                // Encrypted contents: the password already known, else a saved one that works.
                if known.is_none() && a.entries().iter().any(|e| e.encrypted) {
                    for pw in saved_passwords() {
                        if password_works(&mut a, &pw) {
                            break;
                        }
                    }
                }
                let parent = dest.map(Path::to_path_buf).or_else(|| path.parent().map(Path::to_path_buf)).unwrap_or_default();
                let target = match into {
                    Into::Smart => a.smart_destination(&parent),
                    Into::Folder => parent.join(azcore::paths::archive_stem(path)),
                    Into::Here => parent,
                };
                let opts = ExtractOptions { dest: target.clone(), overwrite, save_space, ..Default::default() };
                match a.extract(&opts, ask, progress) {
                    Ok(r) => BatchItem { archive: p.clone(), dest: Some(target.to_string_lossy().into_owned()), files: r.files, error: None, warnings: r.warnings },
                    Err(Error::Cancelled) => return Err(Error::Cancelled),
                    Err(e) => BatchItem { archive: p.clone(), dest: None, files: 0, error: Some(e), warnings: Vec::new() },
                }
            }
            Err(e) => BatchItem { archive: p.clone(), dest: None, files: 0, error: Some(e), warnings: Vec::new() },
        };
        out.push(item);
        progress.reset_done();
    }
    Ok(out)
}

/// Deletes an archive and all its volumes.
pub fn delete_archive(volumes: &[PathBuf]) -> std::io::Result<()> {
    for p in volumes {
        std::fs::remove_file(p)?;
    }
    Ok(())
}

/// Checks a password by reading the smallest encrypted file.
pub fn password_works(a: &mut Archive, pw: &str) -> bool {
    if a.set_password(Some(pw)).is_err() {
        return false;
    }
    let probe = a.entries().iter().filter(|e| e.encrypted && !e.is_dir && e.size > 0).min_by_key(|e| e.size).map(|e| e.index);
    match probe {
        Some(i) => a.read_entry(i, 64).is_ok(),
        None => true,
    }
}

// ── Saved passwords (Windows Credential Manager) ────────────────────────

#[cfg(windows)]
mod vault {
    const SERVICE: &str = "Astra Zip";
    const USER: &str = "saved-passwords";

    fn entry() -> Option<keyring::Entry> {
        keyring::Entry::new(SERVICE, USER).ok()
    }

    pub fn load() -> Vec<String> {
        entry().and_then(|e| e.get_password().ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn store(list: &[String]) -> Result<(), String> {
        let e = entry().ok_or("Credential Manager unavailable")?;
        if list.is_empty() {
            let _ = e.delete_credential();
            return Ok(());
        }
        e.set_password(&serde_json::to_string(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }

    pub const SUPPORTED: bool = true;
}

#[cfg(not(windows))]
mod vault {
    pub fn load() -> Vec<String> {
        Vec::new()
    }
    pub fn store(_list: &[String]) -> Result<(), String> {
        Err("saved passwords need Windows Credential Manager".into())
    }
    pub const SUPPORTED: bool = false;
}

pub use vault::{load as saved_passwords, store as store_passwords, SUPPORTED as PASSWORDS_SUPPORTED};
