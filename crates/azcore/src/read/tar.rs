//! TAR, plain or compressed. A tar is one stream: listing reads it once and
//! extraction reads it again, front to back, stopping after the last file
//! that was asked for.

use std::{
    collections::HashMap,
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{drain, map_read_error, read_limited, write_file, Ctx, Plan, Reader, TestFailure, TestReport};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    progress::Progress,
    source::{Source, StreamReader},
};

pub struct TarReader {
    src: Arc<Source>,
    fmt: Format,
    entries: Vec<Entry>,
    /// Hard links: entry index → the archive path it points to.
    hard_links: HashMap<usize, String>,
    path: String,
    /// Plain TAR: where each item's data is (index, offset, size, can be
    /// used up), and symbolic links' targets, for space-saving extraction.
    spans: Vec<(usize, u64, u64, bool)>,
    link_targets: HashMap<usize, String>,
}

/// The decompressed byte stream of a (possibly compressed) source.
pub(crate) fn decoder(src: &Arc<Source>, fmt: Format, threads: usize) -> Result<Box<dyn Read + Send>> {
    let raw = BufReader::with_capacity(1 << 20, StreamReader::new(src));
    Ok(match fmt {
        Format::Tar => Box::new(raw),
        Format::TarGz | Format::Gz => Box::new(flate2::bufread::MultiGzDecoder::new(raw)),
        Format::TarXz | Format::Xz => {
            // Multi-threaded decoding when the file was written in blocks (xz -T, Astra Zip).
            let stream = liblzma::stream::MtStreamBuilder::new()
                .threads(threads.clamp(1, 64) as u32)
                .memlimit_threading(1 << 30)
                // Real xz files need at most ~1.5 GiB (a 1.5 GiB dictionary); a file
                // asking for more is hostile, not big.
                .memlimit_stop(3 << 30)
                .decoder()
                .or_else(|_| liblzma::stream::Stream::new_stream_decoder(3 << 30, liblzma::stream::CONCATENATED))
                .map_err(|e| Error::Other(e.to_string()))?;
            Box::new(liblzma::bufread::XzDecoder::new_stream(raw, stream))
        }
        Format::TarBz2 | Format::Bz2 => Box::new(bzip2::bufread::MultiBzDecoder::new(raw)),
        Format::TarZst | Format::Zst => {
            let mut d = zstd::stream::read::Decoder::with_buffer(raw)?;
            d.window_log_max(30)?;
            Box::new(d)
        }
        Format::TarZ | Format::Z => Box::new(super::lzw::Decoder::new(raw)),
        Format::TarLz | Format::Lz => {
            // lzip members concatenate like gzip's; liblzma reads them all.
            let stream = liblzma::stream::Stream::new_lzip_decoder(3 << 30, liblzma::stream::CONCATENATED).map_err(|e| Error::Other(e.to_string()))?;
            Box::new(liblzma::bufread::XzDecoder::new_stream(raw, stream))
        }
        _ => return Err(Error::NotAnArchive),
    })
}

