//! What the app was asked to do when launched: by double-clicking an archive,
//! from the Explorer context menu, or from another app.
//!
//! Command line: `astra-zip [--extract-here|--extract-smart|--extract-folder|--extract-to|--compress|--compress-to] <paths…>`.
//! Plain paths open an archive (or start compressing when they aren't archives).

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    #[default]
    None,
    Open,
    ExtractHere,
    ExtractSmart,
    /// Into a folder named after the archive ("Extract to "Photos\"", as WinRAR).
    ExtractFolder,
    ExtractTo,
    Compress,
    CompressTo,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct StartupRequest {
    pub action: Action,
    pub paths: Vec<String>,
    /// Launched only for this job (from the context menu): the UI may close when done.
    pub standalone: bool,
}

pub fn parse(args: &[String], cwd: Option<&Path>) -> StartupRequest {
    let mut action = Action::None;
    let mut paths = Vec::new();
    for a in args.iter().skip(1) {
        match a.as_str() {
            "--extract-here" => action = Action::ExtractHere,
            "--extract-smart" => action = Action::ExtractSmart,
            "--extract-folder" => action = Action::ExtractFolder,
            "--extract-to" => action = Action::ExtractTo,
            "--compress" => action = Action::Compress,
            "--compress-to" => action = Action::CompressTo,
            "--open" => action = Action::Open,
            s if s.starts_with("--") => {}
            s => {
                let p = PathBuf::from(s);
                let p = match (p.is_absolute(), cwd) {
                    (false, Some(c)) => c.join(p),
                    _ => p,
                };
                paths.push(p.to_string_lossy().into_owned());
            }
        }
    }
    if action == Action::None && !paths.is_empty() {
        let all_archives = paths.iter().all(|p| is_archive(Path::new(p)));
        action = if all_archives { Action::Open } else { Action::Compress };
    }
    let standalone = matches!(action, Action::ExtractHere | Action::ExtractSmart | Action::ExtractFolder | Action::CompressTo);
    StartupRequest { action, paths, standalone }
}

pub fn is_archive(p: &Path) -> bool {
    p.is_file() && azcore::format::detect(p).is_ok()
}

/// Merges requests that arrive together. Selecting 20 files and choosing a
/// context-menu verb launches 20 processes; they must become one job.
pub fn merge(into: &mut StartupRequest, more: StartupRequest) {
    if into.action == Action::None || into.paths.is_empty() {
        *into = more;
        return;
    }
    if into.action == more.action {
        for p in more.paths {
            if !into.paths.contains(&p) {
                into.paths.push(p);
            }
        }
    } else {
        *into = more;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbs() {
        let r = parse(&["x".into(), "--extract-here".into(), "/a/b.zip".into()], None);
        assert_eq!(r.action, Action::ExtractHere);
        assert_eq!(r.paths, vec!["/a/b.zip"]);
        assert!(r.standalone);
        let mut m = parse(&["x".into(), "--compress".into(), "/a".into()], None);
        merge(&mut m, parse(&["x".into(), "--compress".into(), "/b".into()], None));
        assert_eq!(m.paths.len(), 2);
    }
}
