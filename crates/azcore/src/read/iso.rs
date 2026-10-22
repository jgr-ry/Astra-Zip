//! Disc images: ISO 9660 with Joliet and Rock Ridge, and UDF 1.02–2.60.
//!
//! Our own parser: the Rust crates read ISO 9660 at best, and none reads
//! UDF with a metadata partition (Blu-ray, UDF 2.50+). When an image carries
//! UDF it wins (Windows install ISOs keep only a README in their ISO 9660
//! tree); otherwise Rock Ridge, then Joliet, then plain ISO 9660.
//!
//! Every number comes from an untrusted image: reads are bounded by the
//! image size and a metadata budget, directories by depth and a visited set,
//! and the entry count is capped, so a hostile image fails instead of
//! hanging or exhausting memory.

use std::{
    collections::{HashMap, HashSet},
    io::{self, Cursor, Read},
    path::Path,
    sync::Arc,
};

use super::{
    generic::{add_missing_dirs, Container, Generic},
    Reader,
};
use crate::{
    entry::{normalize_path, ArchiveInfo, Entry},
    error::{Error, Result},
    format::Format,
    source::Source,
};

const MAX_DEPTH: usize = 256;
const MAX_ENTRIES: usize = 5_000_000;
/// One directory is read whole into memory; real ones are far smaller.
const MAX_DIR_BYTES: u64 = 64 << 20;
const MAX_LINK_BYTES: u64 = 64 << 10;
/// Allocation descriptors of one file (a 4 GiB file in 1 GiB extents needs 4).
const MAX_EXTENTS: usize = 1 << 20;
/// ISO volume descriptors are always 2048-byte sectors from sector 16.
const ISO_SECTOR: u64 = 2048;
/// Stands in for the contents of a folder that can't be read, so listing,
/// testing and extracting all report the damage.
const UNREADABLE: &str = "(unreadable folder)";

pub(crate) fn open(src: Arc<Source>, path: &Path) -> Result<Box<dyn Reader>> {
    Ok(Box::new(Generic::new(IsoContainer::load(src)?, path)))
}

/// A run of a file's bytes: `at` is the image offset, `None` reads as zeros
/// (UDF extents allocated but not recorded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    at: Option<u64>,
    len: u64,
}

enum Data {
    /// Folders.
    None,
    Pieces(Vec<Piece>),
    /// UDF data embedded in its file entry, and symbolic link targets.
    Inline(Vec<u8>),
    /// Listed so the user sees it, but its data can't be read.
    Broken(String),
}

struct Node {
    path: String,
    is_dir: bool,
    size: u64,
    modified: Option<i64>,
    mode: Option<u32>,
    is_symlink: bool,
    data: Data,
}

impl Node {
    fn dir(path: String, modified: Option<i64>, mode: Option<u32>) -> Node {
        Node { path, is_dir: true, size: 0, modified, mode, is_symlink: false, data: Data::None }
    }

    fn broken(path: String, msg: String) -> Node {
        Node { path, is_dir: false, size: 0, modified: None, mode: None, is_symlink: false, data: Data::Broken(msg) }
    }
}

struct Tree {
    nodes: Vec<Node>,
    label: Option<String>,
    method: &'static str,
}

struct IsoContainer {
    src: Arc<Source>,
    entries: Vec<Entry>,
    data: Vec<Data>,
    label: Option<String>,
}

impl IsoContainer {
    fn load(src: Arc<Source>) -> Result<IsoContainer> {
        let mut img = Img::new(Arc::clone(&src));
        let mut udf_err = None;
        if udf::has_vrs(&mut img) {
            match udf::read(&mut img) {
                Ok(t) => return Ok(Self::finish(src, t)),
                // A UDF bridge may still have a good ISO 9660 tree.
                Err(e) => udf_err = Some(e),
            }
        }
        img.reset_budget();
        match iso9660::read(&mut img) {
            Ok(t) => Ok(Self::finish(src, t)),
            Err(e) => Err(udf_err.unwrap_or(e)),
        }
    }

    fn finish(src: Arc<Source>, tree: Tree) -> IsoContainer {
        let mut entries = Vec::with_capacity(tree.nodes.len());
        let mut data = Vec::with_capacity(tree.nodes.len());
        for n in tree.nodes {
            let path = normalize_path(&n.path);
            if path.is_empty() {
                continue;
            }
            entries.push(Entry {
                index: entries.len(),
                path,
                is_dir: n.is_dir,
                size: n.size,
                packed: None,
                modified: n.modified,
                crc32: None,
                method: Some(tree.method.to_string()),
                encrypted: false,
                is_symlink: n.is_symlink,
                mode: n.mode,
            });
            data.push(n.data);
        }
        add_missing_dirs(&mut entries);
        data.resize_with(entries.len(), || Data::None);
        IsoContainer { src, entries, data, label: tree.label.filter(|l| !l.is_empty()) }
    }
}

impl Container for IsoContainer {
    fn format(&self) -> Format {
        Format::Iso
    }

    fn entries(&self) -> &[Entry] {
        &self.entries
    }

    fn archive_size(&self) -> u64 {
        self.src.len()
    }

    fn open(&mut self, index: usize) -> Result<Box<dyn Read + '_>> {
        let size = self.entries.get(index).map(|e| e.size).unwrap_or(0);
        match self.data.get(index) {
            Some(Data::Pieces(p)) => Ok(Box::new(PieceReader { src: &self.src, pieces: p, cur: 0, done: 0, left: size })),
            Some(Data::Inline(v)) => Ok(Box::new(Cursor::new(v.as_slice()))),
            Some(Data::Broken(m)) => Err(Error::Corrupt(m.clone())),
            Some(Data::None) | None => Err(Error::Other("not a file".into())),
        }
    }

    fn adjust_info(&self, info: &mut ArchiveInfo) {
        // The volume label is what a disc is known by; show it like a comment.
        if info.comment.is_none() {
            info.comment.clone_from(&self.label);
        }
    }
}

/// Streams a file's pieces straight from the image.
struct PieceReader<'a> {
    src: &'a Source,
    pieces: &'a [Piece],
    cur: usize,
    /// Bytes already read from `pieces[cur]`.
    done: u64,
    /// Bytes of the file still to deliver.
    left: u64,
}

impl Read for PieceReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.left == 0 || buf.is_empty() {
                return Ok(0);
            }
            let Some(p) = self.pieces.get(self.cur) else {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file's data ends early"));
            };
            let avail = p.len - self.done;
            if avail == 0 {
                self.cur += 1;
                self.done = 0;
                continue;
            }
            let want = (buf.len() as u64).min(avail).min(self.left) as usize;
            let out = &mut buf[..want];
            let n = match p.at {
                Some(at) => {
                    let n = self.src.read_at(at + self.done, out)?;
                    if n == 0 {
                        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the file's data is past the end of the image"));
                    }
                    n
                }
                None => {
                    out.fill(0);
                    want
                }
            };
            self.done += n as u64;
            self.left -= n as u64;
            return Ok(n);
        }
    }
}

/// The image plus a budget for metadata reads: every directory and
/// descriptor fits in the image, so reading much more than its size means
/// a hostile image making us read the same bytes over and over.
struct Img {
    src: Arc<Source>,
    len: u64,
    budget: u64,
    /// Bytes mapped block by block (virtual and sparable partitions).
    map_budget: u64,
}

impl Img {
    fn new(src: Arc<Source>) -> Img {
        let len = src.len();
        let mut img = Img { src, len, budget: 0, map_budget: 0 };
        img.reset_budget();
        img
    }

