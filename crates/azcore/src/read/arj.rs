//! ARJ archives (Robert Jung's ARJ, 1990s DOS and its ARJ32/Unix ports),
//! with our own decoder for methods 1–4 (no Rust crate exists). Multi-volume
//! sets (.arj, .a01, .a02…) are read as one: a file split across volumes is
//! stored as independently compressed pieces, each with its own CRC, which
//! are simply decoded one after another.

mod decode;

use std::{
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    generic::{add_missing_dirs, legacy_name, read_at_most, Container, Crc32Check, Generic},
    Reader,
};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    source::Source,
    zipw::raw::RangeReader,
};

const HEADER_ID: [u8; 2] = [0x60, 0xEA];
/// Largest basic header ARJ writes.
const MAX_BASIC: usize = 2600;
/// Fixed part of the basic header, up to the "last chapter" byte.
const FIXED: usize = 30;
const MAX_ENTRIES: usize = 1_000_000;
const MAX_EXT_HEADERS: usize = 256;
const MAX_VOLUMES: usize = 999;

// Header flags.
const GARBLED: u8 = 0x01;
/// Main header: names are in the Windows ANSI code page, not the DOS one.
const ANSIPAGE: u8 = 0x02;
/// Main header: more volumes follow. File header: the file continues there.
const VOLUME: u8 = 0x04;
/// File header: this piece continues a file from the previous volume.
const EXTFILE: u8 = 0x08;

// File types.
const BINARY: u8 = 0;
const TEXT: u8 = 1;
const DIRECTORY: u8 = 3;

// Host systems whose timestamps and modes follow Unix conventions.
const HOST_UNIX: u8 = 2;
const HOST_NEXT: u8 = 8;

/// One stored piece of a file (a whole file unless it spans volumes).
#[derive(Clone)]
struct Piece {
    vol: usize,
    data_off: u64,
    packed: u64,
    size: u64,
    crc: u32,
    method: u8,
}

struct Item {
    pieces: Vec<Piece>,
    encrypted: bool,
    /// Why this entry can't be read, when it can't (a missing volume).
    problem: Option<String>,
    /// Whether the last piece says the file continues in another volume.
    continues: bool,
}

struct Arj {
    vols: Vec<Arc<Source>>,
    entries: Vec<Entry>,
    items: Vec<Item>,
    comment: Option<String>,
    size: u64,
}

/// A parsed basic header (main or file).
struct Header {
    host: u8,
    flags: u8,
    method: u8,
    ftype: u8,
    time: u32,
    packed: u64,
    size: u64,
    crc: u32,
    mode: u16,
    name: Vec<u8>,
    comment: Vec<u8>,
    /// Where this header's data starts.
    data_off: u64,
}

pub(crate) fn open(src: Arc<Source>, path: &Path) -> Result<Box<dyn Reader>> {
    Ok(Box::new(Generic::new(Arj::open(src, path)?, path)))
}

