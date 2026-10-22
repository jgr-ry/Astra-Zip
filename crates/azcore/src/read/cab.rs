//! Microsoft Cabinet (.cab): stored, MSZIP and LZX folders, and cabinet sets
//! (a folder continuing from one .cab into the next).
//!
//! Headers are parsed here rather than with the `cab` crate: it decodes names
//! as UTF-8 only, rejects the files of a cabinet set, and starts every file
//! from the beginning of its folder. A CAB folder is one solid stream, so this
//! reader keeps the decoder where the last file ended: extracting in entry
//! order decodes each folder once. MSZIP goes through flate2, LZX through
//! `lzxd`; Quantum is reported as unsupported for its files.

use std::{
    io::{self, Read},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::Arc,
};

use super::{
    generic::{add_missing_dirs, legacy_name, read_at_most, Container, Generic},
    Reader,
};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    source::Source,
};

const FLAG_PREV: u16 = 0x1;
const FLAG_NEXT: u16 = 0x2;
const FLAG_RESERVE: u16 = 0x4;
const ATTR_UTF8: u16 = 0x80;
/// Folder indexes of files that span cabinets.
const CONT_FROM_PREV: u16 = 0xFFFD;
const CONT_TO_NEXT: u16 = 0xFFFE;
const CONT_PREV_AND_NEXT: u16 = 0xFFFF;
const MAX_CABINETS: usize = 1000;
const MAX_ENTRIES: usize = 1_000_000;
/// A data block never holds more than 32 KiB of output.
const MAX_BLOCK: usize = 32 * 1024;
/// Nor more than 32 KiB + 6 KiB of input (the format's own limit).
const MAX_PACKED_BLOCK: usize = MAX_BLOCK + 6144;

/// One cabinet's header, folders and files, as stored.
struct Cabinet {
    src: Arc<Source>,
    flags: u16,
    set_id: u16,
    index: u16,
    prev: Option<String>,
    next: Option<String>,
    data_reserve: u8,
    folders: Vec<RawFolder>,
    files: Vec<RawFile>,
}

struct RawFolder {
    data_off: u64,
    blocks: u16,
    ctype: u16,
}

struct RawFile {
    size: u32,
    offset: u32,
    folder: u16,
    date: u16,
    time: u16,
    attr: u16,
    name: Vec<u8>,
}

/// One piece of a data block (a block split across two cabinets has two).
#[derive(Clone, Copy)]
struct Part {
    cab: u32,
    /// Where its data starts; the reserved bytes sit just before.
    off: u64,
    len: u16,
    uncomp: u16,
    csum: u32,
    reserve: u8,
}

struct Block {
    /// Range in `Folder::parts`.
    first: u32,
    count: u32,
    /// Offset of its first output byte in the folder.
    start: u64,
    size: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Stored,
    MsZip,
    Lzx(u8),
    Quantum,
    Unknown(u16),
}

/// A folder (one compressed stream), possibly spread over several cabinets.
struct Folder {
    kind: Kind,
    /// (cabinet, first data block offset, number of blocks) per cabinet.
    segs: Vec<(usize, u64, u16)>,
    parts: Vec<Part>,
    blocks: Vec<Block>,
    /// Output size of its complete blocks.
    total: u64,
    /// Its start is in a cabinet that is missing.
    missing_start: bool,
    files: usize,
}

struct Item {
    folder: usize,
    offset: u64,
    size: u64,
    problem: Option<Problem>,
}

/// Why a file can't be read.
enum Problem {
    /// A cabinet of the set is missing, or the method isn't supported.
    Unsupported(String),
    Damaged(String),
}

struct Cab {
    cabs: Vec<Cabinet>,
    folders: Vec<Folder>,
    entries: Vec<Entry>,
    items: Vec<Item>,
    size: u64,
    state: Option<State>,
}

pub(crate) fn open(src: Arc<Source>, path: &Path) -> Result<Box<dyn Reader>> {
    Ok(Box::new(Generic::new(Cab::open(src, path)?, path)))
}

