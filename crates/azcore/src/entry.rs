use serde::{Deserialize, Serialize};

use crate::format::Format;

/// One item inside an archive, as the UI and the engine see it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// Position in the archive's own order; stable for the archive's lifetime.
    pub index: usize,
    /// '/'-separated, no leading '/', no trailing '/' (even for directories).
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Compressed size, when the format records it per entry.
    pub packed: Option<u64>,
    /// Unix seconds.
    pub modified: Option<i64>,
    pub crc32: Option<u32>,
    pub method: Option<String>,
    pub encrypted: bool,
    pub is_symlink: bool,
    /// Unix permission bits when the archive carries them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<u32>,
}

impl Entry {
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// Normalises a path from any archive into the form `Entry::path` promises.
pub fn normalize_path(raw: &str) -> String {
    let unified = raw.replace('\\', "/");
    let mut out = String::with_capacity(unified.len());
    for part in unified.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if !out.is_empty() {
            out.push('/');
        }
        out.push_str(part);
    }
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveInfo {
    pub format: Format,
    pub path: String,
    /// Size of the archive on disk (all volumes).
    pub archive_size: u64,
    pub files: u64,
    pub dirs: u64,
    pub unpacked: u64,
    /// Sum of per-entry packed sizes when known, else the archive size.
    pub packed: u64,
    pub encrypted: bool,
    pub encrypted_names: bool,
    pub solid: bool,
    pub volumes: u32,
    pub comment: Option<String>,
    pub methods: Vec<String>,
}

impl ArchiveInfo {
    pub fn from_entries(format: Format, path: &str, archive_size: u64, entries: &[Entry]) -> Self {
        let mut info = ArchiveInfo {
            format,
            path: path.to_string(),
            archive_size,
            files: 0,
            dirs: 0,
            unpacked: 0,
            packed: 0,
            encrypted: false,
            encrypted_names: false,
            solid: false,
            volumes: 1,
            comment: None,
            methods: Vec::new(),
        };
        let mut packed_known = true;
        for e in entries {
            if e.is_dir {
                info.dirs += 1;
                continue;
            }
            info.files += 1;
            info.unpacked += e.size;
            match e.packed {
                Some(p) => info.packed += p,
                None => packed_known = false,
            }
            info.encrypted |= e.encrypted;
            if let Some(m) = &e.method {
                if !info.methods.contains(m) {
                    info.methods.push(m.clone());
                }
            }
        }
        if !packed_known || info.packed == 0 {
            info.packed = archive_size;
        }
        info
    }
}
