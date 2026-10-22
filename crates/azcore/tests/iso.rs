//! Disc images: ISO 9660, Joliet, Rock Ridge and UDF.
//!
//! The committed fixtures (tests/fixtures/iso, rebuilt by make.sh) run
//! everywhere; images built with genisoimage / xorriso run when those tools
//! are installed. Hand-made images cover what the tools can't make small:
//! multi-extent files and a UDF 2.60 metadata partition. A fuzz loop checks
//! that damaged images fail cleanly.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use azcore::{Archive, ExtractOptions, Format, Overwrite, Progress};

/// 2024-02-29 12:00:00 UTC, the time make.sh gives every file.
const STAMP: i64 = 1_709_208_000;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/iso").join(name)
}

fn have(tool: &str) -> bool {
    let found = Command::new(tool).arg("--version").output().is_ok();
    if !found {
        eprintln!("note: {tool} is not installed; skipping the images it builds");
    }
    found
}

/// relative path → contents (None for folders, "-> target" for links)
fn snapshot(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let path = e.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.insert(rel, Some(format!("-> {}", fs::read_link(&path).unwrap().to_string_lossy()).into_bytes()));
            } else if meta.is_dir() {
                out.insert(rel, None);
                walk(base, &path, out);
            } else {
                out.insert(rel, Some(fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Opens, tests and extracts an image; returns the archive and what came out.
fn extract(image: &Path) -> (Archive, BTreeMap<String, Option<Vec<u8>>>) {
    let mut a = Archive::open(image, None).unwrap_or_else(|e| panic!("{}: {e}", image.display()));
    assert_eq!(a.format(), Format::Iso);
    for (i, e) in a.entries().iter().enumerate() {
        assert_eq!(e.index, i);
        assert!(!e.path.is_empty() && !e.path.starts_with('/') && !e.path.ends_with('/'), "{:?}", e.path);
    }
    let t = a.test(&Progress::new()).unwrap();
    assert!(t.failed.is_empty(), "{:?}", t.failed);
    let out = tempfile::tempdir().unwrap();
    let r = a.extract(&ExtractOptions { dest: out.path().to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    // Links are only created on Unix; elsewhere they are skipped with a warning.
    let warnings: Vec<&String> = r.warnings.iter().filter(|w| cfg!(unix) || !w.contains("was not created")).collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    (a, snapshot(out.path()))
}

/// Compares two trees, naming the paths that differ instead of dumping bytes.
#[track_caller]
fn same_tree(got: &BTreeMap<String, Option<Vec<u8>>>, want: &BTreeMap<String, Option<Vec<u8>>>) {
    let diff: Vec<String> = got
        .keys()
        .chain(want.keys())
        .filter(|k| got.get(*k) != want.get(*k))
        .map(|k| format!("{k}: got {:?}, want {:?}", got.get(k).map(|v| v.as_ref().map(Vec::len)), want.get(k).map(|v| v.as_ref().map(Vec::len))))
        .collect();
    assert!(diff.is_empty(), "{diff:#?}");
}

fn method(a: &Archive) -> &str {
    a.entries().iter().find(|e| !e.is_dir).and_then(|e| e.method.as_deref()).unwrap_or("")
}

fn data_bin() -> Vec<u8> {
    (0..5000u32).map(|i| ((i * 7 + 3) % 251) as u8).collect()
}

/// The tree make.sh puts in every image, with `names` mapping its paths.
fn basic(names: impl Fn(&str) -> String) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut m = BTreeMap::new();
    m.insert(names("readme.txt"), Some(b"Astra Zip ISO\n".to_vec()));
    m.insert(names("noext"), Some(b"sin extension\n".to_vec()));
    m.insert(names("docs"), None);
    m.insert(names("docs/notes.md"), Some(b"# Notas\n".repeat(100)));
    m.insert(names("docs/data.bin"), Some(data_bin()));
    m.insert(names("empty"), None);
    m
}

fn full() -> BTreeMap<String, Option<Vec<u8>>> {
    let mut m = basic(str::to_string);
    m.insert("docs/日本語.txt".into(), Some("テスト\n".as_bytes().to_vec()));
    m.insert("un nombre de archivo bastante largo, más de sesenta y cuatro caracteres.txt".into(), Some(b"largo\n".to_vec()));
    m
}

#[test]
fn plain_iso9660() {
    let (a, got) = extract(&fixture("plain.iso"));
    // Upper case as recorded, without ";1" or the dot of "NOEXT.".
    same_tree(&got, &basic(|p| p.to_uppercase()));
    assert_eq!(method(&a), "ISO 9660");
    assert_eq!(a.info().comment.as_deref(), Some("ASTRA"));
    let readme = a.entries().iter().find(|e| e.path == "README.TXT").unwrap();
    assert_eq!(readme.modified, Some(STAMP));
    assert_eq!(readme.packed, None);
}

#[test]
fn joliet() {
    let (a, got) = extract(&fixture("joliet.iso"));
    same_tree(&got, &full());
    assert_eq!(method(&a), "Joliet");
    assert_eq!(a.info().comment.as_deref(), Some("ASTRA"));
}

#[test]
fn rock_ridge() {
    let (a, got) = extract(&fixture("rockridge.iso"));
    let mut want = full();
    for d in ["a", "a/b", "a/b/c", "a/b/c/d", "a/b/c/d/e", "a/b/c/d/e/f", "a/b/c/d/e/f/g", "a/b/c/d/e/f/g/h", "a/b/c/d/e/f/g/h/i"] {
        want.insert(d.into(), None);
    }
    want.insert("a/b/c/d/e/f/g/h/i/deep.txt".into(), Some(b"deep\n".to_vec()));
    if cfg!(unix) {
        want.insert("link".into(), Some(b"-> readme.txt".to_vec()));
    }
    // Rock Ridge wins over the Joliet tree in the same image; the folder
    // relocated into "rr_moved" shows up once, where it belongs.
    same_tree(&got, &want);
    assert_eq!(method(&a), "Rock Ridge");
    let link = a.entries().iter().find(|e| e.path == "link").unwrap();
    assert!(link.is_symlink);
    let readme = a.entries().iter().find(|e| e.path == "readme.txt").unwrap();
    assert_eq!(readme.modified, Some(STAMP));
    assert!(readme.mode.is_some());
}

#[test]
fn udf_bridge() {
    // UDF 1.02 next to ISO 9660 + Joliet: UDF wins.
    let (a, got) = extract(&fixture("udf-bridge.iso"));
    same_tree(&got, &full());
    assert_eq!(method(&a), "UDF");
    let readme = a.entries().iter().find(|e| e.path == "readme.txt").unwrap();
    assert_eq!(readme.modified, Some(STAMP));
}

#[test]
fn damaged_udf_falls_back_to_the_iso_tree() {
    // Without its anchors the UDF side is unreadable; the Joliet tree of the
    // same bridge image still lists everything.
    let mut img = fs::read(fixture("udf-bridge.iso")).unwrap();
    let mut wiped = 0;
    for s in 0..img.len() / SECTOR {
        let b = &mut img[s * SECTOR..(s + 1) * SECTOR];
        let sum = b[..16].iter().enumerate().filter(|(i, _)| *i != 4).fold(0u8, |a, (_, &x)| a.wrapping_add(x));
        if b[..2] == [2, 0] && sum == b[4] && u32::from_le_bytes([b[12], b[13], b[14], b[15]]) == s as u32 {
            b.fill(0);
            wiped += 1;
        }
    }
    assert!(wiped >= 1);
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bridge.iso");
    fs::write(&path, &img).unwrap();
    let (a, got) = extract(&path);
    same_tree(&got, &full());
    assert_eq!(method(&a), "Joliet");
}

#[test]
fn udf_partition_kinds_and_block_sizes() {
    // Empty file systems: reaching the root folder means the anchor, the
    // volume descriptors, the partition map and the file set all parsed.
    for name in ["udf-vat.img", "udf-sparable.img", "udf-512.img", "udf-4096.img"] {
        let a = Archive::open(&fixture(name), None).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(a.format(), Format::Iso, "{name}");
        assert!(a.entries().is_empty(), "{name}: {:?}", a.entries());
        assert_eq!(a.info().comment.as_deref(), Some("ASTRA"), "{name}");
    }
}

#[test]
fn udf_sparing_table_moves_a_packet() {
    // In udf-sparable.img the partition starts at sector 1312 with 32-block
    // packets; the root folder's entry is block 64, i.e. sectors 1376–1407.
    // Move that packet to the first spare (sector 288) as a drive would
    // after a write error, and record it in both sparing tables.
    let mut img = fs::read(fixture("udf-sparable.img")).unwrap();
    let (packet, spare) = (1376 * SECTOR, 288 * SECTOR);
    assert_eq!(u16::from_le_bytes([img[packet], img[packet + 1]]), 266, "the root's entry moved; update this test");
    let moved = img[packet..packet + 32 * SECTOR].to_vec();
    img[spare..spare + 32 * SECTOR].copy_from_slice(&moved);
    img[packet..packet + 32 * SECTOR].fill(0);
    for table in [160, 1504] {
        let at = table * SECTOR;
        assert_eq!(&img[at + 56 + 4..at + 56 + 8], &288u32.to_le_bytes());
        img[at + 56..at + 60].copy_from_slice(&64u32.to_le_bytes());
        retag(&mut img, table);
    }
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("spared.img");
    fs::write(&path, &img).unwrap();
    let a = Archive::open(&path, None).unwrap();
    assert!(a.entries().is_empty());
    assert_eq!(a.info().comment.as_deref(), Some("ASTRA"));
}

// --- Hand-made images --------------------------------------------------------

const SECTOR: usize = 2048;

fn put(b: &mut [u8], at: usize, bytes: &[u8]) {
    b[at..at + bytes.len()].copy_from_slice(bytes);
}

fn put16(b: &mut [u8], at: usize, v: u16) {
    put(b, at, &v.to_le_bytes());
}

fn put32(b: &mut [u8], at: usize, v: u32) {
    put(b, at, &v.to_le_bytes());
}

fn put64(b: &mut [u8], at: usize, v: u64) {
    put(b, at, &v.to_le_bytes());
}

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (s >> 16) as u8
        })
        .collect()
}

/// A tiny ISO 9660 image: a file split over two non-adjacent extents (the
/// multi-extent form big files use), a two-sector root folder and a subfolder.
fn multi_extent_iso() -> (Vec<u8>, Vec<u8>) {
    let mut img = vec![0u8; 28 * SECTOR];
    let both32 = |b: &mut [u8], at: usize, v: u32| {
        put(b, at, &v.to_le_bytes());
        put(b, at + 4, &v.to_be_bytes());
    };
    let rec = |lba: u32, size: u32, flags: u8, name: &[u8]| -> Vec<u8> {
        let len = 33 + name.len() + usize::from(name.len() % 2 == 0);
        let mut r = vec![0u8; len];
        r[0] = len as u8;
        both32(&mut r, 2, lba);
        both32(&mut r, 10, size);
        put(&mut r, 18, &[124, 2, 29, 12, 0, 0, 0]);
        r[25] = flags;
        r[28] = 1;
        r[32] = name.len() as u8;
        put(&mut r, 33, name);
        r
    };
    // Primary volume descriptor and terminator.
    let pvd = 16 * SECTOR;
    put(&mut img, pvd, b"\x01CD001\x01");
    put(&mut img, pvd + 40, b"MULTI");
    both32(&mut img, pvd + 80, 28);
    put(&mut img, pvd + 128, &2048u16.to_le_bytes());
    put(&mut img, pvd + 130, &2048u16.to_be_bytes());
    put(&mut img, pvd + 156, &rec(18, 4096, 2, &[0]));
    put(&mut img, 17 * SECTOR, b"\xffCD001\x01");
    // Root folder: sectors 18-19; records never cross a sector, so the
    // second sector starts fresh after zero padding.
    let mut at = 18 * SECTOR;
    for r in [rec(18, 4096, 2, &[0]), rec(18, 4096, 2, &[1]), rec(22, 4096, 0x80, b"BIG.BIN;1"), rec(25, 1000, 0, b"BIG.BIN;1")] {
        put(&mut img, at, &r);
        at += r.len();
    }
    let mut at = 19 * SECTOR;
    for r in [rec(26, 5, 0, b"SMALL.TXT;1"), rec(21, 2048, 2, b"SUB")] {
        put(&mut img, at, &r);
        at += r.len();
    }
    let mut at = 21 * SECTOR;
    for r in [rec(21, 2048, 2, &[0]), rec(18, 4096, 2, &[1]), rec(27, 6, 0, b"INNER.TXT;1")] {
        put(&mut img, at, &r);
        at += r.len();
    }
    let big = pattern(5096, 7);
    put(&mut img, 22 * SECTOR, &big[..4096]);
    put(&mut img, 24 * SECTOR, &[0xEE; SECTOR]); // between the extents: not part of the file
    put(&mut img, 25 * SECTOR, &big[4096..]);
    put(&mut img, 26 * SECTOR, b"small");
    put(&mut img, 27 * SECTOR, b"inner\n");
    (img, big)
}

#[test]
fn multi_extent_files() {
    let tmp = tempfile::tempdir().unwrap();
    let (img, big) = multi_extent_iso();
    let path = tmp.path().join("multi.iso");
    fs::write(&path, img).unwrap();
    let (a, got) = extract(&path);
    let mut want = BTreeMap::new();
    want.insert("BIG.BIN".to_string(), Some(big));
    want.insert("SMALL.TXT".into(), Some(b"small".to_vec()));
    want.insert("SUB".into(), None);
    want.insert("SUB/INNER.TXT".into(), Some(b"inner\n".to_vec()));
    same_tree(&got, &want);
    let e = a.entries().iter().find(|e| e.path == "BIG.BIN").unwrap();
    assert_eq!((e.size, e.modified), (5096, Some(STAMP)));
    assert_eq!(a.entries().len(), 4);
}

/// CRC-ITU-T, as UDF descriptor tags use.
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

/// Fills in a descriptor tag over the first `len` bytes of `b`.
fn tag(b: &mut [u8], id: u16, loc: u32, len: usize) {
    put16(b, 0, id);
    put16(b, 2, 3);
    put16(b, 6, 1);
    let crc = crc16(&b[16..len]);
    put16(b, 8, crc);
    put16(b, 10, (len - 16) as u16);
    put32(b, 12, loc);
    b[4] = 0;
    b[4] = b[..16].iter().fold(0u8, |a, &x| a.wrapping_add(x));
}

fn udf_stamp() -> [u8; 12] {
    let mut t = [0u8; 12];
    put16(&mut t, 0, 0x1000); // local time, UTC+0
    put16(&mut t, 2, 2024);
    put(&mut t, 4, &[2, 29, 12, 0, 0]);
    t
}

/// A file entry (extended when `ext`), its allocation descriptors or
/// embedded data after it. Returns the bytes; the tag is filled at placement.
fn file_entry(ext: bool, file_type: u8, ad: u16, size: u64, tail: &[u8]) -> (Vec<u8>, u16) {
    let base = if ext { 216 } else { 176 };
    let mut b = vec![0u8; base + tail.len()];
    put16(&mut b, 20, 4); // strategy 4
    put16(&mut b, 24, 1);
    b[27] = file_type;
    put16(&mut b, 34, ad);
    put32(&mut b, 44, 0x7FFF);
    put16(&mut b, 48, 1);
    put64(&mut b, 56, size);
    put(&mut b, if ext { 92 } else { 84 }, &udf_stamp());
    put32(&mut b, base - 4, tail.len() as u32);
    put(&mut b, base, tail);
    (b, if ext { 266 } else { 261 })
}

fn long_ad(len: u32, block: u32, part: u16) -> Vec<u8> {
    let mut b = vec![0u8; 16];
    put32(&mut b, 0, len);
    put32(&mut b, 4, block);
    put16(&mut b, 8, part);
    b
}

fn short_ad(len: u32, block: u32) -> Vec<u8> {
    [len.to_le_bytes(), block.to_le_bytes()].concat()
}

fn cs0_8(s: &str) -> Vec<u8> {
    [&[8u8][..], s.as_bytes()].concat()
}

fn cs0_16(s: &str) -> Vec<u8> {
    let mut b = vec![16u8];
    for u in s.encode_utf16() {
        b.extend_from_slice(&u.to_be_bytes());
    }
    b
}

/// A file identifier descriptor, tagged.
fn fid(chars: u8, name: &[u8], block: u32, part: u16) -> Vec<u8> {
    let len = (38 + name.len() + 3) & !3;
    let mut b = vec![0u8; len];
    put16(&mut b, 16, 1);
    b[18] = chars;
    b[19] = name.len() as u8;
    put(&mut b, 20, &long_ad(2048, block, part));
    put(&mut b, 38, name);
    tag(&mut b, 257, 0, len);
    b
}

/// A UDF 2.60 image with a metadata partition, as Blu-ray discs use:
/// embedded and extent-based files, a sparse extent, a 16-bit name, a
/// symbolic link, a deleted entry and a metadata file in two pieces.
fn udf_metadata_image() -> (Vec<u8>, BTreeMap<String, Option<Vec<u8>>>) {
    const P: usize = 300; // partition start
    const PLEN: usize = 200;
    let mut img = vec![0u8; (P + PLEN) * SECTOR];
    let sec = |n: usize| n * SECTOR;
    // Metadata block → physical block (the metadata file's two extents).
    let meta = |m: usize| if m < 5 { 10 + m } else { 50 + m - 5 };
    let place = |img: &mut Vec<u8>, phys_block: usize, loc: u32, (mut d, id): (Vec<u8>, u16)| {
        let len = d.len();
        tag(&mut d, id, loc, len);
        put(img, sec(P + phys_block), &d);
    };

    for (i, id) in [b"BEA01", b"NSR03", b"TEA01"].iter().enumerate() {
        put(&mut img, sec(16 + i), &[&[0u8][..], &id[..], &[1u8][..]].concat());
    }
    // Primary volume descriptor.
    let mut d = vec![0u8; 512];
    put(&mut d, 24, &cs0_8("ASTRA"));
    d[55] = 6;
    tag(&mut d, 1, 32, 512);
    put(&mut img, sec(32), &d);
    // Partition descriptor.
    let mut d = vec![0u8; 512];
    put16(&mut d, 20, 1);
    put(&mut d, 25, b"+NSR03");
    put32(&mut d, 184, 1);
    put32(&mut d, 188, P as u32);
    put32(&mut d, 192, PLEN as u32);
    tag(&mut d, 5, 33, 512);
    put(&mut img, sec(33), &d);
    // Logical volume descriptor: a physical map and a metadata map.
    let mut d = vec![0u8; 510];
    put(&mut d, 84, &cs0_8("ASTRA-260"));
    d[211] = 10;
    put32(&mut d, 212, 2048);
    put(&mut d, 217, b"*OSTA UDF Compliant");
    put16(&mut d, 216 + 24, 0x0260);
    put(&mut d, 248, &long_ad(2048, 0, 1));
    put32(&mut d, 264, 70);
    put32(&mut d, 268, 2);
    put(&mut d, 440, &[1, 6, 1, 0, 0, 0]);
    let m = 446;
    d[m] = 2;
    d[m + 1] = 64;
    put(&mut d, m + 5, b"*UDF Metadata Partition");
    put16(&mut d, m + 28, 0x0260);
    put16(&mut d, m + 36, 1);
    put16(&mut d, m + 38, 0);
    put32(&mut d, m + 40, 0); // metadata file
    put32(&mut d, m + 44, 1); // mirror
    put32(&mut d, m + 48, u32::MAX);
    put32(&mut d, m + 52, 32);
    put16(&mut d, m + 56, 1);
    tag(&mut d, 6, 34, 510);
    put(&mut img, sec(34), &d);
    let mut d = vec![0u8; 512];
    tag(&mut d, 8, 35, 512);
    put(&mut img, sec(35), &d);
    // Anchor.
    let mut d = vec![0u8; 512];
    put32(&mut d, 16, 4 * 2048);
    put32(&mut d, 20, 32);
    put32(&mut d, 24, 4 * 2048);
    put32(&mut d, 28, 32);
    tag(&mut d, 2, 256, 512);
    put(&mut img, sec(256), &d);

    // The metadata file and its mirror (physical blocks 0 and 1).
    let ads = [short_ad(5 * 2048, 10), short_ad(5 * 2048, 50)].concat();
    place(&mut img, 0, 0, file_entry(false, 250, 0, 10 * 2048, &ads));
    place(&mut img, 1, 1, file_entry(false, 251, 0, 10 * 2048, &ads));

    // m0: file set descriptor → root at m1.
    let mut d = vec![0u8; 512];
    put(&mut d, 400, &long_ad(2048, 1, 1));
    tag(&mut d, 256, 0, 512);
    put(&mut img, sec(P + meta(0)), &d);
    // m1: root folder, its identifiers embedded in the entry.
    let root = [
        fid(0x0A, &[], 1, 1),
        fid(0, &cs0_8("hola.txt"), 2, 1),
        fid(0, &cs0_8("grande.bin"), 3, 1),
        fid(0x02, &cs0_8("carpeta"), 4, 1),
        fid(0x04, &cs0_8("borrado.txt"), 99, 1),
        fid(0, &cs0_8("enlace"), 7, 1),
    ]
    .concat();
    place(&mut img, meta(1), 1, file_entry(true, 4, 3, root.len() as u64, &root));
    // m2: a small file embedded in a plain (not extended) file entry.
    let hola = "¡Hola UDF!\n".as_bytes();
    place(&mut img, meta(2), 2, file_entry(false, 5, 3, hola.len() as u64, hola));
    // m3: 4096 recorded + 2048 unrecorded + 1000 recorded, in the physical partition.
    let big = pattern(5096, 3);
    let ads = [long_ad(4096, 30, 0), long_ad(2048 | (2 << 30), 0, 0), long_ad(1000, 40, 0)].concat();
    place(&mut img, meta(3), 3, file_entry(true, 5, 1, 7144, &ads));
    put(&mut img, sec(P + 30), &big[..4096]);
    put(&mut img, sec(P + 40), &big[4096..]);
    // m4: a folder whose identifiers are in m5 (the metadata file's second piece).
    let sub = [fid(0x0A, &[], 1, 1), fid(0, &cs0_16("日本.txt"), 6, 1)].concat();
    place(&mut img, meta(4), 4, file_entry(true, 4, 0, sub.len() as u64, &short_ad(sub.len() as u32, 5)));
    put(&mut img, sec(P + meta(5)), &sub);
    // m6: its file, data in the physical partition.
    let jp = "テスト\n".as_bytes();
    place(&mut img, meta(6), 6, file_entry(true, 5, 1, jp.len() as u64, &long_ad(jp.len() as u32, 60, 0)));
    put(&mut img, sec(P + 60), jp);
    // m7: a symbolic link to hola.txt.
    let target = [&[5u8, 9, 0, 0][..], &cs0_8("hola.txt")].concat();
    place(&mut img, meta(7), 7, file_entry(true, 12, 3, target.len() as u64, &target));

    let mut want = BTreeMap::new();
    want.insert("hola.txt".to_string(), Some(hola.to_vec()));
    want.insert("grande.bin".into(), Some([&big[..4096], &[0u8; 2048][..], &big[4096..]].concat()));
    want.insert("carpeta".into(), None);
    want.insert("carpeta/日本.txt".into(), Some(jp.to_vec()));
    if cfg!(unix) {
        want.insert("enlace".into(), Some(b"-> hola.txt".to_vec()));
    }
    (img, want)
}

#[test]
fn udf_metadata_partition() {
    let tmp = tempfile::tempdir().unwrap();
    let (img, want) = udf_metadata_image();
    let path = tmp.path().join("bd.iso");
    fs::write(&path, &img).unwrap();
    let (a, got) = extract(&path);
    same_tree(&got, &want);
    assert_eq!(method(&a), "UDF");
    assert_eq!(a.info().comment.as_deref(), Some("ASTRA-260"));
    assert!(!a.entries().iter().any(|e| e.path.contains("borrado")));
    let big = a.entries().iter().find(|e| e.path == "grande.bin").unwrap();
    assert_eq!((big.size, big.modified), (7144, Some(STAMP)));
    assert!(a.entries().iter().find(|e| e.path == "enlace").unwrap().is_symlink);

    // The main metadata file damaged: the mirror takes over.
    let mut damaged = img.clone();
    damaged[300 * SECTOR + 1] ^= 0xFF;
    fs::write(&path, &damaged).unwrap();
    same_tree(&extract(&path).1, &want);

    // Cut short: the data past the end is reported, the listing still works.
    fs::write(&path, &img[..360 * SECTOR]).unwrap();
    let mut a = Archive::open(&path, None).unwrap();
    assert_eq!(a.entries().len(), 5);
    let t = a.test(&Progress::new()).unwrap();
    assert!(t.failed.iter().any(|f| f.path == "carpeta/日本.txt"), "{:?}", t.failed);
}

// --- Images built by the tools on this machine -------------------------------

fn tool_tree(root: &Path, links: bool) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("docs/2024")).unwrap();
    fs::create_dir_all(src.join("vacía")).unwrap();
    fs::write(src.join("léeme.txt"), "Hola, Astra Zip\n".repeat(50)).unwrap();
    fs::write(src.join("docs/2024/informe.md"), "# Informe\n".repeat(2000)).unwrap();
    fs::write(src.join("docs/日本.txt"), "テスト").unwrap();
    fs::write(src.join("vacío.bin"), b"").unwrap();
    // Several MB: many sectors, and a size that isn't a multiple of 2048.
    fs::write(src.join("foto.jpg"), pattern(3_000_001, 99)).unwrap();
    #[cfg(unix)]
    if links {
        std::os::unix::fs::symlink("docs/2024/informe.md", src.join("enlace")).unwrap();
    }
    let _ = links;
    src
}

