//! What the menu shows for a selection: which files count as archives and
//! the names in "Extract to "Photos\"" and "Add to "Photos.zip"". Kept free
//! of Windows calls so it is tested on every system, and in step with the
//! app (`azcore::paths::archive_stem`, `azcore::write::suggested_output`).

use std::path::Path;

/// Extensions the menu offers to extract (the formats Astra Zip opens, minus
/// documents that happen to be ZIPs, like .docx, which people open, not extract).
const ARCHIVE_EXTS: &[&str] = &[
    "zip", "zipx", "7z", "rar", "tar", "gz", "tgz", "xz", "txz", "bz2", "bz", "tbz", "tbz2", "zst", "tzst", "iso", "udf", "cab", "arj", "lzh", "lha", "z", "taz", "lz", "tlz",
    "uue", "uu", "xxe", "jar", "apk", "cbz", "cbr", "cb7",
];

/// The kind of menu a selection gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Every selected item is an archive: open / extract.
    Archives,
    /// Anything else: add to an archive.
    Files,
}

pub fn is_archive_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    // Split sets: "x.7z.001", "x.part1.rar", "x.r00", "x.a01" (ARJ)
    if let Some((head, tail)) = lower.rsplit_once('.') {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if tail.len() == 3 && digits(tail) && head.contains('.') {
            return true;
        }
        if tail.len() == 3 && (tail.starts_with('r') || tail.starts_with('a')) && digits(&tail[1..]) {
            return true;
        }
        return ARCHIVE_EXTS.contains(&tail);
    }
    false
}

pub fn kind(paths: &[&Path], is_dir: impl Fn(&Path) -> bool) -> Kind {
    // Names first: asking the disk (is_dir) can be slow on network drives, and
    // Explorer waits for this menu.
    let all_archives = !paths.is_empty() && paths.iter().all(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(is_archive_name)) && !paths.iter().any(|p| is_dir(p));
    if all_archives {
        Kind::Archives
    } else {
        Kind::Files
    }
}

/// "name.tar.gz" → ("name", ".tar.gz"); like `azcore::paths::split_ext`.
fn split_ext(name: &str) -> (&str, &str) {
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

/// The folder an archive extracts into: "Fotos 2024.part1.rar" → "Fotos 2024".
pub fn archive_stem(name: &str) -> String {
    let mut stem = name.to_string();
    if let Some((head, tail)) = stem.rsplit_once('.') {
        if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) {
            stem = head.to_string();
        }
    }
    let mut s = split_ext(&stem).0.to_string();
    let lower = s.to_ascii_lowercase();
    if let Some(pos) = lower.rfind(".part") {
        if pos + 5 < lower.len() && lower[pos + 5..].bytes().all(|b| b.is_ascii_digit()) {
            s.truncate(pos);
        }
    }
    if s.is_empty() {
        "archive".into()
    } else {
        s
    }
}

/// The archive "Add to …" creates: one item keeps its name (without its
/// extension when it's a file); several take their folder's name.
pub fn add_name(paths: &[&Path], is_dir: impl Fn(&Path) -> bool, ext: &str) -> String {
    let stem = match paths {
        [one] => {
            let name = one.file_name().and_then(|n| n.to_str()).unwrap_or("Archive");
            if is_dir(one) {
                name.to_string()
            } else {
                split_ext(name).0.to_string()
            }
        }
        _ => paths.first().and_then(|p| p.parent()).and_then(|d| d.file_name()).and_then(|n| n.to_str()).unwrap_or("Archive").to_string(),
    };
    format!("{stem}.{ext}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_by_name() {
        for n in ["a.zip", "B.RAR", "x.tar.gz", "x.7z.001", "x.part2.rar", "x.r00", "x.a01", "disc.iso", "old.Z", "setup.cab", "x.lzh", "post.uue"] {
            assert!(is_archive_name(n), "{n}");
        }
        for n in ["report.docx", "photo.jpg", "notes", "track.001"] {
            assert!(!is_archive_name(n), "{n}");
        }
    }

    #[test]
    fn stems_match_the_app() {
        for n in ["Fotos 2024.part1.rar", "x.tar.gz", "x.7z.001", "Proyecto.zip", "a.b.tar.zst", "datos.tar.Z", "old.Z", "noext", "x.part12.rar", "v1.2.zip"] {
            assert_eq!(archive_stem(n), azcore::paths::archive_stem(Path::new(n)), "{n}");
        }
    }

    #[test]
    fn add_names() {
        let file = Path::new("C:/Docs/informe.final.pdf");
        assert_eq!(add_name(&[file], |_| false, "zip"), "informe.final.zip");
        assert_eq!(add_name(&[Path::new("C:/Docs/Fotos")], |_| true, "7z"), "Fotos.7z");
        assert_eq!(add_name(&[Path::new("C:/Docs/a.txt"), Path::new("C:/Docs/b.txt")], |_| false, "zip"), "Docs.zip");
    }

    #[test]
    fn kinds() {
        let zip = Path::new("C:/x/a.zip");
        let txt = Path::new("C:/x/a.txt");
        assert_eq!(kind(&[zip], |_| false), Kind::Archives);
        assert_eq!(kind(&[zip, txt], |_| false), Kind::Files);
        // A folder called "backup.zip" is a folder.
        assert_eq!(kind(&[zip], |_| true), Kind::Files);
    }
}