    fn reset_budget(&mut self) {
        self.budget = self.len.saturating_mul(2).saturating_add(16 << 20);
        self.map_budget = 64 << 20;
    }

    fn read(&mut self, off: u64, len: u64) -> Result<Vec<u8>> {
        if off.checked_add(len).is_none_or(|e| e > self.len) {
            return Err(Error::Corrupt("disc image: structure past the end of the image".into()));
        }
        if len > self.budget {
            return Err(Error::Corrupt("disc image: too much metadata (looping structures?)".into()));
        }
        self.budget -= len;
        let mut buf = vec![0u8; len as usize];
        let mut done = 0usize;
        while done < buf.len() {
            let n = self.src.read_at(off + done as u64, &mut buf[done..])?;
            if n == 0 {
                return Err(Error::Corrupt("disc image: structure past the end of the image".into()));
            }
            done += n;
        }
        Ok(buf)
    }

    /// Like `read`, but outside the budget and without an error: probing.
    fn peek(&self, off: u64, len: usize) -> Option<Vec<u8>> {
        if off.checked_add(len as u64)? > self.len {
            return None;
        }
        let mut buf = vec![0u8; len];
        let mut done = 0usize;
        while done < len {
            match self.src.read_at(off + done as u64, &mut buf[done..]) {
                Ok(0) | Err(_) => return None,
                Ok(n) => done += n,
            }
        }
        Some(buf)
    }
}

// ---------------------------------------------------------------------------
// Little helpers that never panic: out-of-range fields read as zero, and the
// callers check lengths before trusting them.

fn le16(b: &[u8], o: usize) -> u16 {
    b.get(o..o.saturating_add(2)).and_then(|s| s.try_into().ok()).map(u16::from_le_bytes).unwrap_or(0)
}

fn le32(b: &[u8], o: usize) -> u32 {
    b.get(o..o.saturating_add(4)).and_then(|s| s.try_into().ok()).map(u32::from_le_bytes).unwrap_or(0)
}

fn le64(b: &[u8], o: usize) -> u64 {
    b.get(o..o.saturating_add(8)).and_then(|s| s.try_into().ok()).map(u64::from_le_bytes).unwrap_or(0)
}

fn byte(b: &[u8], o: usize) -> u8 {
    b.get(o).copied().unwrap_or(0)
}

fn utf16be(b: &[u8]) -> String {
    let units: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    String::from_utf16_lossy(&units)
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix seconds of a wall-clock time `offset_min` minutes east of UTC.
fn unix_time(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32, offset_min: i64) -> Option<i64> {
    if y == 0 || !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || s > 60 {
        return None;
    }
    Some(days_from_civil(y, mo, d) * 86_400 + h as i64 * 3600 + mi as i64 * 60 + s as i64 - offset_min * 60)
}

/// A file name component made safe for a path: never empty, never a
/// separator or a "." / ".." (the shared planner sanitises the rest).
fn clean_name(name: &str) -> String {
    let s: String = name.chars().map(|c| if matches!(c, '/' | '\\' | '\0') { '_' } else { c }).collect();
    match s.as_str() {
        "" | "." | ".." => "_".into(),
        _ => s,
    }
}

fn join(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}/{name}")
    }
}

fn too_many() -> Error {
    Error::Corrupt("disc image: too many entries".into())
}

// ---------------------------------------------------------------------------

mod iso9660 {
    //! ECMA-119 (ISO 9660), with Joliet names and the Rock Ridge (SUSP/RRIP)
    //! extensions.

    use super::*;

    const MAX_CE_HOPS: usize = 32;

    struct Vd {
        block: u64,
        root_lba: u64,
        root_len: u64,
        label: String,
    }

    /// The three trees an image can carry.
    struct Vds {
        pvd: Option<Vd>,
        joliet: Option<Vd>,
    }

    fn descriptors(img: &mut Img) -> Vds {
        let mut out = Vds { pvd: None, joliet: None };
        for sector in 16..16 + 64u64 {
            let Some(b) = img.peek(sector * ISO_SECTOR, ISO_SECTOR as usize) else { break };
            if b.get(1..6) != Some(b"CD001") {
                break;
            }
            let ty = byte(&b, 0);
            if ty == 255 {
                break;
            }
            let joliet = ty == 2 && matches!(b.get(88..91), Some(b"%/@" | b"%/C" | b"%/E"));
            if ty != 1 && !joliet {
                continue;
            }
            let block = le16(&b, 128) as u64;
            // Any power of two from 512 to 2048 per the standard; be a little lenient.
            if !block.is_power_of_two() || !(512..=8192).contains(&block) {
                continue;
            }
            let root = b.get(156..190).unwrap_or(&[]);
            let label_raw = b.get(40..72).unwrap_or(&[]);
            let label = if joliet { utf16be(label_raw) } else { String::from_utf8_lossy(label_raw).into_owned() };
            let vd = Vd { block, root_lba: le32(root, 2) as u64, root_len: le32(root, 10) as u64, label: label.trim_end_matches(['\0', ' ']).to_string() };
            if ty == 1 && out.pvd.is_none() {
                out.pvd = Some(vd);
            } else if joliet && out.joliet.is_none() {
                out.joliet = Some(vd);
            }
        }
        out
    }

    #[derive(Clone, Copy, PartialEq)]
    enum Names {
        Plain,
        Joliet,
        /// Rock Ridge, with the SUSP "bytes to skip" of each system use area.
        RockRidge(usize),
    }

    pub(super) fn read(img: &mut Img) -> Result<Tree> {
        let vds = descriptors(img);
        // In order of preference; a damaged tree falls back to the next one.
        let mut trees: Vec<(&Vd, Names)> = Vec::new();
        if let Some(p) = &vds.pvd {
            if let Some(skip) = rock_ridge(img, p) {
                trees.push((p, Names::RockRidge(skip)));
            }
        }
        if let Some(j) = &vds.joliet {
            trees.push((j, Names::Joliet));
        }
        if let Some(p) = &vds.pvd {
            trees.push((p, Names::Plain));
        }
        let mut err = Error::NotAnArchive;
        for (vd, names) in trees {
            let method = match names {
                Names::Plain => "ISO 9660",
                Names::Joliet => "Joliet",
                Names::RockRidge(_) => "Rock Ridge",
            };
            img.reset_budget();
            let mut w = Walker { img, block: vd.block, names, nodes: Vec::new(), visited: HashSet::new() };
            match w.dir(vd.root_lba, vd.root_len, "", 0) {
                Ok(_) => return Ok(Tree { nodes: w.nodes, label: Some(vd.label.clone()), method }),
                Err(e) => err = e,
            }
        }
        Err(err)
    }