fn compare_with_tool(tool: &str, args: &[&str], links: bool, want_method: &str) {
    if !have(tool) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = tool_tree(tmp.path(), links);
    let out = tmp.path().join("out.iso");
    let st = Command::new(tool).args(args).arg("-o").arg(&out).arg(&src).output().unwrap();
    assert!(st.status.success(), "{tool}: {}", String::from_utf8_lossy(&st.stderr));
    let (a, got) = extract(&out);
    same_tree(&got, &snapshot(&src));
    assert_eq!(method(&a), want_method, "{tool} {args:?}");
}

#[test]
fn xorriso_rock_ridge_and_joliet() {
    compare_with_tool("xorriso", &["-as", "mkisofs", "-quiet", "-R", "-J", "-joliet-long"], true, "Rock Ridge");
}

#[test]
fn genisoimage_joliet() {
    compare_with_tool("genisoimage", &["-quiet", "-input-charset", "utf-8", "-J", "-joliet-long"], false, "Joliet");
}

#[test]
fn genisoimage_udf() {
    compare_with_tool("genisoimage", &["-quiet", "-input-charset", "utf-8", "-udf", "-J", "-joliet-long"], false, "UDF");
}

// --- Hostile images ------------------------------------------------------------

/// Opens, lists, tests and extracts; any outcome but a panic or a hang is fine.
fn survive(path: &Path, dest: &Path) {
    let Ok(mut a) = Archive::open(path, None) else { return };
    let _ = a.entries().len();
    let _ = a.info();
    let _ = a.test(&Progress::new());
    let _ = fs::remove_dir_all(dest);
    let _ = a.extract(&ExtractOptions { dest: dest.to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new());
}

/// Re-tags the UDF descriptor at the start of `sector`, so that damage
/// inside it gets past the checksums and reaches the parser.
fn retag(img: &mut [u8], sector: usize) {
    let at = sector * SECTOR;
    let Some(b) = img.get_mut(at..at + SECTOR) else { return };
    let id = u16::from_le_bytes([b[0], b[1]]);
    if !matches!(id, 0..=9 | 256..=266) {
        return;
    }
    let len = (16 + u16::from_le_bytes([b[10], b[11]]) as usize).min(SECTOR);
    let loc = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
    tag(b, id, loc, len);
}

#[test]
fn damaged_images_never_panic() {
    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("out");
    let path = tmp.path().join("bad.iso");
    let mut images: Vec<(&str, Vec<u8>)> = vec![("multi", multi_extent_iso().0), ("udf-meta", udf_metadata_image().0)];
    for name in ["plain.iso", "rockridge.iso", "joliet.iso", "udf-bridge.iso", "udf-vat.img"] {
        images.push((name, fs::read(fixture(name)).unwrap()));
    }
    let mut seed = 0x5eed_u64;
    let mut rand = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    for (name, img) in &images {
        // Sectors holding anything: that's where the structures are.
        let used: Vec<usize> = (0..img.len() / SECTOR).filter(|s| img[s * SECTOR..(s + 1) * SECTOR].iter().any(|&b| b != 0)).collect();
        for round in 0..250 {
            let mut bad = img.clone();
            match round % 4 {
                // Truncated anywhere.
                0 => bad.truncate(rand(img.len())),
                // A few random bytes in used sectors.
                1 | 2 => {
                    for _ in 0..1 + rand(8) {
                        let s = used[rand(used.len())];
                        let at = s * SECTOR + rand(SECTOR);
                        bad[at] = rand(256) as u8;
                        retag(&mut bad, s);
                    }
                }
                // Lengths and locations set to extremes.
                _ => {
                    let s = used[rand(used.len())];
                    let at = s * SECTOR + rand(SECTOR - 4);
                    let v = [0u32, 1, 0x7FFF_FFFF, u32::MAX, 0x3FFF_FFFF][rand(5)];
                    bad[at..at + 4].copy_from_slice(&v.to_le_bytes());
                    retag(&mut bad, s);
                }
            }
            fs::write(&path, &bad).unwrap_or_else(|e| panic!("{name}: {e}"));
            survive(&path, &dest);
        }
    }
}

#[test]
fn directory_loops_and_deep_nesting_end() {
    // A folder whose only entry is itself, under another name.
    let tmp = tempfile::tempdir().unwrap();
    let (mut img, _) = multi_extent_iso();
    // Point SUB (sector 21) at the root (sector 18): a loop.
    let at = 19 * SECTOR;
    let len = img[at] as usize; // SMALL.TXT
    let sub = at + len;
    img[sub + 2..sub + 6].copy_from_slice(&18u32.to_le_bytes());
    img[sub + 10..sub + 14].copy_from_slice(&4096u32.to_le_bytes());
    let path = tmp.path().join("loop.iso");
    fs::write(&path, &img).unwrap();
    let a = Archive::open(&path, None).unwrap();
    assert!(a.entries().iter().any(|e| e.path == "SUB" && e.is_dir));
    assert!(!a.entries().iter().any(|e| e.path.starts_with("SUB/")), "{:?}", a.entries());
}
