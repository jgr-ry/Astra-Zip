//! Turning archive paths into safe disk paths. An archive is untrusted input:
//! nothing it names may land outside the destination folder ("zip slip"),
//! and Windows-illegal names are made legal instead of failing the extraction.

use std::path::{Path, PathBuf};

const WINDOWS_RESERVED: [&str; 30] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    "COM¹", "COM²", "COM³", "LPT¹", "LPT²", "LPT³", "CONIN$", "CONOUT$",
];

/// Makes one path component safe on every OS, or None when it must be dropped.
pub fn sanitize_component(c: &str) -> Option<String> {
    if c.is_empty() || c == "." || c == ".." {
        return None;
    }
    let mut s: String = c
        .chars()
        .map(|ch| match ch {
            '<' | '>' | ':' | '"' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    // Windows silently strips trailing dots and spaces, which would merge names.
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
    if s.is_empty() {
        return Some("_".into());
    }
    // "CON.txt" and "CON .txt" are both the console device on Windows.
    let stem = s.split('.').next().unwrap_or("").trim_end().to_uppercase();
    if WINDOWS_RESERVED.contains(&stem.as_str()) {
        s.insert(0, '_');
    }
    Some(s)
}

/// Joins an archive path under `dest`, refusing anything that climbs out.
/// Returns None for paths that resolve to nothing (e.g. "./").
pub fn safe_join(dest: &Path, archive_path: &str) -> Result<Option<PathBuf>, String> {
    let unified = archive_path.replace('\\', "/");
    let mut parts: Vec<String> = Vec::new();
    for (i, raw) in unified.split('/').enumerate() {
        if raw == ".." {
            if parts.pop().is_none() {
                return Err(archive_path.to_string());
            }
            continue;
        }
        // "C:" drive prefixes and leading "/" make a path absolute: drop them.
        if i == 0 && raw.len() == 2 && raw.ends_with(':') && raw.as_bytes()[0].is_ascii_alphabetic() {
            continue;
        }
        if let Some(c) = sanitize_component(raw) {
            parts.push(c);
        }
    }
    if parts.is_empty() {
        return Ok(None);
    }
    let mut p = dest.to_path_buf();
    for c in parts {
        p.push(c);
    }
    Ok(Some(p))
}

/// "report.pdf" → "report (2).pdf", the first name that does not exist yet.
pub fn unique_path(p: &Path) -> PathBuf {
    if !p.exists() {
        return p.to_path_buf();
    }
    let parent = p.parent().unwrap_or(Path::new(""));
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    let (stem, ext) = split_ext(name);
    for i in 2.. {
        let candidate = parent.join(format!("{stem} ({i}){ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

/// Splits "a.tar.gz" into ("a", ".tar.gz") and "a.txt" into ("a", ".txt").
pub fn split_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    for double in [".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst", ".tar.z", ".tar.lz"] {
        if lower.ends_with(double) && name.len() > double.len() {
            let cut = name.len() - double.len();
            return (&name[..cut], &name[cut..]);
        }
    }
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(i) => (&name[..i], &name[i..]),
    }
}

/// The archive's name without its archive extension(s), for a folder name:
/// "Fotos 2024.part1.rar" → "Fotos 2024", "x.tar.gz" → "x", "x.7z.001" → "x".
pub fn archive_stem(path: &Path) -> String {
    let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("archive");
    let mut stem = name.to_string();
    // volume suffixes
    if let Some((head, tail)) = stem.rsplit_once('.') {
        if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) {
            stem = head.to_string();
        }
    }
    let (s, _) = split_ext(&stem);
    let mut s = s.to_string();
    let lower = s.to_ascii_lowercase();
    if let Some(pos) = lower.rfind(".part") {
        if lower[pos + 5..].bytes().all(|b| b.is_ascii_digit()) && pos + 5 < lower.len() {
            s.truncate(pos);
        }
    }
    if s.is_empty() {
        "archive".into()
    } else {
        s
    }
}

/// The top-level names of a set of archive paths.
pub fn top_levels<'a>(paths: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut tops: Vec<String> = Vec::new();
    for p in paths {
        let top = p.split('/').next().unwrap_or("");
        if !top.is_empty() && !tops.iter().any(|t| t == top) {
            tops.push(top.to_string());
            if tops.len() > 1 {
                break;
            }
        }
    }
    tops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_escape() {
        let d = Path::new("/out");
        assert!(safe_join(d, "../etc/passwd").is_err());
        assert!(safe_join(d, "a/../../x").is_err());
        assert_eq!(safe_join(d, "a/../b").unwrap().unwrap(), Path::new("/out/b"));
        assert_eq!(safe_join(d, "/etc/passwd").unwrap().unwrap(), Path::new("/out/etc/passwd"));
        assert_eq!(safe_join(d, "C:\\Windows\\x.dll").unwrap().unwrap(), Path::new("/out/Windows/x.dll"));
        assert_eq!(safe_join(d, "./").unwrap(), None);
    }

    #[test]
    fn makes_windows_names_legal() {
        assert_eq!(sanitize_component("con.txt").unwrap(), "_con.txt");
        assert_eq!(sanitize_component("CON .txt").unwrap(), "_CON .txt");
        assert_eq!(sanitize_component("conin$").unwrap(), "_conin$");
        assert_eq!(sanitize_component("a:b?.txt").unwrap(), "a_b_.txt");
        assert_eq!(sanitize_component("name. ").unwrap(), "name");
    }

    #[test]
    fn stems() {
        assert_eq!(archive_stem(Path::new("Fotos 2024.part1.rar")), "Fotos 2024");
        assert_eq!(archive_stem(Path::new("x.tar.gz")), "x");
        assert_eq!(archive_stem(Path::new("x.7z.001")), "x");
        assert_eq!(archive_stem(Path::new("my.backup.zip")), "my.backup");
    }
}