impl Arj {
    fn open(src: Arc<Source>, path: &Path) -> Result<Self> {
        // Opening "x.a01" means the whole set, from "x.arj" when it is there.
        let (first, first_src) = match first_volume(path) {
            Some(p) if p != path => {
                let s = Source::open(&p)?;
                (p, s)
            }
            _ => (path.to_path_buf(), src),
        };
        let mut arj = Arj { vols: Vec::new(), entries: Vec::new(), items: Vec::new(), comment: None, size: 0 };
        // Volumes are numbered by extension: .arj is 0, .a01 is 1…
        let mut vol_no = volume_number(&first);
        let mut vol_src = first_src;
        let mut vol_path = first;
        let mut damaged = false;
        loop {
            let vol = arj.vols.len();
            arj.size += vol_src.len();
            arj.vols.push(Arc::clone(&vol_src));
            let more = match arj.read_volume(&vol_src, vol) {
                Ok(more) => more,
                Err(e) if vol == 0 => return Err(e),
                // A damaged later volume: keep what was listed; files that
                // needed the rest are reported as incomplete below.
                Err(_) => {
                    damaged = true;
                    false
                }
            };
            if !more || arj.vols.len() >= MAX_VOLUMES {
                break;
            }
            let Some(next) = next_volume(&vol_path, vol_no + 1) else { break };
            match Source::open(&next) {
                Ok(s) => {
                    vol_src = s;
                    vol_path = next;
                    vol_no += 1;
                }
                Err(_) => break,
            }
        }
        // A file still waiting for its next piece: that volume is missing (or damaged).
        let wanted = if damaged { Some(vol_path) } else { next_volume(&vol_path, vol_no + 1) };
        let name = wanted.and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).unwrap_or_default();
        let why = if damaged { "is damaged" } else { "is missing" };
        for it in arj.items.iter_mut().filter(|it| it.continues && it.problem.is_none()) {
            it.problem = Some(format!("the file continues in another volume ({name}), which {why}"));
        }
        add_missing_dirs(&mut arj.entries);
        Ok(arj)
    }

    /// Lists one volume; true when its main header says another one follows.
    fn read_volume(&mut self, src: &Arc<Source>, vol: usize) -> Result<bool> {
        let main = read_header(src, 0)?.ok_or(Error::NotAnArchive)?;
        if main.ftype != 2 {
            return Err(Error::NotAnArchive);
        }
        let ansi = main.flags & ANSIPAGE != 0;
        if vol == 0 && !main.comment.is_empty() {
            self.comment = Some(decode_text(&main.comment, ansi));
        }
        let mut pos = main.data_off;
        // The last file of the previous volume, if it continues here.
        let mut carry = if vol > 0 { self.items.iter().rposition(|it| it.continues) } else { None };
        while let Some(h) = read_header(src, pos)? {
            let end = h.data_off.checked_add(h.packed).filter(|e| *e <= src.len()).ok_or_else(|| Error::Corrupt("ARJ: a file's data runs past the end of the archive".into()))?;
            pos = end;
            if h.ftype != BINARY && h.ftype != TEXT && h.ftype != DIRECTORY {
                // Comment headers, volume and chapter labels carry no file.
                continue;
            }
            if self.entries.len() >= MAX_ENTRIES {
                return Err(Error::Corrupt("ARJ: too many entries".into()));
            }
            let path = normalize_path(&decode_text(&h.name, ansi));
            if path.is_empty() {
                continue;
            }
            let piece = Piece { vol, data_off: h.data_off, packed: h.packed, size: h.size, crc: h.crc, method: h.method };
            if h.flags & EXTFILE != 0 && h.ftype != DIRECTORY {
                // A continuation: append it to the file it continues.
                match carry.take() {
                    Some(i) if self.entries[i].path == path => {
                        let it = &mut self.items[i];
                        it.pieces.push(piece);
                        it.continues = h.flags & VOLUME != 0;
                        it.encrypted |= h.flags & GARBLED != 0;
                        let e = &mut self.entries[i];
                        e.size += h.size;
                        e.packed = Some(e.packed.unwrap_or(0) + h.packed);
                        e.encrypted |= h.flags & GARBLED != 0;
                        if it.continues {
                            carry = Some(i);
                        }
                        continue;
                    }
                    _ => {
                        let index = self.entries.len();
                        self.entries.push(entry(index, path, &h));
                        self.items.push(Item {
                            pieces: vec![piece],
                            encrypted: h.flags & GARBLED != 0,
                            problem: Some("the file starts in a previous volume, which is missing".into()),
                            continues: false,
                        });
                        continue;
                    }
                }
            }
            if let Some(i) = carry.take() {
                // The previous volume promised a continuation that isn't here.
                self.items[i].continues = false;
                self.items[i].problem = Some("the rest of the file is missing from the next volume".into());
            }
            let index = self.entries.len();
            let is_dir = h.ftype == DIRECTORY;
            self.entries.push(entry(index, path, &h));
            let continues = !is_dir && h.flags & VOLUME != 0;
            self.items.push(Item { pieces: if is_dir { Vec::new() } else { vec![piece] }, encrypted: h.flags & GARBLED != 0, problem: None, continues });
        }
        Ok(main.flags & VOLUME != 0)
    }
}