fn corrupt(msg: &str) -> Error {
    Error::Corrupt(format!("CAB: {msg}"))
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// Reads exactly `len` bytes at `pos`, or reports the cabinet as cut short.
fn read_exact(src: &Source, pos: u64, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    if read_at_most(src, pos, &mut buf)? != len {
        return Err(corrupt("the cabinet ends early"));
    }
    Ok(buf)
}

/// A NUL-terminated string of at most 255 bytes at `pos`; returns it and the
/// position after it.
fn read_string(src: &Source, pos: u64) -> Result<(Vec<u8>, u64)> {
    let mut buf = [0u8; 256];
    let n = read_at_most(src, pos, &mut buf)?;
    let end = buf[..n].iter().position(|b| *b == 0).ok_or_else(|| corrupt("a name is too long or cut short"))?;
    Ok((buf[..end].to_vec(), pos + end as u64 + 1))
}

fn parse_cabinet(src: Arc<Source>) -> Result<Cabinet> {
    let h = read_exact(&src, 0, 36).map_err(|_| Error::NotAnArchive)?;
    if &h[..4] != b"MSCF" {
        return Err(Error::NotAnArchive);
    }
    if h[25] != 1 {
        return Err(Error::Unsupported(format!("CAB version {}.{}", h[25], h[24])));
    }
    let files_off = u32_at(&h, 16) as u64;
    let nfolders = u16_at(&h, 26) as usize;
    let nfiles = u16_at(&h, 28) as usize;
    let flags = u16_at(&h, 30);
    let mut pos = 36u64;
    let (mut folder_reserve, mut data_reserve) = (0u8, 0u8);
    if flags & FLAG_RESERVE != 0 {
        let r = read_exact(&src, pos, 4)?;
        let header_reserve = u16_at(&r, 0) as u64;
        if header_reserve > 60_000 {
            return Err(corrupt("impossible reserved area"));
        }
        folder_reserve = r[2];
        data_reserve = r[3];
        pos += 4 + header_reserve;
    }
    let mut names = [None, None];
    for (i, flag) in [FLAG_PREV, FLAG_NEXT].into_iter().enumerate() {
        if flags & flag != 0 {
            let (cab, p) = read_string(&src, pos)?;
            let (_disk, p) = read_string(&src, p)?;
            pos = p;
            names[i] = Some(String::from_utf8_lossy(&cab).into_owned());
        }
    }
    let fsize = 8 + folder_reserve as usize;
    let raw = read_exact(&src, pos, nfolders * fsize)?;
    let folders = raw.chunks_exact(fsize).map(|f| RawFolder { data_off: u32_at(f, 0) as u64, blocks: u16_at(f, 4), ctype: u16_at(f, 6) }).collect();
    let mut files = Vec::with_capacity(nfiles.min(4096));
    let mut pos = files_off;
    for _ in 0..nfiles {
        let f = read_exact(&src, pos, 16)?;
        let (name, next) = read_string(&src, pos + 16)?;
        pos = next;
        files.push(RawFile { size: u32_at(&f, 0), offset: u32_at(&f, 4), folder: u16_at(&f, 8), date: u16_at(&f, 10), time: u16_at(&f, 12), attr: u16_at(&f, 14), name });
    }
    let [prev, next] = names;
    Ok(Cabinet { src, flags, set_id: u16_at(&h, 32), index: u16_at(&h, 34), prev, next, data_reserve, folders, files })
}

/// The cabinet named in another one's header, next to it (only its file name
/// counts: a header can't send us to another folder).
fn sibling(of: &Path, name: &str) -> Option<PathBuf> {
    let leaf = name.rsplit(['/', '\\']).next()?;
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        return None;
    }
    let p = of.with_file_name(leaf);
    p.is_file().then_some(p)
}

fn kind(ctype: u16) -> Kind {
    match ctype & 0x0F {
        0 => Kind::Stored,
        1 => Kind::MsZip,
        2 => Kind::Quantum,
        3 => Kind::Lzx(((ctype >> 8) & 0x1F) as u8),
        _ => Kind::Unknown(ctype),
    }
}

fn method_name(k: Kind) -> String {
    match k {
        Kind::Stored => "Stored".into(),
        Kind::MsZip => "MSZIP".into(),
        Kind::Lzx(_) => "LZX".into(),
        Kind::Quantum => "Quantum".into(),
        Kind::Unknown(t) => format!("CAB method {t:#x}"),
    }
}