impl TarReader {
    pub fn open(src: Arc<Source>, path: &Path, fmt: Format) -> Result<Self> {
        let mut entries = Vec::new();
        let mut hard_links = HashMap::new();
        let mut ar = tar::Archive::new(decoder(&src, fmt, super::threads(0))?);
        let mut spans = Vec::new();
        let mut link_targets = HashMap::new();
        for (i, item) in ar.entries().map_err(|e| map_read_error(e, ""))?.enumerate() {
            let item = item.map_err(|e| map_read_error(e, ""))?;
            let h = item.header();
            {
                let k = h.entry_type();
                // Hard links point back at earlier items, sparse items aren't laid out plainly.
                let plain = !(k.is_hard_link() || k.is_gnu_sparse() || k == tar::EntryType::Continuous);
                spans.push((i, item.raw_file_position(), h.entry_size().unwrap_or(0), plain));
                if k.is_symlink() {
                    if let Ok(Some(l)) = item.link_name() {
                        link_targets.insert(i, l.to_string_lossy().into_owned());
                    }
                }
            }
            let raw = item.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            let path = normalize_path(&raw);
            let kind = h.entry_type();
            if path.is_empty() || !(kind.is_file() || kind.is_dir() || kind.is_symlink() || kind.is_hard_link() || kind == tar::EntryType::Continuous || kind.is_gnu_sparse()) {
                continue;
            }
            if kind.is_hard_link() {
                if let Ok(Some(target)) = item.link_name() {
                    hard_links.insert(i, normalize_path(&target.to_string_lossy()));
                }
            }
            entries.push(Entry {
                index: i,
                path,
                is_dir: kind.is_dir(),
                size: if kind.is_symlink() { 0 } else { item.size() },
                packed: None,
                modified: h.mtime().ok().map(|m| m as i64),
                crc32: None,
                method: Some(fmt.label().into()),
                encrypted: false,
                is_symlink: kind.is_symlink(),
                mode: h.mode().ok(),
            });
        }
        Ok(TarReader { src, fmt, entries, hard_links, path: path.to_string_lossy().into_owned(), spans, link_targets })
    }

    /// Walks the stream, handing each entry index and its data to `each`
    /// until it returns false.
    fn walk(&self, threads: usize, mut each: impl FnMut(usize, &mut dyn Read, Option<&Path>) -> Result<bool>) -> Result<()> {
        let mut ar = tar::Archive::new(decoder(&self.src, self.fmt, threads)?);
        for (i, item) in ar.entries().map_err(|e| map_read_error(e, ""))?.enumerate() {
            let mut item = item.map_err(|e| map_read_error(e, ""))?;
            let link: Option<PathBuf> = if item.header().entry_type().is_symlink() { item.link_name().ok().flatten().map(|l| l.into_owned()) } else { None };
            let go = match link {
                Some(l) => each(i, &mut l.to_string_lossy().as_bytes(), Some(&l))?,
                None => each(i, &mut item, None)?,
            };
            if !go {
                break;
            }
        }
        Ok(())
    }
}