fn entry(index: usize, path: String, h: &Header) -> Entry {
    let unix = h.host == HOST_UNIX || h.host == HOST_NEXT;
    let modified = if unix { Some(h.time as i64) } else { crate::util::dos_to_unix((h.time >> 16) as u16, h.time as u16) };
    let is_dir = h.ftype == DIRECTORY;
    Entry {
        index,
        path,
        is_dir,
        size: if is_dir { 0 } else { h.size },
        packed: if is_dir { None } else { Some(h.packed) },
        modified,
        crc32: if is_dir { None } else { Some(h.crc) },
        method: if is_dir { None } else { Some(format!("ARJ -m{}", h.method)) },
        encrypted: h.flags & GARBLED != 0,
        is_symlink: false,
        mode: if unix && h.mode & 0o777 != 0 { Some(h.mode as u32 & 0o7777) } else { None },
    }
}

/// Reads the header at `pos`: `None` at the end-of-archive marker (or a
/// clean end of file). The CRC-32 of every basic header is checked.
fn read_header(src: &Source, pos: u64) -> Result<Option<Header>> {
    let mut head = [0u8; 4];
    let n = read_at_most(src, pos, &mut head)?;
    if n == 0 {
        return Ok(None);
    }
    if n < 4 || head[..2] != HEADER_ID {
        return Err(Error::Corrupt("ARJ: a header is missing or damaged".into()));
    }
    let bsize = u16::from_le_bytes([head[2], head[3]]) as usize;
    if bsize == 0 {
        return Ok(None);
    }
    if !(FIXED..=MAX_BASIC).contains(&bsize) {
        return Err(Error::Corrupt("ARJ: a header has an impossible size".into()));
    }
    let mut basic = vec![0u8; bsize + 4];
    if read_at_most(src, pos + 4, &mut basic)? != basic.len() {
        return Err(Error::Corrupt("ARJ: the archive ends inside a header".into()));
    }
    let (b, crc) = basic.split_at(bsize);
    if crc32fast::hash(b) != u32::from_le_bytes([crc[0], crc[1], crc[2], crc[3]]) {
        return Err(Error::Corrupt("ARJ: a header is damaged (CRC mismatch)".into()));
    }
    let first = b[0] as usize;
    if first < FIXED || first > bsize {
        return Err(Error::Corrupt("ARJ: a header has an impossible size".into()));
    }
    let u32_at = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let mut strings = b[first..].splitn(3, |c| *c == 0);
    let name = strings.next().unwrap_or_default().to_vec();
    let comment = strings.next().unwrap_or_default().to_vec();
    // Extended headers: skipped (each is size, data, CRC; size 0 ends them).
    let mut at = pos + 4 + bsize as u64 + 4;
    for _ in 0..=MAX_EXT_HEADERS {
        let mut sz = [0u8; 2];
        if read_at_most(src, at, &mut sz)? != 2 {
            return Err(Error::Corrupt("ARJ: the archive ends inside a header".into()));
        }
        at += 2;
        let ext = u16::from_le_bytes(sz) as u64;
        if ext == 0 {
            break;
        }
        at += ext + 4;
        if at > src.len() {
            return Err(Error::Corrupt("ARJ: the archive ends inside a header".into()));
        }
    }
    Ok(Some(Header {
        host: b[3],
        flags: b[4],
        method: b[5],
        ftype: b[6],
        time: u32_at(8),
        packed: u32_at(12) as u64,
        size: u32_at(16) as u64,
        crc: u32_at(20),
        mode: u16::from_le_bytes([b[26], b[27]]),
        name,
        comment,
        data_off: at,
    }))
}