impl Cab {
    fn open(src: Arc<Source>, path: &Path) -> Result<Self> {
        let first = parse_cabinet(src)?;
        // Walk back to the first cabinet of a set, then forward through it.
        let mut start_path = path.to_path_buf();
        let mut start = first;
        for _ in 0..MAX_CABINETS {
            let Some(prev) = start.prev.as_deref().and_then(|n| sibling(&start_path, n)) else { break };
            let Ok(cab) = Source::open(&prev).and_then(parse_cabinet) else { break };
            if cab.set_id != start.set_id || cab.index.wrapping_add(1) != start.index || cab.flags & FLAG_NEXT == 0 {
                break;
            }
            start = cab;
            start_path = prev;
        }
        let mut cabs = vec![start];
        let mut cur_path = start_path;
        while cabs.len() < MAX_CABINETS {
            let last = &cabs[cabs.len() - 1];
            if last.flags & FLAG_NEXT == 0 {
                break;
            }
            let Some(next) = last.next.as_deref().and_then(|n| sibling(&cur_path, n)) else { break };
            let Ok(cab) = Source::open(&next).and_then(parse_cabinet) else { break };
            if cab.set_id != last.set_id || last.index.wrapping_add(1) != cab.index || cab.flags & FLAG_PREV == 0 {
                break;
            }
            cabs.push(cab);
            cur_path = next;
        }
        let mut cab = Cab { size: cabs.iter().map(|c| c.src.len()).sum(), cabs, folders: Vec::new(), entries: Vec::new(), items: Vec::new(), state: None };
        cab.build()?;
        add_missing_dirs(&mut cab.entries);
        Ok(cab)
    }

    /// Joins the folders that continue across cabinets and lists each file
    /// once, from the cabinet where it starts.
    fn build(&mut self) -> Result<()> {
        let mut continuing: Option<usize> = None;
        let ncabs = self.cabs.len();
        for ci in 0..ncabs {
            let cab = &self.cabs[ci];
            let spans_in = cab.flags & FLAG_PREV != 0 && cab.files.iter().any(|f| f.folder == CONT_FROM_PREV || f.folder == CONT_PREV_AND_NEXT);
            let mut map = Vec::with_capacity(cab.folders.len());
            for (fi, f) in cab.folders.iter().enumerate() {
                let seg = (ci, f.data_off, f.blocks);
                match continuing.filter(|_| fi == 0 && spans_in) {
                    Some(lf) => {
                        self.folders[lf].segs.push(seg);
                        map.push(lf);
                    }
                    None => {
                        let missing_start = fi == 0 && spans_in;
                        self.folders.push(Folder { kind: kind(f.ctype), segs: vec![seg], parts: Vec::new(), blocks: Vec::new(), total: 0, missing_start, files: 0 });
                        map.push(self.folders.len() - 1);
                    }
                }
            }
            continuing = if cab.flags & FLAG_NEXT != 0 { map.last().copied() } else { None };
            for f in &cab.files {
                let (lf, starts_here) = match f.folder {
                    CONT_FROM_PREV | CONT_PREV_AND_NEXT => (map.first().copied(), false),
                    CONT_TO_NEXT => (map.last().copied(), true),
                    i => (map.get(i as usize).copied(), true),
                };
                let lf = lf.ok_or_else(|| corrupt("a file names a folder that doesn't exist"))?;
                // Files continuing from an earlier cabinet were listed there,
                // unless that cabinet is missing.
                if !starts_here && !(ci == 0 && self.folders[lf].missing_start) {
                    continue;
                }
                if self.entries.len() >= MAX_ENTRIES {
                    return Err(corrupt("too many entries"));
                }
                let utf8 = f.attr & ATTR_UTF8 != 0;
                let name = if utf8 { String::from_utf8_lossy(&f.name).into_owned() } else { legacy_name(&f.name, false) };
                let path = normalize_path(&name);
                if path.is_empty() {
                    continue;
                }
                self.folders[lf].files += 1;
                self.entries.push(Entry {
                    index: self.entries.len(),
                    path,
                    is_dir: false,
                    size: f.size as u64,
                    packed: None,
                    modified: crate::util::dos_to_unix(f.date, f.time),
                    crc32: None,
                    method: Some(method_name(self.folders[lf].kind)),
                    encrypted: false,
                    is_symlink: false,
                    mode: None,
                });
                self.items.push(Item { folder: lf, offset: f.offset as u64, size: f.size as u64, problem: None });
            }
        }
        for lf in 0..self.folders.len() {
            self.scan_blocks(lf);
        }
        let last = &self.cabs[ncabs - 1];
        let next_missing = (last.flags & FLAG_NEXT != 0).then(|| last.next.clone().unwrap_or_default());
        for it in &mut self.items {
            let f = &self.folders[it.folder];
            it.problem = if f.missing_start {
                Some(Problem::Unsupported("the file starts in a previous cabinet of the set, which is missing".into()))
            } else if it.offset + it.size > f.total {
                Some(match (&next_missing, it.folder + 1 == self.folders.len()) {
                    (Some(n), true) => Problem::Unsupported(format!("the file continues in the next cabinet ({n}), which is missing")),
                    _ => Problem::Damaged("its data is missing (the cabinet is cut short or damaged)".into()),
                })
            } else {
                match f.kind {
                    Kind::Stored | Kind::MsZip => None,
                    Kind::Lzx(w) if (15..=21).contains(&w) => None,
                    Kind::Lzx(w) => Some(Problem::Damaged(format!("impossible LZX window ({w})"))),
                    k => Some(Problem::Unsupported(format!("{} compression", method_name(k)))),
                }
            };
        }
        Ok(())
    }

