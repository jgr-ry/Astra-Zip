//! RAR (v4 and v5) through RARLAB's own UnRAR code: extraction only, which is
//! exactly what its licence allows. Volumes (.part1.rar, .r00…) are followed
//! by UnRAR itself.

use std::path::Path;

use super::Reader;
#[allow(unused_imports)]
use crate::error::{Error, Result};

#[cfg(not(feature = "rar"))]
pub fn open(_path: &Path, _password: Option<String>) -> Result<Box<dyn Reader>> {
    Err(Error::Unsupported("RAR support was not built in".into()))
}

#[cfg(feature = "rar")]
pub fn open(path: &Path, password: Option<String>) -> Result<Box<dyn Reader>> {
    Ok(Box::new(imp::RarReader::open(path, password)?))
}

#[cfg(feature = "rar")]
pub fn open_at(path: &Path, index_offset: usize, password: Option<String>) -> Result<Box<dyn Reader>> {
    Ok(Box::new(imp::RarReader::open_at(path, index_offset, password)?))
}

#[cfg(not(feature = "rar"))]
pub fn open_at(_path: &Path, _index_offset: usize, _password: Option<String>) -> Result<Box<dyn Reader>> {
    Err(Error::Unsupported("RAR support was not built in".into()))
}

#[cfg(feature = "rar")]
mod imp {
    use std::{
        fs,
        path::{Path, PathBuf},
    };

    use unrar::{
        error::{Code, UnrarError},
        Archive as UnrarArchive,
    };

    use super::super::{Ctx, Plan, Reader, TestFailure, TestReport};
    use crate::{
        entry::{normalize_path, ArchiveInfo, Entry},
        error::{Error, Result},
        format::Format,
        progress::Progress,
    };

    pub struct RarReader {
        path: PathBuf,
        entries: Vec<Entry>,
        password: Option<String>,
        solid: bool,
        encrypted_names: bool,
        comment: Option<String>,
        volumes: u32,
        archive_size: u64,
        /// Index of the first entry listed (a set opened from a later part).
        index_offset: usize,
        /// File headers UnRAR listed (some may have no usable name).
        headers: usize,
    }

    fn map(e: UnrarError) -> Error {
        match e.code {
            Code::MissingPassword => Error::PasswordRequired,
            Code::BadPassword => Error::WrongPassword,
            Code::BadData => Error::Corrupt("CRC error".into()),
            Code::BadArchive | Code::UnknownFormat => Error::Corrupt(e.to_string()),
            Code::EOpen => Error::Other(format!("could not open a volume of this archive ({e})")),
            _ => Error::Other(e.to_string()),
        }
    }

    fn archive<'a>(path: &'a Path, password: &'a Option<String>) -> UnrarArchive<'a> {
        match password {
            Some(pw) => UnrarArchive::with_password(path, pw.as_bytes()),
            None => UnrarArchive::new(path),
        }
    }

    impl RarReader {
        pub fn open(path: &Path, password: Option<String>) -> Result<Self> {
            let first = UnrarArchive::new(path).as_first_part().filename().to_path_buf();
            Self::open_at(&first, 0, password)
        }

        /// Opens the set from `path` on (an earlier part may be gone);
        /// entries are numbered from `index_offset`.
        pub fn open_at(path: &Path, index_offset: usize, password: Option<String>) -> Result<Self> {
            let mut me = RarReader {
                path: path.to_path_buf(),
                entries: Vec::new(),
                password,
                solid: false,
                encrypted_names: false,
                comment: None,
                volumes: 1,
                archive_size: 0,
                index_offset,
                headers: 0,
            };
            me.list()?;
            Ok(me)
        }