impl Reader for TarReader {
    fn format(&self) -> Format {
        self.fmt
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn info(&self) -> ArchiveInfo {
        let mut info = ArchiveInfo::from_entries(self.fmt, &self.path, self.src.len(), &self.entries);
        info.solid = self.fmt != Format::Tar;
        info.volumes = self.src.volumes() as u32;
        info
    }

    fn set_password(&mut self, _password: Option<String>) -> Result<()> {
        Ok(())
    }

    fn consume_units(&self) -> std::result::Result<super::consume::Parts, super::consume::Reason> {
        use super::consume::Unit;
        if self.fmt != Format::Tar {
            return Err("format");
        }
        if self.spans.iter().any(|s| !s.3) {
            return Err("layout");
        }
        // Each item from the end of the one before (its extra headers, its
        // own header) to the end of its padded data.
        let sizes: HashMap<usize, u64> = self.entries.iter().map(|e| (e.index, e.size)).collect();
        let mut units = Vec::with_capacity(self.spans.len());
        let mut start = 0u64;
        for &(i, data, size, _) in &self.spans {
            let end = data.checked_add(size.div_ceil(512) * 512).ok_or("layout")?;
            if end < start || end > self.src.len() {
                return Err("layout");
            }
            units.push(Unit { ranges: vec![(start, end)], members: vec![i], volume: None, size: sizes.get(&i).copied().unwrap_or(0) });
            start = end;
        }
        let len = self.src.len();
        Ok((units, vec![(start, len)], vec![(start, len)]))
    }

    fn volume_paths(&self) -> Vec<PathBuf> {
        self.src.paths().to_vec()
    }

    fn extract(&mut self, plan: &Plan, ctx: &Ctx) -> Result<()> {
        // Saving space: item by item, from the end backwards, straight from
        // where each one's data lies (no stream to walk through).
        if let (Some(order), Format::Tar) = (ctx.order, self.fmt) {
            let spans: HashMap<usize, (u64, u64)> = self.spans.iter().map(|s| (s.0, (s.1, s.2))).collect();
            for &i in order {
                ctx.progress.check()?;
                let Some(t) = plan.get(i).filter(|t| !t.is_dir) else { continue };
                let res = match (self.link_targets.get(&i), spans.get(&i)) {
                    (Some(link), _) => write_file(t, &mut link.as_bytes(), ctx),
                    (None, Some(&(at, size))) => write_file(t, &mut crate::zipw::raw::RangeReader::new(Arc::clone(&self.src), at, size), ctx),
                    _ => continue,
                };
                match res {
                    Ok(()) => {}
                    Err(Error::Corrupt(m)) => ctx.report.lock().warnings.push(m),
                    Err(e) => return Err(e),
                }
            }
            return Ok(());
        }
        let last = plan.targets.iter().rposition(|t| t.as_ref().is_some_and(|t| !t.is_dir));
        let Some(last) = last else { return Ok(()) };
        let mut written: HashMap<String, PathBuf> = HashMap::new();
        let mut pending_links: Vec<(usize, String)> = Vec::new();
        self.walk(ctx.threads, |i, data, _| {
            ctx.progress.check()?;
            if let Some(t) = plan.get(i).filter(|t| !t.is_dir) {
                if let Some(target) = self.hard_links.get(&i) {
                    pending_links.push((i, target.clone()));
                } else {
                    match write_file(t, data, ctx) {
                        Ok(()) => {
                            written.insert(t.archive_path.clone(), t.path.clone());
                        }
                        Err(Error::Corrupt(m)) => {
                            ctx.report.lock().warnings.push(m);
                            return Ok(false);
                        }
                        Err(e) => return Err(e),
                    }
                }
            }
            Ok(i < last)
        })?;
        // Hard links become copies (portable, and safe on every file system).
        for (i, target) in pending_links {
            let t = plan.get(i).expect("planned");
            match written.get(&target) {
                Some(src) => {
                    std::fs::copy(src, &t.path).map_err(|e| Error::at(&t.path, e))?;
                    ctx.report.lock().files += 1;
                    ctx.progress.file_done();
                }
                None => ctx.report.lock().warnings.push(format!("{}: hard link to {target}, which was not extracted", t.archive_path)),
            }
        }
        Ok(())
    }

    fn test(&mut self, progress: &Progress) -> Result<TestReport> {
        let mut report = TestReport::default();
        let names: HashMap<usize, &str> = self.entries.iter().filter(|e| !e.is_dir && !e.is_symlink).map(|e| (e.index, e.path.as_str())).collect();
        let res = self.walk(super::threads(0), |i, data, _| {
            progress.check()?;
            let Some(name) = names.get(&i).copied() else {
                return Ok(true);
            };
            progress.set_current(name);
            let n = drain(data, progress).map_err(|e| map_read_error(e, name))?;
            report.ok += 1;
            report.bytes += n;
            progress.file_done();
            Ok(true)
        });
        match res {
            Ok(()) => Ok(report),
            Err(Error::Corrupt(m)) => {
                report.failed.push(TestFailure { path: String::new(), error: m });
                Ok(report)
            }
            Err(e) => Err(e),
        }
    }

    fn read_entry(&mut self, index: usize, limit: u64) -> Result<Vec<u8>> {
        let mut out = None;
        self.walk(1, |i, data, _| {
            if i == index {
                out = Some(read_limited(data, limit).map_err(|e| map_read_error(e, ""))?);
                return Ok(false);
            }
            io::copy(data, &mut io::sink()).map_err(|e| map_read_error(e, ""))?;
            Ok(true)
        })?;
        out.ok_or_else(|| Error::Other("no such entry".into()))
    }
}