    /// Reads a folder's data block headers (cheap: 8 bytes each), joining
    /// blocks split across cabinets. Stops quietly at the first damaged one:
    /// the files after it are reported when opened.
    fn scan_blocks(&mut self, lf: usize) {
        let f = &self.folders[lf];
        let mut parts = Vec::new();
        let mut blocks = Vec::new();
        let mut total = 0u64;
        let mut pending: Option<u32> = None;
        'segs: for &(ci, off, n) in &f.segs {
            let cab = &self.cabs[ci];
            let mut pos = off;
            for _ in 0..n {
                let mut h = [0u8; 8];
                if read_at_most(&cab.src, pos, &mut h).ok() != Some(8) {
                    break 'segs;
                }
                let len = u16_at(&h, 4);
                let uncomp = u16_at(&h, 6);
                let data = pos + 8 + cab.data_reserve as u64;
                if len as usize > MAX_PACKED_BLOCK || uncomp as usize > MAX_BLOCK || data + len as u64 > cab.src.len() {
                    break 'segs;
                }
                parts.push(Part { cab: ci as u32, off: data, len, uncomp, csum: u32_at(&h, 0), reserve: cab.data_reserve });
                pos = data + len as u64;
                let first = pending.take().unwrap_or(parts.len() as u32 - 1);
                if uncomp == 0 {
                    // The rest of this block is at the start of the next cabinet.
                    pending = Some(first);
                    continue;
                }
                blocks.push(Block { first, count: parts.len() as u32 - first, start: total, size: uncomp as u32 });
                total += uncomp as u64;
            }
        }
        let f = &mut self.folders[lf];
        f.parts = parts;
        f.blocks = blocks;
        f.total = total;
    }
}

/// The CFDATA checksum (MS-CAB 2.2.4): a XOR of little-endian words, the
/// odd tail bytes taken in reverse order.
fn checksum(data: &[u8], seed: u32) -> u32 {
    let mut csum = seed;
    let mut words = data.chunks_exact(4);
    for w in &mut words {
        csum ^= u32::from_le_bytes([w[0], w[1], w[2], w[3]]);
    }
    let mut tail = 0u32;
    for &b in words.remainder() {
        tail = (tail << 8) | b as u32;
    }
    csum ^ tail
}

enum Decoder {
    Stored,
    MsZip { inflate: Box<flate2::Decompress>, history: Vec<u8> },
    Lzx(Box<lzxd::Lzxd>),
}