        fn list(&mut self) -> Result<()> {
            let mut comment = Vec::new();
            let mut a = archive(&self.path, &self.password);
            a.set_comments(&mut comment);
            let listing = a.open_for_listing().map_err(map)?;
            self.solid = listing.is_solid();
            self.encrypted_names = listing.has_encrypted_headers();
            let mut entries = Vec::new();
            let mut headers = 0;
            for (i, h) in listing.enumerate() {
                let h = h.map_err(map)?;
                headers = i + 1;
                let i = i + self.index_offset;
                let path = normalize_path(&h.filename.to_string_lossy());
                if path.is_empty() {
                    continue;
                }
                let modified = crate::util::dos_to_unix((h.file_time >> 16) as u16, (h.file_time & 0xFFFF) as u16);
                entries.push(Entry {
                    index: i,
                    path,
                    is_dir: h.is_directory(),
                    size: h.unpacked_size,
                    packed: None,
                    modified,
                    crc32: (!h.is_directory()).then_some(h.file_crc),
                    method: Some(method_name(h.method)),
                    encrypted: h.is_encrypted(),
                    is_symlink: false,
                    mode: None,
                });
            }
            self.entries = entries;
            self.headers = headers;
            self.comment = String::from_utf8(comment).ok().map(|c| c.trim_end_matches('\0').to_string()).filter(|c| !c.trim().is_empty());
            let parts = UnrarArchive::new(&self.path).all_parts();
            let mut volumes = 0;
            let mut size = 0;
            if let Some(pattern) = parts.to_str() {
                for p in glob_like(pattern) {
                    volumes += 1;
                    size += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                }
            }
            self.volumes = volumes.max(1);
            self.archive_size = if size > 0 { size } else { fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0) };
            Ok(())
        }
    }

    /// Expands UnRAR's volume pattern ("x.part?.rar", "x.r??") by listing the folder.
    fn glob_like(pattern: &str) -> Vec<PathBuf> {
        let p = Path::new(pattern);
        let (Some(dir), Some(name)) = (p.parent(), p.file_name().and_then(|n| n.to_str())) else {
            return Vec::new();
        };
        let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
        let mut out: Vec<PathBuf> = rd.flatten().filter(|e| e.file_name().to_str().is_some_and(|n| wildcard(name, n))).map(|e| e.path()).collect();
        out.sort();
        out
    }

    fn wildcard(pat: &str, s: &str) -> bool {
        let (p, s): (Vec<char>, Vec<char>) = (pat.to_lowercase().chars().collect(), s.to_lowercase().chars().collect());
        fn m(p: &[char], s: &[char]) -> bool {
            match (p.first(), s.first()) {
                (None, None) => true,
                (Some('*'), _) => m(&p[1..], s) || (!s.is_empty() && m(p, &s[1..])),
                (Some('?'), Some(_)) => m(&p[1..], &s[1..]),
                (Some(a), Some(b)) if a == b => m(&p[1..], &s[1..]),
                _ => false,
            }
        }
        m(&p, &s)
    }

    fn method_name(m: u32) -> String {
        // UnRAR reports 0x30..0x35 (store … best).
        match m {
            0x30 => "Store".into(),
            0x31 => "RAR Fastest".into(),
            0x32 => "RAR Fast".into(),
            0x33 => "RAR Normal".into(),
            0x34 => "RAR Good".into(),
            0x35 => "RAR Best".into(),
            _ => "RAR".into(),
        }
    }

    impl Reader for RarReader {
        fn format(&self) -> Format {
            Format::Rar
        }

        fn entries(&self) -> &[Entry] {
            &self.entries
        }

        fn info(&self) -> ArchiveInfo {
            let mut info = ArchiveInfo::from_entries(Format::Rar, &self.path.to_string_lossy(), self.archive_size, &self.entries);
            info.solid = self.solid;
            info.encrypted_names = self.encrypted_names;
            info.encrypted |= self.encrypted_names;
            info.comment = self.comment.clone();
            info.volumes = self.volumes;
            info
        }

        fn set_password(&mut self, password: Option<String>) -> Result<()> {
            self.password = password;
            if self.encrypted_names || self.entries.is_empty() {
                self.list()?;
            }
            Ok(())
        }

        fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
            if self.entries.iter().any(|e| e.encrypted && plan.get(e.index).is_some()) && self.password.is_none() {
                return Err(Error::PasswordRequired);
            }
            let mut cursor = archive(&self.path, &self.password).open_for_processing().map_err(map)?;
            let mut index = self.index_offset;
            let last = plan.targets.iter().rposition(|t| t.as_ref().is_some_and(|t| !t.is_dir));
            loop {
                if ctx.progress.is_cancelled() {
                    return Err(Error::Cancelled);
                }
                let Some(header) = cursor.read_header().map_err(map)? else { break };
                if header.entry().is_split_before() {
                    // The rest of a file that began in a part already used up
                    // (a continued job opens the set from a later part).
                    cursor = header.skip().map_err(map)?;
                    continue;
                }
                let i = index;
                index += 1;
                let target = plan.get(i).filter(|t| !t.is_dir);
                cursor = match target {
                    Some(t) => {
                        ctx.progress.set_current(&t.archive_path);
                        if let Some(parent) = t.path.parent() {
                            fs::create_dir_all(parent).map_err(|e| Error::at(parent, e))?;
                        }
                        let part = super::super::part_path(&t.path);
                        let write_to = part.clone().unwrap_or_else(|| t.path.clone());
                        if t.replace || part.is_some() {
                            let _ = fs::remove_file(&write_to);
                        }
                        match header.extract_to(&write_to) {
                            Ok(next) => {
                                if let Some(part) = &part {
                                    if let Err(e) = fs::rename(part, &t.path) {
                                        let _ = fs::remove_file(part);
                                        return Err(Error::at(&t.path, e));
                                    }
                                }
                                super::super::mark_zone(&t.path, ctx.zone.as_deref());
                                super::super::written_elsewhere(t, ctx);
                                ctx.progress.add_bytes(t.size);
                                ctx.progress.file_done();
                                let mut r = ctx.report.lock();
                                r.files += 1;
                                r.bytes += t.size;
                                next
                            }
                            Err(e) => {
                                let err = map(e);
                                let corrupt = matches!(err, Error::Corrupt(_));
                                if ctx.keep_broken && corrupt {
                                    if let Some(part) = &part {
                                        let _ = fs::rename(part, &t.path);
                                    }
                                } else {
                                    let _ = fs::remove_file(&write_to);
                                }
                                let err = match err {
                                    Error::Corrupt(_) => Error::Corrupt(format!("{}: CRC error", t.archive_path)),
                                    e => e,
                                };
                                // Saving space: the damaged file and everything after it stay
                                // in the parts left (UnRAR can't go on past it); the job ends
                                // there instead of failing on it again at every attempt.
                                if corrupt && ctx.order.is_some() {
                                    ctx.report.lock().warnings.push(err.to_string());
                                    return Ok(());
                                }
                                return Err(err);
                            }
                        }
                    }
                    None => header.skip().map_err(map)?,
                };
                if Some(i) == last {
                    break;
                }
            }
            Ok(())
        }

        fn volume_paths(&self) -> Vec<PathBuf> {
            super::super::rarvol::volume_set(&self.path).map(|v| v.into_iter().map(|(p, _)| p).collect()).unwrap_or_default()
        }

        /// One unit per part: a part goes once every file with a piece in it is out.
        fn consume_units(&self) -> std::result::Result<super::super::consume::Parts, super::super::consume::Reason> {
            use super::super::consume::Unit;
            if self.solid {
                return Err("solid");
            }
            let set = super::super::rarvol::volume_set(&self.path).ok_or("layout")?;
            if set.len() < 2 {
                return Err("singleVolume");
            }
            let sizes: std::collections::HashMap<usize, u64> = self.entries.iter().map(|e| (e.index, e.size)).collect();
            let mut g = self.index_offset;
            let mut units = Vec::with_capacity(set.len());
            let mut start = 0u64;
            for (v, (p, scan)) in set.iter().enumerate() {
                let len = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                let mut members = Vec::new();
                for &(before, _) in &scan.files {
                    if before {
                        if g == self.index_offset {
                            return Err("layout");
                        }
                        members.push(g - 1);
                    } else {
                        members.push(g);
                        g += 1;
                    }
                }
                members.dedup();
                let size = members.iter().filter_map(|m| sizes.get(m)).sum();
                units.push(Unit { ranges: vec![(start, start + len)], members, volume: Some(v), size });
                start += len;
            }
            if g - self.index_offset != self.headers {
                return Err("layout");
            }
            Ok((units, Vec::new(), Vec::new()))
        }

        fn test(&mut self, progress: &Progress) -> Result<TestReport> {
            let mut report = TestReport::default();
            let mut cursor = archive(&self.path, &self.password).open_for_processing().map_err(map)?;
            loop {
                progress.check()?;
                let Some(header) = cursor.read_header().map_err(map)? else { break };
                let entry = header.entry();
                let (name, size, dir) = (entry.filename.to_string_lossy().into_owned(), entry.unpacked_size, entry.is_directory());
                progress.set_current(&name);
                cursor = match header.test() {
                    Ok(next) => {
                        if !dir {
                            report.ok += 1;
                            report.bytes += size;
                            progress.add_bytes(size);
                            progress.file_done();
                        }
                        next
                    }
                    Err(e) => match map(e) {
                        Error::Corrupt(m) => {
                            report.failed.push(TestFailure { path: name, error: m });
                            // UnRAR cannot continue past a broken file in a solid archive.
                            break;
                        }
                        other => return Err(other),
                    },
                };
            }
            Ok(report)
        }

        fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
            let mut cursor = archive(&self.path, &self.password).open_for_processing().map_err(map)?;
            let mut i = 0;
            while let Some(header) = cursor.read_header().map_err(map)? {
                if i == index {
                    // UnRAR can only hand over a whole entry; refuse giants instead of filling memory.
                    if header.entry().unpacked_size > limit.max(1 << 20) * 8 {
                        return Err(Error::Unsupported("this file is too large to preview; extract it instead".into()));
                    }
                    let (mut data, _) = header.read().map_err(map)?;
                    data.truncate(limit as usize);
                    return Ok(data);
                }
                i += 1;
                cursor = header.skip().map_err(map)?;
            }
            Err(Error::Other("no such entry".into()))
        }
    }
}