    /// One directory record.
    struct Rec<'a> {
        lba: u64,
        ext_attr: u64,
        size: u64,
        date: Option<i64>,
        flags: u8,
        interleaved: bool,
        name: &'a [u8],
        sua: &'a [u8],
    }

    fn parse_rec(b: &[u8]) -> Option<Rec<'_>> {
        let len = byte(b, 0) as usize;
        if len < 34 || len > b.len() {
            return None;
        }
        let name_len = byte(b, 32) as usize;
        let name = b.get(33..33 + name_len)?;
        // The name is padded to an even length; the system use area follows.
        let sua_at = 33 + name_len + usize::from(name_len % 2 == 0);
        let sua = b.get(sua_at..len).unwrap_or(&[]);
        Some(Rec {
            lba: le32(b, 2) as u64,
            ext_attr: byte(b, 1) as u64,
            size: le32(b, 10) as u64,
            date: record_date(b.get(18..25).unwrap_or(&[])),
            flags: byte(b, 25),
            interleaved: byte(b, 26) != 0 || byte(b, 27) != 0,
            name,
            sua,
        })
    }

    /// The 7-byte directory record date: years since 1900, then a GMT
    /// offset in 15-minute steps.
    fn record_date(b: &[u8]) -> Option<i64> {
        if b.len() < 7 || b.get(1).copied() == Some(0) {
            return None;
        }
        let off = byte(b, 6) as i8 as i64;
        unix_time(1900 + byte(b, 0) as i64, byte(b, 1) as u32, byte(b, 2) as u32, byte(b, 3) as u32, byte(b, 4) as u32, byte(b, 5) as u32, off * 15)
    }

    /// The 17-byte "YYYYMMDDHHMMSScc" + offset form (Rock Ridge long TF).
    fn long_date(b: &[u8]) -> Option<i64> {
        let digits = b.get(..14)?;
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let n = |r: std::ops::Range<usize>| -> u32 { digits.get(r).and_then(|s| std::str::from_utf8(s).ok()).and_then(|s| s.parse().ok()).unwrap_or(0) };
        let off = byte(b, 16) as i8 as i64;
        unix_time(n(0..4) as i64, n(4..6), n(6..8), n(8..10), n(10..12), n(12..14), off * 15)
    }

    /// Rock Ridge is in use when the root's "." record starts its system use
    /// area with the SUSP "SP" entry and carries Rock Ridge entries.
    fn rock_ridge(img: &mut Img, vd: &Vd) -> Option<usize> {
        let first = img.peek(vd.root_lba.checked_mul(vd.block)?, 256)?;
        let rec = parse_rec(&first)?;
        let sp = rec.sua.get(..7)?;
        if sp.get(..2) != Some(b"SP") || sp.get(4..6) != Some(&[0xBE, 0xEF]) {
            return None;
        }
        let skip = byte(sp, 6) as usize;
        let sua = rec.sua.to_vec();
        let mut w = Walker { img, block: vd.block, names: Names::RockRidge(skip), nodes: Vec::new(), visited: HashSet::new() };
        let entries = w.susp(&sua, 0);
        entries.iter().any(|(sig, _)| matches!(sig, b"ER" | b"RR" | b"PX" | b"NM" | b"TF")).then_some(skip)
    }

    #[derive(Default)]
    struct Rr {
        name: Option<String>,
        mode: Option<u32>,
        mtime: Option<i64>,
        link: Option<String>,
        /// "CL": this file record stands for a directory moved elsewhere.
        child: Option<u64>,
        /// "RE": this directory was moved here; it's listed via its "CL".
        relocated: bool,
    }

    struct Walker<'a> {
        img: &'a mut Img,
        block: u64,
        names: Names,
        nodes: Vec<Node>,
        visited: HashSet<u64>,
    }

    impl Walker<'_> {
        fn push(&mut self, n: Node) -> Result<()> {
            if self.nodes.len() >= MAX_ENTRIES {
                return Err(too_many());
            }
            self.nodes.push(n);
            Ok(())
        }

        /// Lists one directory, recursing into its subdirectories. Returns
        /// how many entries it listed, and how many were relocated away.
        fn dir(&mut self, lba: u64, size: u64, prefix: &str, depth: usize) -> Result<(usize, usize)> {
            if depth > MAX_DEPTH || !self.visited.insert(lba) {
                return Ok((0, 0));
            }
            let at = lba.checked_mul(self.block).ok_or_else(|| Error::Corrupt("disc image: bad directory location".into()))?;
            let size = size.min(MAX_DIR_BYTES).min(self.img.len.saturating_sub(at));
            let data = self.img.read(at, size)?;
            let mut listed = 0;
            let mut relocated = 0;
            // Consecutive records of one multi-extent file.
            let mut multi: Option<(Vec<u8>, Node)> = None;
            let mut pos = 0usize;
            while pos < data.len() {
                let len = byte(&data, pos) as usize;
                // Records never cross a sector: zeros pad to the next one.
                if len < 34 {
                    pos = (pos / ISO_SECTOR as usize + 1) * ISO_SECTOR as usize;
                    continue;
                }
                let Some(rec) = data.get(pos..pos + len).and_then(parse_rec) else { break };
                pos += len;
                if rec.name == [0] || rec.name == [1] {
                    continue; // "." and ".."
                }
                // Associated files (old Mac resource forks) would collide with the real ones.
                if rec.flags & 0x04 != 0 {
                    continue;
                }
                let rr = match self.names {
                    Names::RockRidge(skip) => self.rock_ridge_fields(rec.sua, skip),
                    _ => Rr::default(),
                };
                if rr.relocated {
                    relocated += 1;
                    continue;
                }
                let name = clean_name(&match rr.name.clone() {
                    Some(n) => n,
                    None => self.plain_name(rec.name),
                });
                let path = join(prefix, &name);
                let mtime = rr.mtime.or(rec.date);
                let mode = rr.mode.map(|m| m & 0o7777);

                // A multi-extent file goes on until a record without the flag.
                if let Some((id, mut node)) = multi.take() {
                    if id == rec.name && rec.flags & 0x02 == 0 {
                        self.add_extent(&mut node, &rec);
                        if rec.flags & 0x80 != 0 {
                            multi = Some((id, node));
                        } else {
                            self.finish_file(node)?;
                            listed += 1;
                        }
                        continue;
                    }
                    // The final record never came; keep what there is.
                    self.finish_file(node)?;
                    listed += 1;
                }

                if rec.flags & 0x02 != 0 || rr.child.is_some() {
                    let (lba, size) = match rr.child {
                        Some(c) => match self.dot_record(c) {
                            Some(s) => (c, s),
                            None => continue,
                        },
                        None => (rec.lba.saturating_add(rec.ext_attr), rec.size),
                    };
                    self.push(Node::dir(path.clone(), mtime, mode))?;
                    listed += 1;
                    let at = self.nodes.len() - 1;
                    let (n, moved) = match self.dir(lba, size, &path, depth + 1) {
                        Ok(r) => r,
                        Err(e) if self.nodes.len() < MAX_ENTRIES => {
                            // One unreadable folder doesn't hide the rest.
                            self.push(Node::broken(join(&path, UNREADABLE), format!("{path}: {e}")))?;
                            (1, 0)
                        }
                        Err(e) => return Err(e),
                    };
                    // "rr_moved" only holds relocated folders, already listed where they belong.
                    if depth == 0 && n == 0 && moved > 0 && matches!(name.as_str(), "rr_moved" | ".rr_moved") {
                        self.nodes.remove(at);
                        listed -= 1;
                    }
                    continue;
                }

                if let Some(target) = rr.link {
                    self.push(Node { path, is_dir: false, size: target.len() as u64, modified: mtime, mode, is_symlink: true, data: Data::Inline(target.into_bytes()) })?;
                    listed += 1;
                    continue;
                }
                // Device nodes, fifos and sockets have no data worth a file.
                if let Some(m) = rr.mode {
                    if matches!(m & 0o170000, 0o010000 | 0o020000 | 0o060000 | 0o140000) {
                        continue;
                    }
                }
                let mut node = Node { path, is_dir: false, size: 0, modified: mtime, mode, is_symlink: false, data: Data::Pieces(Vec::new()) };
                self.add_extent(&mut node, &rec);
                if rec.flags & 0x80 != 0 {
                    multi = Some((rec.name.to_vec(), node));
                } else {
                    self.finish_file(node)?;
                    listed += 1;
                }
            }
            if let Some((_, node)) = multi {
                self.finish_file(node)?;
                listed += 1;
            }
            Ok((listed, relocated))
        }

        fn add_extent(&self, node: &mut Node, rec: &Rec) {
            if rec.interleaved {
                node.data = Data::Broken(format!("{}: interleaved files are not supported", node.path));
            }
            let at = rec.lba.saturating_add(rec.ext_attr).saturating_mul(self.block);
            if let Data::Pieces(p) = &mut node.data {
                if rec.size > 0 {
                    p.push(Piece { at: Some(at), len: rec.size });
                }
            }
            node.size = node.size.saturating_add(rec.size);
        }

        fn finish_file(&mut self, mut node: Node) -> Result<()> {
            // Every byte of an ISO 9660 file is recorded in the image.
            if let Data::Pieces(p) = &node.data {
                if p.iter().any(|p| p.at.is_some_and(|a| a.saturating_add(p.len) > self.img.len)) {
                    node.data = Data::Broken(format!("{}: the file's data is past the end of the image", node.path));
                }
            }
            self.push(node)
        }

        /// The size of a relocated directory, from its own "." record.
        fn dot_record(&mut self, lba: u64) -> Option<u64> {
            let b = self.img.peek(lba.checked_mul(self.block)?, 256)?;
            let rec = parse_rec(&b)?;
            (rec.name == [0]).then_some(rec.size)
        }

        fn plain_name(&self, raw: &[u8]) -> String {
            let mut s = match self.names {
                Names::Joliet => utf16be(raw),
                _ => raw.iter().map(|&c| c as char).collect(),
            };
            // "NAME.EXT;1": the version number is not part of the name.
            if let Some((stem, ver)) = s.rsplit_once(';') {
                if ver.bytes().all(|b| b.is_ascii_digit()) {
                    s = stem.to_string();
                }
            }
            // "README.": plain names always carry the dot.
            if self.names != Names::Joliet {
                while s.len() > 1 && s.ends_with('.') {
                    s.pop();
                }
            }
            s
        }

        /// The SUSP entries of one system use area, following "CE"
        /// continuation areas: (signature, entry data after the 4-byte header).
        fn susp(&mut self, sua: &[u8], skip: usize) -> Vec<([u8; 2], Vec<u8>)> {
            let mut out = Vec::new();
            let mut area = sua.get(skip..).unwrap_or(&[]).to_vec();
            for _ in 0..MAX_CE_HOPS {
                let mut next = None;
                let mut p = 0usize;
                while p + 4 <= area.len() {
                    let sig = [byte(&area, p), byte(&area, p + 1)];
                    let len = byte(&area, p + 2) as usize;
                    if len < 4 {
                        break;
                    }
                    let Some(body) = area.get(p + 4..p + len) else { break };
                    match &sig {
                        b"ST" => break,
                        b"CE" => next = Some((le32(body, 0) as u64, le32(body, 8) as u64, le32(body, 16) as u64)),
                        _ => out.push((sig, body.to_vec())),
                    }
                    p += len;
                }
                let Some((blk, off, len)) = next else { break };
                let Some(at) = blk.checked_mul(self.block).and_then(|a| a.checked_add(off)) else { break };
                match self.img.read(at, len.min(64 << 10)) {
                    Ok(a) => area = a,
                    Err(_) => break,
                }
            }
            out
        }

        fn rock_ridge_fields(&mut self, sua: &[u8], skip: usize) -> Rr {
            let mut rr = Rr::default();
            let mut name: Option<Vec<u8>> = None;
            // Link components, and whether the last one continues in the next "SL".
            let mut parts: Vec<String> = Vec::new();
            let mut cont = false;
            let mut has_link = false;
            for (sig, body) in self.susp(sua, skip) {
                match &sig {
                    b"NM" => {
                        let flags = byte(&body, 0);
                        // "." and ".." name themselves; "host name" means nothing to us.
                        if flags & 0x26 == 0 {
                            name.get_or_insert_with(Vec::new).extend_from_slice(body.get(1..).unwrap_or(&[]));
                        }
                    }
                    b"PX" => rr.mode = Some(le32(&body, 0)),
                    b"TF" => rr.mtime = tf_mtime(&body).or(rr.mtime),
                    b"SL" => {
                        has_link = true;
                        let mut p = 1usize;
                        while p + 2 <= body.len() {
                            let cflags = byte(&body, p);
                            let clen = byte(&body, p + 1) as usize;
                            let content = body.get(p + 2..p + 2 + clen).unwrap_or(&[]);
                            p += 2 + clen;
                            let text = if cflags & 0x02 != 0 {
                                ".".to_string()
                            } else if cflags & 0x04 != 0 {
                                "..".to_string()
                            } else if cflags & 0x08 != 0 {
                                String::new() // the root: the link starts with "/"
                            } else {
                                String::from_utf8_lossy(content).into_owned()
                            };
                            match parts.last_mut() {
                                Some(last) if cont => last.push_str(&text),
                                _ => parts.push(text),
                            }
                            cont = cflags & 0x01 != 0;
                        }
                    }
                    b"CL" => rr.child = Some(le32(&body, 0) as u64),
                    b"RE" => rr.relocated = true,
                    _ => {}
                }
            }
            rr.name = name.map(|n| String::from_utf8_lossy(&n).into_owned()).filter(|n| !n.is_empty());
            if has_link {
                let link = parts.join("/");
                rr.link = Some(if link.is_empty() && parts.len() == 1 { "/".into() } else { link });
            }
            rr
        }
    }

    /// The modification time of a Rock Ridge "TF" entry.
    fn tf_mtime(body: &[u8]) -> Option<i64> {
        let flags = byte(body, 0);
        let size = if flags & 0x80 != 0 { 17 } else { 7 };
        // Stamps follow in flag order: creation, modification, access, …
        if flags & 0x02 == 0 {
            return None;
        }
        let k = usize::from(flags & 0x01 != 0);
        let stamp = body.get(1 + k * size..1 + (k + 1) * size)?;
        if size == 17 {
            long_date(stamp)
        } else {
            record_date(stamp)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn dates() {
            // 2024-02-29 12:00:00 at GMT+1 (4 × 15 min)
            let d = [124, 2, 29, 12, 0, 0, 4];
            assert_eq!(record_date(&d), Some(1_709_204_400));
            assert_eq!(long_date(b"2024022912000000\x04"), Some(1_709_204_400));
            assert_eq!(record_date(&[0; 7]), None);
        }

        #[test]
        fn records_never_panic() {
            for len in 0..80u8 {
                let mut b = vec![0xFFu8; 80];
                b[0] = len;
                let _ = parse_rec(&b);
                b[32] = 0;
                let _ = parse_rec(&b);
            }
        }
    }
}