/// Where decoding of one folder stands: the current block's output and the
/// folder offset of its first unread byte.
struct State {
    folder: usize,
    next_block: usize,
    out: Vec<u8>,
    at: usize,
    pos: u64,
    dec: Decoder,
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

impl State {
    fn new(folder: usize, f: &Folder) -> io::Result<State> {
        let dec = match f.kind {
            Kind::Stored => Decoder::Stored,
            Kind::MsZip => Decoder::MsZip { inflate: Box::new(flate2::Decompress::new(false)), history: Vec::new() },
            Kind::Lzx(w) => Decoder::Lzx(Box::new(lzxd::Lzxd::new(window(w).ok_or_else(|| bad("CAB: impossible LZX window"))?))),
            _ => return Err(bad("CAB: unsupported compression")),
        };
        Ok(State { folder, next_block: 0, out: Vec::new(), at: 0, pos: 0, dec })
    }

    /// Decodes the next block into `out`; false at the end of the folder.
    fn load(&mut self, cabs: &[Cabinet], f: &Folder) -> io::Result<bool> {
        let Some(b) = f.blocks.get(self.next_block) else { return Ok(false) };
        let mut packed = Vec::with_capacity(MAX_PACKED_BLOCK);
        for p in &f.parts[b.first as usize..(b.first + b.count) as usize] {
            let src = &cabs[p.cab as usize].src;
            let start = packed.len();
            let reserve = p.reserve as usize;
            packed.resize(start + reserve + p.len as usize, 0);
            if read_at_most(src, p.off - reserve as u64, &mut packed[start..])? != reserve + p.len as usize {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "CAB: the data ends early"));
            }
            if p.csum != 0 {
                let data = &packed[start + reserve..];
                let mut head = Vec::with_capacity(4 + reserve);
                head.extend_from_slice(&p.len.to_le_bytes());
                head.extend_from_slice(&p.uncomp.to_le_bytes());
                head.extend_from_slice(&packed[start..start + reserve]);
                if checksum(&head, checksum(data, 0)) != p.csum {
                    return Err(bad("CAB: checksum error in a data block"));
                }
            }
            packed.drain(start..start + reserve);
        }
        let size = b.size as usize;
        self.out = match &mut self.dec {
            Decoder::Stored => {
                if packed.len() != size {
                    return Err(bad("CAB: stored block sizes disagree"));
                }
                packed
            }
            Decoder::MsZip { inflate, history } => {
                if !packed.starts_with(b"CK") {
                    return Err(bad("CAB: damaged MSZIP block"));
                }
                // Each block is its own deflate stream that may refer back
                // into the previous block's 32 KiB.
                inflate.reset(false);
                if !history.is_empty() {
                    inflate.set_dictionary(history).map_err(|e| bad(format!("CAB: {e}")))?;
                }
                let mut out = Vec::with_capacity(size);
                inflate.decompress_vec(&packed[2..], &mut out, flate2::FlushDecompress::Finish).map_err(|e| bad(format!("CAB: damaged MSZIP block ({e})")))?;
                if out.len() != size {
                    return Err(bad("CAB: damaged MSZIP block (wrong size)"));
                }
                if out.len() >= MAX_BLOCK {
                    history.clear();
                    history.extend_from_slice(&out[out.len() - MAX_BLOCK..]);
                } else {
                    history.extend_from_slice(&out);
                    let excess = history.len().saturating_sub(MAX_BLOCK);
                    history.drain(..excess);
                }
                out
            }
            Decoder::Lzx(lzx) => {
                // lzxd has panicked on some malformed input in the past; a
                // damaged archive must not take the app down with it.
                let res = catch_unwind(AssertUnwindSafe(|| lzx.decompress_next(&packed, size).map(|o| o.to_vec())));
                match res {
                    Ok(Ok(out)) if out.len() == size => out,
                    Ok(Ok(_)) => return Err(bad("CAB: damaged LZX block (wrong size)")),
                    Ok(Err(e)) => return Err(bad(format!("CAB: damaged LZX block ({e})"))),
                    Err(_) => return Err(bad("CAB: damaged LZX block")),
                }
            }
        };
        self.at = 0;
        self.next_block += 1;
        Ok(true)
    }

    /// Moves forward to folder offset `to` (never back).
    fn skip_to(&mut self, cabs: &[Cabinet], f: &Folder, to: u64) -> io::Result<()> {
        while self.pos < to {
            if self.at == self.out.len() {
                // Stored data needs no decoding to be skipped.
                if matches!(self.dec, Decoder::Stored) {
                    while f.blocks.get(self.next_block).is_some_and(|b| b.start + b.size as u64 <= to) {
                        self.pos = f.blocks[self.next_block].start + f.blocks[self.next_block].size as u64;
                        self.next_block += 1;
                    }
                    if self.pos >= to {
                        break;
                    }
                }
                if !self.load(cabs, f)? {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "CAB: the data ends early"));
                }
                continue;
            }
            let n = ((to - self.pos) as usize).min(self.out.len() - self.at);
            self.at += n;
            self.pos += n as u64;
        }
        Ok(())
    }
}