/// "x.a01" → "x.arj" (when that file exists).
fn first_volume(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if ext.len() == 3 && ext[..1].eq_ignore_ascii_case("a") && ext[1..].bytes().all(|b| b.is_ascii_digit()) {
        for e in ["arj", "ARJ"] {
            let p = path.with_file_name(format!("{stem}.{e}"));
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

/// 0 for "x.arj", n for "x.aNN" or "x.NNN".
fn volume_number(path: &Path) -> usize {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let digits = if ext.len() == 3 && ext[..1].eq_ignore_ascii_case("a") { &ext[1..] } else { ext };
    if ext.len() == 3 && digits.bytes().all(|b| b.is_ascii_digit()) {
        digits.parse().unwrap_or(0)
    } else {
        0
    }
}

/// The name of volume number `n` (1 → "x.a01") next to `prev`.
fn next_volume(prev: &Path, n: usize) -> Option<PathBuf> {
    let name = prev.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    let upper = ext.chars().next().is_some_and(|c| c.is_ascii_uppercase());
    let a = if upper { 'A' } else { 'a' };
    let ext = if n < 100 { format!("{a}{n:02}") } else { format!("{n:03}") };
    Some(prev.with_file_name(format!("{stem}.{ext}")))
}

/// Names and comments: ARJ32 sets a flag when they are in the Windows code page.
fn decode_text(raw: &[u8], ansi: bool) -> String {
    legacy_name(raw, ansi)
}

impl Container for Arj {
    fn format(&self) -> Format {
        Format::Arj
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn archive_size(&self) -> u64 {
        self.size
    }

    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>> {
        let it = self.items.get(index).ok_or_else(|| Error::Other("no such entry".into()))?;
        if it.encrypted {
            return Err(Error::Unsupported("encrypted ARJ".into()));
        }
        if let Some(p) = &it.problem {
            return Err(Error::Unsupported(p.clone()));
        }
        if let Some(m) = it.pieces.iter().map(|p| p.method).find(|m| *m > 4) {
            return Err(Error::Unsupported(format!("ARJ compression method {m}")));
        }
        let pieces = it.pieces.clone();
        Ok(Box::new(Pieces { vols: self.vols.clone(), pieces: pieces.into_iter(), cur: None }))
    }

    fn adjust_info(&self, info: &mut ArchiveInfo) {
        info.comment = self.comment.clone();
        info.volumes = self.vols.len() as u32;
    }
}

/// The pieces of one file, decoded and CRC-checked one after another.
struct Pieces {
    vols: Vec<Arc<Source>>,
    pieces: std::vec::IntoIter<Piece>,
    cur: Option<Box<dyn Read + Send>>,
}

impl Read for Pieces {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.cur.is_none() {
                let Some(p) = self.pieces.next() else { return Ok(0) };
                let src = self.vols.get(p.vol).ok_or_else(|| io::Error::other("missing volume"))?;
                let raw = RangeReader::new(Arc::clone(src), p.data_off, p.packed);
                let data: Box<dyn Read + Send> = if p.method == 0 {
                    if p.packed != p.size {
                        return Err(io::Error::new(io::ErrorKind::InvalidData, "ARJ: stored sizes disagree"));
                    }
                    Box::new(BufReader::with_capacity(64 * 1024, raw))
                } else {
                    Box::new(decode::Decoder::new(raw, p.packed, p.size, p.method))
                };
                self.cur = Some(Box::new(Crc32Check::new(data, p.size, p.crc)));
            }
            let Some(r) = self.cur.as_mut() else { return Ok(0) };
            let n = r.read(buf)?;
            if n > 0 || buf.is_empty() {
                return Ok(n);
            }
            self.cur = None;
        }
    }
}