// ---------------------------------------------------------------------------

mod udf {
    //! ECMA-167 / OSTA UDF 1.02–2.60: the anchor, the volume descriptor
    //! sequence, partition maps (physical, sparable, virtual, metadata), the
    //! file set, file entries and file identifier descriptors.

    use super::*;

    const TAG_PVD: u16 = 1;
    const TAG_AVDP: u16 = 2;
    const TAG_PD: u16 = 5;
    const TAG_LVD: u16 = 6;
    const TAG_TD: u16 = 8;
    const TAG_FSD: u16 = 256;
    const TAG_FID: u16 = 257;
    const TAG_AED: u16 = 258;
    const TAG_IE: u16 = 259;
    const TAG_FE: u16 = 261;
    const TAG_EFE: u16 = 266;

    const FT_DIR: u8 = 4;
    const FT_SYMLINK: u8 = 12;
    const FT_VAT20: u8 = 248;

    /// The Volume Recognition Sequence holds an "NSR02"/"NSR03" descriptor.
    pub(super) fn has_vrs(img: &mut Img) -> bool {
        for i in 0..64u64 {
            let Some(b) = img.peek(32768 + i * 2048, 6) else { return false };
            match b.get(1..6) {
                Some(b"NSR02" | b"NSR03") => return true,
                Some(b"CD001" | b"BEA01" | b"TEA01" | b"BOOT2" | b"CDW02") => {}
                _ => {
                    // Blocks larger than 2048 space the descriptors out; zeros in between.
                    if b.iter().any(|&x| x != 0) {
                        return false;
                    }
                }
            }
        }
        false
    }