fn window(bits: u8) -> Option<lzxd::WindowSize> {
    use lzxd::WindowSize as W;
    Some(match bits {
        15 => W::KB32,
        16 => W::KB64,
        17 => W::KB128,
        18 => W::KB256,
        19 => W::KB512,
        20 => W::MB1,
        21 => W::MB2,
        _ => return None,
    })
}

/// One file's bytes, read from the shared folder state.
struct FileReader<'a> {
    cab: &'a mut Cab,
    left: u64,
}

impl Read for FileReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.left == 0 || buf.is_empty() {
            return Ok(0);
        }
        let Cab { cabs, folders, state, .. } = &mut *self.cab;
        let Some(st) = state.as_mut() else { return Err(bad("CAB: the folder could not be read")) };
        if st.at == st.out.len() {
            match st.load(cabs, &folders[st.folder]) {
                Ok(true) => {}
                Ok(false) => {
                    *state = None;
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "CAB: the data ends early"));
                }
                Err(e) => {
                    // The decoder is in an unknown state now: start over next time.
                    *state = None;
                    return Err(e);
                }
            }
        }
        let n = buf.len().min(st.out.len() - st.at).min(self.left.min(usize::MAX as u64) as usize);
        buf[..n].copy_from_slice(&st.out[st.at..st.at + n]);
        st.at += n;
        st.pos += n as u64;
        self.left -= n as u64;
        Ok(n)
    }
}

impl Container for Cab {
    fn format(&self) -> Format {
        Format::Cab
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn archive_size(&self) -> u64 {
        self.size
    }

    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>> {
        let it = self.items.get(index).ok_or_else(|| Error::Other("no such entry".into()))?;
        let path = &self.entries[index].path;
        match &it.problem {
            Some(Problem::Unsupported(m)) => return Err(Error::Unsupported(m.clone())),
            Some(Problem::Damaged(m)) => return Err(Error::Corrupt(format!("{path}: {m}"))),
            None => {}
        }
        let (lf, offset, size) = (it.folder, it.offset, it.size);
        if size == 0 {
            return Ok(Box::new(io::empty()));
        }
        let path = path.clone();
        // Keep going from where the previous file ended when possible.
        let reuse = self.state.as_ref().is_some_and(|s| s.folder == lf && s.pos <= offset);
        if !reuse {
            self.state = Some(State::new(lf, &self.folders[lf]).map_err(Error::Io)?);
        }
        let Cab { cabs, folders, state, .. } = self;
        if let Some(st) = state.as_mut() {
            if let Err(e) = st.skip_to(cabs, &folders[lf], offset) {
                *state = None;
                return Err(Error::Corrupt(format!("{path}: {e}")));
            }
        }
        Ok(Box::new(FileReader { cab: self, left: size }))
    }

    fn adjust_info(&self, info: &mut ArchiveInfo) {
        info.volumes = self.cabs.len() as u32;
        // A folder is one compressed stream: solid, when it holds several files.
        info.solid = self.folders.iter().any(|f| f.files > 1 && f.kind != Kind::Stored);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_tail_order() {
        // Three tail bytes a, b, c count as the word (a << 16) | (b << 8) | c.
        assert_eq!(checksum(&[1, 2, 3, 4, 0xAA, 0xBB, 0xCC], 0), 0x0403_0201 ^ 0x00AA_BBCC);
        assert_eq!(checksum(&[], 7), 7);
    }
}
