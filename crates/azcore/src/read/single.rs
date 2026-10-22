//! A single compressed file (.gz, .xz, .bz2, .zst): one entry, named after
//! the archive (or the name stored in the gzip header).

use std::{
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Arc,
};

use super::{drain, map_read_error, read_limited, tar::decoder, write_file, Ctx, Plan, Reader, TestReport};
use crate::{
    entry::{ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    progress::Progress,
    source::Source,
};

pub struct SingleReader {
    src: Arc<Source>,
    fmt: Format,
    entries: Vec<Entry>,
    path: String,
}

impl SingleReader {
    pub fn open(src: Arc<Source>, path: &Path, fmt: Format) -> Result<Self> {
        let file_name = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
        let mut name = match file_name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem.to_string(),
            _ => format!("{file_name}.out"),
        };
        let mut size = 0;
        let mut modified = None;
        match fmt {
            Format::Gz => {
                let mut d = flate2::read::GzDecoder::new(src.reader());
                let mut probe = [0u8; 1];
                let _ = d.read(&mut probe);
                if let Some(h) = d.header() {
                    if let Some(n) = h.filename().and_then(|n| std::str::from_utf8(n).ok()) {
                        if let Some(clean) = crate::paths::sanitize_component(n.rsplit(['/', '\\']).next().unwrap_or(n)) {
                            name = clean;
                        }
                    }
                    if h.mtime() > 0 {
                        modified = Some(h.mtime() as i64);
                    }
                }
                // ISIZE: the size modulo 4 GiB, in the last four bytes.
                let mut r = src.reader();
                if src.len() >= 18 && r.seek(SeekFrom::End(-4)).is_ok() {
                    let mut b = [0u8; 4];
                    if r.read_exact(&mut b).is_ok() {
                        size = u32::from_le_bytes(b) as u64;
                    }
                }
            }
            Format::Zst => {
                let mut head = [0u8; 18];
                let mut r = src.reader();
                if r.read(&mut head).is_ok() {
                    if let Ok(Some(n)) = zstd::zstd_safe::get_frame_content_size(&head) {
                        size = n;
                    }
                }
            }
            Format::Lz => {
                // A single-member lzip file ends with its data size (8 bytes) and member size (8).
                let mut r = src.reader();
                if src.len() >= 36 && r.seek(SeekFrom::End(-16)).is_ok() {
                    let mut b = [0u8; 16];
                    if r.read_exact(&mut b).is_ok() && u64::from_le_bytes(b[8..16].try_into().unwrap_or_default()) == src.len() {
                        size = u64::from_le_bytes(b[..8].try_into().unwrap_or_default());
                    }
                }
            }
            _ => {}
        }
        let entry = Entry {
            index: 0,
            path: name,
            is_dir: false,
            size,
            packed: Some(src.len()),
            modified,
            crc32: None,
            method: Some(fmt.label().into()),
            encrypted: false,
            is_symlink: false,
            mode: None,
        };
        Ok(SingleReader { src, fmt, entries: vec![entry], path: path.to_string_lossy().into_owned() })
    }
}

impl Reader for SingleReader {
    fn format(&self) -> Format {
        self.fmt
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn info(&self) -> ArchiveInfo {
        ArchiveInfo::from_entries(self.fmt, &self.path, self.src.len(), &self.entries)
    }

    fn set_password(&mut self, _password: Option<String>) -> Result<()> {
        Ok(())
    }

    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
        if let Some(t) = plan.get(0) {
            let mut d = decoder(&self.src, self.fmt, ctx.threads)?;
            write_file(t, &mut d, ctx)?;
        }
        Ok(())
    }

    fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        let mut d = decoder(&self.src, self.fmt, super::threads(0))?;
        let mut report = TestReport::default();
        match drain(&mut d, progress) {
            Ok(n) => {
                report.ok = 1;
                report.bytes = n;
            }
            Err(e) => match map_read_error(e, &self.entries[0].path) {
                Error::Corrupt(m) => report.failed.push(super::TestFailure { path: self.entries[0].path.clone(), error: m }),
                other => return Err(other),
            },
        }
        Ok(report)
    }

    fn read_entry(&mut self, _index: usize, limit: u64) -> Result<Vec<u8>> {
        let mut d = decoder(&self.src, self.fmt, 1)?;
        read_limited(&mut d, limit).map_err(|e| map_read_error(e, &self.entries[0].path))
    }
}