    /// CRC-ITU-T (polynomial 0x1021, initial 0), as descriptor tags use.
    fn crc16(data: &[u8]) -> u16 {
        let mut crc = 0u16;
        for &b in data {
            crc ^= (b as u16) << 8;
            for _ in 0..8 {
                crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
            }
        }
        crc
    }

    /// Checks a descriptor tag (checksum, CRC, location); returns its id.
    fn tag(b: &[u8], location: Option<u32>) -> Option<u16> {
        let head = b.get(..16)?;
        let sum = head.iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, &x)| a.wrapping_add(x));
        if sum != byte(head, 4) {
            return None;
        }
        if location.is_some_and(|l| l != le32(head, 12)) {
            return None;
        }
        let crc_len = le16(head, 10) as usize;
        if let Some(body) = b.get(16..16 + crc_len) {
            if crc16(body) != le16(head, 8) {
                return None;
            }
        }
        Some(le16(head, 0))
    }

    /// OSTA Compressed Unicode: 8 bits per character, or UTF-16BE.
    fn cs0(b: &[u8]) -> String {
        let rest = b.get(1..).unwrap_or(&[]);
        match b.first() {
            Some(8 | 254) => rest.iter().map(|&c| c as char).collect(),
            Some(16 | 255) => utf16be(rest),
            _ => String::new(),
        }
    }

    /// A fixed-size "dstring": its last byte is the used length.
    fn dstring(b: &[u8]) -> String {
        let Some((&n, body)) = b.split_last() else { return String::new() };
        cs0(body.get(..(n as usize).min(body.len())).unwrap_or(&[])).trim_end_matches(['\0', ' ']).to_string()
    }

    /// A 12-byte timestamp: type and offset, then the wall-clock fields.
    fn timestamp(b: &[u8]) -> Option<i64> {
        if b.len() < 12 {
            return None;
        }
        let tz = le16(b, 0);
        let mut off = (tz & 0x0FFF) as i64;
        if off & 0x800 != 0 {
            off -= 0x1000;
        }
        // Type 1 is local time with an offset; -2047 means "offset unknown".
        let off = if tz >> 12 == 1 && off != -2047 { off } else { 0 };
        unix_time(le16(b, 2) as i16 as i64, byte(b, 4) as u32, byte(b, 5) as u32, byte(b, 6) as u32, byte(b, 7) as u32, byte(b, 8) as u32, off)
    }

    /// A long_ad's location: (partition reference, logical block).
    fn lb_addr(b: &[u8], o: usize) -> (u16, u32) {
        (le16(b, o + 4), le32(b, o))
    }

    enum Part {
        Physical {
            start: u64,
        },
        /// Packet-written rewritable media: defective packets moved elsewhere.
        Sparable {
            start: u64,
            packet: u32,
            map: HashMap<u32, u32>,
        },
        /// Write-once media: logical blocks go through the VAT.
        Virtual {
            start: u64,
            vat: Vec<u32>,
        },
        /// UDF 2.50+: metadata lives inside a file of the physical partition.
        Metadata {
            pieces: Vec<Piece>,
        },
    }

    struct Fe {
        file_type: u8,
        ad_type: u8,
        size: u64,
        mtime: Option<i64>,
        /// The partition of the entry itself, which short_ads refer to.
        part: u16,
        /// The allocation descriptors, or the data itself when embedded.
        ads: Vec<u8>,
    }

    struct Udf<'a> {
        img: &'a mut Img,
        bs: u64,
        parts: Vec<Part>,
        nodes: Vec<Node>,
        visited: HashSet<(u16, u32)>,
        /// Zeros we agreed to hand out for unrecorded extents.
        zero_budget: u64,
    }

    pub(super) fn read(img: &mut Img) -> Result<Tree> {
        let (bs, avdp) = anchor(img).ok_or_else(|| Error::Corrupt("UDF: no anchor volume descriptor".into()))?;
        let main = (le32(&avdp, 20) as u64, le32(&avdp, 16) as u64);
        let reserve = (le32(&avdp, 28) as u64, le32(&avdp, 24) as u64);
        let vds = match volume_descriptors(img, bs, main) {
            Ok(v) => v,
            Err(_) => volume_descriptors(img, bs, reserve)?,
        };
        let zero_budget = img.len.saturating_mul(16).max(1 << 30);
        let mut u = Udf { img, bs, parts: Vec::new(), nodes: Vec::new(), visited: HashSet::new(), zero_budget };
        u.load_partitions(&vds)?;
        let (fsd_part, fsd_block) = lb_addr(&vds.lvd, 252);
        let fsd = u.read_block(fsd_part, fsd_block)?;
        if tag(&fsd, Some(fsd_block)) != Some(TAG_FSD) {
            return Err(Error::Corrupt("UDF: no file set descriptor".into()));
        }
        let (root_part, root_block) = lb_addr(&fsd, 404);
        let root = u.read_fe(root_part, root_block)?;
        u.visited.insert((root_part, root_block));
        u.dir(&root, "", 0)?;
        let label = Some(dstring(vds.lvd.get(84..212).unwrap_or(&[]))).filter(|l| !l.is_empty()).or(vds.pvd.as_deref().map(|p| dstring(p.get(24..56).unwrap_or(&[]))));
        Ok(Tree { nodes: u.nodes, label, method: "UDF" })
    }

    /// Finds the Anchor Volume Descriptor Pointer and with it the block size.
    fn anchor(img: &mut Img) -> Option<(u64, Vec<u8>)> {
        for bs in [2048u64, 512, 4096, 1024] {
            let blocks = img.len / bs;
            if blocks < 257 {
                continue;
            }
            for loc in [256, blocks - 1, blocks - 257] {
                let Some(b) = img.peek(loc * bs, bs as usize) else { continue };
                if u32::try_from(loc).ok().and_then(|l| tag(&b, Some(l))) == Some(TAG_AVDP) {
                    return Some((bs, b));
                }
            }
        }
        None
    }

    struct Vds {
        pvd: Option<Vec<u8>>,
        lvd: Vec<u8>,
        /// Partition number → start sector.
        partitions: HashMap<u16, u64>,
    }

    /// Reads one volume descriptor sequence, keeping the prevailing
    /// (highest sequence number) copy of each descriptor.
    fn volume_descriptors(img: &mut Img, bs: u64, (loc, len): (u64, u64)) -> Result<Vds> {
        let mut pvd: Option<(u32, Vec<u8>)> = None;
        let mut lvd: Option<(u32, Vec<u8>)> = None;
        let mut parts: HashMap<u16, (u32, u64)> = HashMap::new();
        for i in 0..(len / bs).clamp(1, 512) {
            let sector = loc + i;
            let Some(b) = img.peek(sector * bs, bs as usize) else { break };
            let Some(id) = u32::try_from(sector).ok().and_then(|s| tag(&b, Some(s))) else { break };
            let seq = le32(&b, 16);
            match id {
                TAG_PVD if pvd.as_ref().is_none_or(|(s, _)| seq >= *s) => pvd = Some((seq, b)),
                TAG_LVD if lvd.as_ref().is_none_or(|(s, _)| seq >= *s) => lvd = Some((seq, b)),
                TAG_PD => {
                    let num = le16(&b, 22);
                    if parts.get(&num).is_none_or(|(s, _)| seq >= *s) {
                        parts.insert(num, (seq, le32(&b, 188) as u64));
                    }
                }
                TAG_TD | 0 => break,
                _ => {}
            }
        }
        let lvd = lvd.ok_or_else(|| Error::Corrupt("UDF: no logical volume descriptor".into()))?.1;
        if le32(&lvd, 212) as u64 != bs {
            return Err(Error::Unsupported(format!("UDF with {}-byte logical blocks on {bs}-byte sectors", le32(&lvd, 212))));
        }
        if parts.is_empty() {
            return Err(Error::Corrupt("UDF: no partition descriptor".into()));
        }
        Ok(Vds { pvd: pvd.map(|p| p.1), lvd, partitions: parts.into_iter().map(|(k, (_, s))| (k, s)).collect() })
    }

    impl Udf<'_> {
        fn load_partitions(&mut self, vds: &Vds) -> Result<()> {
            let lvd = &vds.lvd;
            let table_len = le32(lvd, 264) as usize;
            let count = le32(lvd, 268) as usize;
            let table = lvd.get(440..440usize.saturating_add(table_len)).unwrap_or(&[]);
            let partition = |num: u16| vds.partitions.get(&num).copied().ok_or_else(|| Error::Corrupt(format!("UDF: partition {num} is not described")));
            // Metadata maps need the others in place to read their file.
            let mut pending_meta = Vec::new();
            let mut p = 0usize;
            for _ in 0..count.min(64) {
                let ty = byte(table, p);
                let len = byte(table, p + 1) as usize;
                let Some(m) = table.get(p..p + len) else { break };
                if len < 2 {
                    break;
                }
                p += len;
                match ty {
                    1 => {
                        let start = partition(le16(m, 4))?;
                        self.parts.push(Part::Physical { start });
                    }
                    2 => {
                        let ident = m.get(5..28).unwrap_or(&[]);
                        let start = partition(le16(m, 38))?;
                        if ident.starts_with(b"*UDF Metadata Partition") {
                            pending_meta.push((self.parts.len(), start, le32(m, 40), le32(m, 44)));
                            self.parts.push(Part::Physical { start });
                        } else if ident.starts_with(b"*UDF Sparable Partition") {
                            let part = self.sparable(start, m);
                            self.parts.push(part);
                        } else if ident.starts_with(b"*UDF Virtual Partition") {
                            // Without a VAT, reading the blocks as they are is the best guess.
                            let part = match self.vat(start) {
                                Some(vat) => Part::Virtual { start, vat },
                                None => Part::Physical { start },
                            };
                            self.parts.push(part);
                        } else {
                            return Err(Error::Unsupported(format!("UDF partition map {}", String::from_utf8_lossy(ident).trim_end_matches('\0'))));
                        }
                    }
                    _ => break,
                }
            }
            if self.parts.is_empty() {
                return Err(Error::Corrupt("UDF: no partition maps".into()));
            }
            for (index, start, main, mirror) in pending_meta {
                let pieces = match self.physical_file(start, main) {
                    Ok(p) => p,
                    Err(_) => self.physical_file(start, mirror)?,
                };
                if let Some(slot) = self.parts.get_mut(index) {
                    *slot = Part::Metadata { pieces };
                }
            }
            Ok(())
        }

        /// The pieces of a file whose entry sits in a physical partition
        /// (the metadata file, the VAT), whatever the partition maps say.
        fn physical_file(&mut self, start: u64, block: u32) -> Result<Vec<Piece>> {
            let saved = std::mem::replace(&mut self.parts, vec![Part::Physical { start }]);
            let res = self.read_fe(0, block).and_then(|fe| self.pieces(&fe).map(|p| (fe, p)));
            self.parts = saved;
            let (fe, pieces) = res?;
            if fe.ad_type == 3 {
                return Err(Error::Corrupt("UDF: embedded metadata file".into()));
            }
            Ok(pieces)
        }

        fn sparable(&mut self, start: u64, m: &[u8]) -> Part {
            let packet = le16(m, 40) as u32;
            let tables = byte(m, 42) as usize;
            let size = (le32(m, 44) as u64).clamp(64, 1 << 20);
            let mut map = HashMap::new();
            for k in 0..tables.min(4) {
                let loc = le32(m, 48 + 4 * k) as u64;
                let Some(b) = loc.checked_mul(self.bs).and_then(|at| self.img.peek(at, size as usize)) else { continue };
                if tag(&b, None) != Some(0) || !b.get(17..35).is_some_and(|s| s.starts_with(b"*UDF Sparing Table")) {
                    continue;
                }
                for i in 0..le16(&b, 48) as usize {
                    let (orig, mapped) = (le32(&b, 56 + 8 * i), le32(&b, 60 + 8 * i));
                    if orig < 0xFFFF_FFF0 {
                        map.insert(orig, mapped);
                    }
                }
                break;
            }
            if map.is_empty() || packet == 0 {
                Part::Physical { start }
            } else {
                Part::Sparable { start, packet, map }
            }
        }

        /// Finds the Virtual Allocation Table: its file entry is the last
        /// block written, near the end of the image.
        fn vat(&mut self, start: u64) -> Option<Vec<u32>> {
            let last = (self.img.len / self.bs).checked_sub(1)?;
            for sector in (last.saturating_sub(8)..=last).rev() {
                let Some(block) = sector.checked_sub(start).and_then(|b| u32::try_from(b).ok()) else { continue };
                let saved = std::mem::replace(&mut self.parts, vec![Part::Physical { start }]);
                let res = self.read_fe(0, block).and_then(|fe| {
                    let data = self.file_bytes(&fe, 64 << 20)?;
                    Ok((fe.file_type, data))
                });
                self.parts = saved;
                let Ok((ft, data)) = res else { continue };
                let entries = if ft == FT_VAT20 {
                    data.get(le16(&data, 0) as usize..)?
                } else if data.len() >= 36 && data.get(data.len() - 36..).is_some_and(|t| t.get(1..23) == Some(&b"*UDF Virtual Alloc Tbl"[..])) {
                    data.get(..data.len() - 36)?
                } else {
                    continue;
                };
                return Some(entries.chunks_exact(4).map(|c| le32(c, 0)).collect());
            }
            None
        }

        /// Image pieces of `len` bytes from a logical block of a partition.
        fn map(&mut self, part: u16, block: u32, len: u64, out: &mut Vec<Piece>) -> Result<()> {
            let bs = self.bs;
            let bad = || Error::Corrupt(format!("UDF: block {block} of partition {part} is out of range"));
            match self.parts.get(part as usize).ok_or_else(bad)? {
                Part::Physical { start } => {
                    let at = start.checked_add(block as u64).and_then(|b| b.checked_mul(bs)).ok_or_else(bad)?;
                    push_piece(out, Piece { at: Some(at), len });
                }
                Part::Metadata { pieces } => {
                    let off = (block as u64).checked_mul(bs).ok_or_else(bad)?;
                    slice_pieces(pieces, off, len, out).ok_or_else(bad)?;
                }
                Part::Sparable { start, packet, map } => {
                    let (start, packet) = (*start, *packet);
                    let mut left = len;
                    let mut b = block as u64;
                    while left > 0 {
                        if self.img.map_budget < bs {
                            return Err(Error::Corrupt("UDF: too many blocks to map".into()));
                        }
                        self.img.map_budget -= bs;
                        let n = left.min(bs);
                        let bb = u32::try_from(b).map_err(|_| bad())?;
                        let base = bb - bb % packet;
                        let sector = match map.get(&base) {
                            Some(m) => *m as u64 + (bb % packet) as u64,
                            None => start + b,
                        };
                        push_piece(out, Piece { at: Some(sector * bs), len: n });
                        left -= n;
                        b += 1;
                    }
                }
                Part::Virtual { start, vat } => {
                    let start = *start;
                    let mut left = len;
                    let mut b = block as usize;
                    while left > 0 {
                        if self.img.map_budget < bs {
                            return Err(Error::Corrupt("UDF: too many blocks to map".into()));
                        }
                        self.img.map_budget -= bs;
                        let n = left.min(bs);
                        let v = *vat.get(b).filter(|v| **v != u32::MAX).ok_or_else(bad)?;
                        push_piece(out, Piece { at: Some((start + v as u64) * bs), len: n });
                        left -= n;
                        b += 1;
                    }
                }
            }
            Ok(())
        }

        fn read_block(&mut self, part: u16, block: u32) -> Result<Vec<u8>> {
            let mut pieces = Vec::new();
            self.map(part, block, self.bs, &mut pieces)?;
            let mut out = Vec::with_capacity(self.bs as usize);
            for p in pieces {
                match p.at {
                    Some(at) => out.extend(self.img.read(at, p.len)?),
                    None => out.resize(out.len() + p.len as usize, 0),
                }
            }
            Ok(out)
        }

        /// Reads a (extended) file entry, following indirect entries.
        fn read_fe(&mut self, mut part: u16, mut block: u32) -> Result<Fe> {
            for _ in 0..16 {
                let b = self.read_block(part, block)?;
                match tag(&b, Some(block)) {
                    Some(TAG_IE) => {
                        (part, block) = lb_addr(&b, 36 + 4);
                        continue;
                    }
                    Some(id @ (TAG_FE | TAG_EFE)) => {
                        // Strategy 4096: a newer entry may follow, linked by an indirect entry.
                        if le16(&b, 20) == 4096 {
                            if let Some(next) = block.checked_add(1) {
                                if let Ok(nb) = self.read_block(part, next) {
                                    if tag(&nb, Some(next)) == Some(TAG_IE) {
                                        (part, block) = lb_addr(&nb, 36 + 4);
                                        continue;
                                    }
                                }
                            }
                        }
                        return parse_fe(&b, id == TAG_EFE, part);
                    }
                    _ => return Err(Error::Corrupt(format!("UDF: no file entry at block {block}"))),
                }
            }
            Err(Error::Corrupt("UDF: too many indirect entries".into()))
        }

        /// The extents of a file: (partition, block, length, extent type).
        fn extents(&mut self, fe: &Fe) -> Result<Vec<(u16, u32, u32, u8)>> {
            let mut out = Vec::new();
            let mut buf = fe.ads.clone();
            let step = match fe.ad_type {
                0 => 8,
                1 => 16,
                2 => 20,
                t => return Err(Error::Unsupported(format!("UDF allocation descriptor type {t}"))),
            };
            for _ in 0..4096 {
                let mut next = None;
                for ad in buf.chunks_exact(step) {
                    let raw = le32(ad, 0);
                    let (len, kind) = (raw & 0x3FFF_FFFF, (raw >> 30) as u8);
                    if len == 0 {
                        break;
                    }
                    let (part, block) = match fe.ad_type {
                        0 => (fe.part, le32(ad, 4)),
                        1 => lb_addr(ad, 4),
                        _ => lb_addr(ad, 12),
                    };
                    if kind == 3 {
                        next = Some((part, block));
                        break;
                    }
                    if out.len() >= MAX_EXTENTS {
                        return Err(Error::Corrupt("UDF: too many extents".into()));
                    }
                    out.push((part, block, len, kind));
                }
                let Some((part, block)) = next else { return Ok(out) };
                // The list goes on in an allocation extent descriptor.
                let b = self.read_block(part, block)?;
                if tag(&b, Some(block)) != Some(TAG_AED) {
                    return Err(Error::Corrupt("UDF: bad allocation extent".into()));
                }
                let l = le32(&b, 20) as usize;
                buf = b.get(24..24usize.saturating_add(l)).ok_or_else(|| Error::Corrupt("UDF: bad allocation extent".into()))?.to_vec();
            }
            Err(Error::Corrupt("UDF: too many allocation extents".into()))
        }

        /// Image pieces of a non-embedded file, cut to its size.
        fn pieces(&mut self, fe: &Fe) -> Result<Vec<Piece>> {
            let mut out = Vec::new();
            let mut total = 0u64;
            for (part, block, len, kind) in self.extents(fe)? {
                if total >= fe.size {
                    break;
                }
                let len = (len as u64).min(fe.size - total);
                if kind == 0 {
                    self.map(part, block, len, &mut out)?;
                } else {
                    if len > self.zero_budget {
                        return Err(Error::Corrupt("UDF: implausibly large unrecorded extent".into()));
                    }
                    self.zero_budget -= len;
                    push_piece(&mut out, Piece { at: None, len });
                }
                total += len;
            }
            let recorded: u64 = out.iter().filter(|p| p.at.is_some()).map(|p| p.len).sum();
            if recorded > self.img.len {
                return Err(Error::Corrupt("UDF: a file is larger than the image".into()));
            }
            Ok(out)
        }

        /// A whole small file in memory (directories, links, the VAT).
        fn file_bytes(&mut self, fe: &Fe, cap: u64) -> Result<Vec<u8>> {
            if fe.size > cap {
                return Err(Error::Corrupt("UDF: implausibly large directory".into()));
            }
            if fe.ad_type == 3 {
                return Ok(fe.ads.get(..fe.size as usize).unwrap_or(&fe.ads).to_vec());
            }
            let mut out = Vec::new();
            for p in self.pieces(fe)? {
                match p.at {
                    Some(at) => out.extend(self.img.read(at, p.len)?),
                    None => out.resize(out.len() + p.len as usize, 0),
                }
            }
            Ok(out)
        }

        fn push(&mut self, n: Node) -> Result<()> {
            if self.nodes.len() >= MAX_ENTRIES {
                return Err(too_many());
            }
            self.nodes.push(n);
            Ok(())
        }

        fn dir(&mut self, fe: &Fe, prefix: &str, depth: usize) -> Result<()> {
            let data = self.file_bytes(fe, MAX_DIR_BYTES)?;
            let mut pos = 0usize;
            while pos + 38 <= data.len() {
                let Some(fid) = data.get(pos..) else { break };
                if tag(fid, None) != Some(TAG_FID) {
                    break;
                }
                let chars = byte(fid, 18);
                let name_len = byte(fid, 19) as usize;
                let iu_len = le16(fid, 36) as usize;
                let total = (38 + iu_len + name_len + 3) & !3;
                let Some(name) = fid.get(38 + iu_len..38 + iu_len + name_len) else { break };
                let (part, block) = lb_addr(fid, 24);
                pos += total;
                // Deleted entries and the parent link are not files.
                if chars & 0x0C != 0 {
                    continue;
                }
                let path = join(prefix, &clean_name(&cs0(name)));
                let fe = match self.read_fe(part, block) {
                    Ok(fe) => fe,
                    Err(e) => {
                        self.push(Node::broken(path.clone(), format!("{path}: {e}")))?;
                        continue;
                    }
                };
                if fe.file_type == FT_DIR || chars & 0x02 != 0 {
                    self.push(Node::dir(path.clone(), fe.mtime, None))?;
                    // Hard-linked or looping folders are listed once.
                    if depth < MAX_DEPTH && self.visited.insert((part, block)) {
                        if let Err(e) = self.dir(&fe, &path, depth + 1) {
                            if self.nodes.len() >= MAX_ENTRIES {
                                return Err(e);
                            }
                            // One unreadable folder doesn't hide the rest.
                            self.push(Node::broken(join(&path, UNREADABLE), format!("{path}: {e}")))?;
                        }
                    }
                    continue;
                }
                // Device nodes, fifos and sockets have no data worth a file.
                if matches!(fe.file_type, 6 | 7 | 9 | 10) {
                    continue;
                }
                let node = self.file_node(path, &fe);
                self.push(node)?;
            }
            Ok(())
        }

        fn file_node(&mut self, path: String, fe: &Fe) -> Node {
            if fe.file_type == FT_SYMLINK {
                return match self.file_bytes(fe, MAX_LINK_BYTES) {
                    Ok(b) => {
                        let target = link_target(&b);
                        Node { path, is_dir: false, size: target.len() as u64, modified: fe.mtime, mode: None, is_symlink: true, data: Data::Inline(target.into_bytes()) }
                    }
                    Err(e) => Node::broken(path.clone(), format!("{path}: {e}")),
                };
            }
            let data = if fe.ad_type == 3 {
                match fe.ads.get(..usize::try_from(fe.size).unwrap_or(usize::MAX)) {
                    Some(d) => Ok(Data::Inline(d.to_vec())),
                    None => Err(Error::Corrupt("UDF: embedded data shorter than the file".into())),
                }
            } else {
                self.pieces(fe).map(Data::Pieces)
            };
            match data {
                // Unix modes are left out: Windows-made discs carry arbitrary ones.
                Ok(data) => Node { path, is_dir: false, size: fe.size, modified: fe.mtime, mode: None, is_symlink: false, data },
                Err(e) => Node { size: fe.size, modified: fe.mtime, ..Node::broken(path.clone(), format!("{path}: {e}")) },
            }
        }
    }

    fn parse_fe(b: &[u8], extended: bool, part: u16) -> Result<Fe> {
        let base = if extended { 216 } else { 176 };
        let ea = le32(b, base - 8) as usize;
        let ad = le32(b, base - 4) as usize;
        let ads = base.checked_add(ea).and_then(|s| Some((s, s.checked_add(ad)?))).and_then(|(s, e)| b.get(s..e)).ok_or_else(|| Error::Corrupt("UDF: bad file entry".into()))?;
        Ok(Fe {
            file_type: byte(b, 27),
            ad_type: (le16(b, 34) & 7) as u8,
            size: le64(b, 56),
            mtime: timestamp(b.get(if extended { 92..104 } else { 84..96 }).unwrap_or(&[])),
            part,
            ads: ads.to_vec(),
        })
    }

    /// A symbolic link's path components (ECMA-167 4/14.16) as a path.
    fn link_target(b: &[u8]) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut absolute = false;
        let mut p = 0usize;
        while p + 4 <= b.len() {
            let ty = byte(b, p);
            let len = byte(b, p + 1) as usize;
            let ident = b.get(p + 4..p + 4 + len).unwrap_or(&[]);
            p += 4 + len;
            match ty {
                1 | 2 => {
                    absolute = true;
                    parts.clear();
                }
                3 => parts.push("..".into()),
                4 => parts.push(".".into()),
                5 => parts.push(cs0(ident)),
                _ => {}
            }
        }
        let joined = parts.join("/");
        if absolute {
            format!("/{joined}")
        } else {
            joined
        }
    }

    /// Appends a piece, merging it with the previous one when contiguous.
    fn push_piece(out: &mut Vec<Piece>, p: Piece) {
        if p.len == 0 {
            return;
        }
        if let Some(last) = out.last_mut() {
            let joins = match (last.at, p.at) {
                (Some(a), Some(b)) => a.checked_add(last.len) == Some(b),
                (None, None) => true,
                _ => false,
            };
            if joins {
                last.len += p.len;
                return;
            }
        }
        out.push(p);
    }

    /// The image pieces behind `len` bytes at `off` of a file made of `pieces`.
    fn slice_pieces(pieces: &[Piece], mut off: u64, mut len: u64, out: &mut Vec<Piece>) -> Option<()> {
        for p in pieces {
            if len == 0 {
                break;
            }
            if off >= p.len {
                off -= p.len;
                continue;
            }
            let n = (p.len - off).min(len);
            push_piece(out, Piece { at: p.at.map(|a| a + off), len: n });
            len -= n;
            off = 0;
        }
        (len == 0).then_some(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn crc_matches_the_standard_example() {
            // ECMA-167 1/7.2.6: CRC of bytes 70 6A 77 is 0x3299.
            assert_eq!(crc16(&[0x70, 0x6A, 0x77]), 0x3299);
        }

        #[test]
        fn compressed_unicode() {
            assert_eq!(cs0(b"\x08hola"), "hola");
            assert_eq!(cs0(b"\x10\x00\xe9\x30\xc6"), "éテ");
            assert_eq!(cs0(b"\x10\x00"), "");
            assert_eq!(cs0(b""), "");
            assert_eq!(dstring(b"\x08AB\0\0\x03"), "AB");
            assert_eq!(dstring(b"\x08AB\0\0\xff"), "AB\0\0".trim_end_matches('\0'));
        }

        #[test]
        fn links() {
            assert_eq!(link_target(b"\x02\0\0\0\x05\x04\0\0\x08usr\x05\x04\0\0\x08bin"), "/usr/bin");
            assert_eq!(link_target(b"\x03\0\0\0\x05\x02\0\0\x08a"), "../a");
        }

        #[test]
        fn slicing() {
            let ps = [Piece { at: Some(100), len: 10 }, Piece { at: Some(500), len: 10 }];
            let mut out = Vec::new();
            slice_pieces(&ps, 5, 10, &mut out).unwrap();
            assert_eq!(out, [Piece { at: Some(105), len: 5 }, Piece { at: Some(500), len: 5 }]);
            assert!(slice_pieces(&ps, 15, 10, &mut Vec::new()).is_none());
        }

        #[test]
        fn timestamps() {
            // 2024-02-29 12:00:00 local, UTC+60 min, type 1
            let mut t = [0u8; 12];
            t[..2].copy_from_slice(&(0x1000u16 | 60).to_le_bytes());
            t[2..4].copy_from_slice(&2024u16.to_le_bytes());
            t[4..9].copy_from_slice(&[2, 29, 12, 0, 0]);
            assert_eq!(timestamp(&t), Some(1_709_204_400));
        }
    }
}
