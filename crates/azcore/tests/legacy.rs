//! The read-only legacy formats WinRAR opens: ARJ (our own decoder), LZH/LHA
//! and Microsoft CAB. Small fixtures made with the real tools are committed
//! (tests/fixtures/legacy); when `arj`, `lha` or `gcab` are installed, bigger
//! archives are also made on the fly. Plus damaged-archive and CRC checks.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use azcore::{Archive, ExtractOptions, Format, Overwrite, Progress};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/legacy")
}

/// Deterministic pseudo-random bytes.
fn noise(seed: u32, len: usize) -> Vec<u8> {
    let mut s = seed;
    (0..len)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (s >> 16) as u8
        })
        .collect()
}

/// Text-like data built from a small vocabulary: compresses well but not trivially.
fn words(seed: u32, len: usize) -> Vec<u8> {
    const W: &[&str] = &["archivo", "datos", "Astra", "Zip", "compresión", "the", "of", "and", "ventana", "árbol", "Huffman", "bloque", "\n", "1997", "ARJ", "LHA"];
    let mut out = Vec::with_capacity(len + 16);
    let mut s = seed;
    while out.len() < len {
        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
        out.extend_from_slice(W[(s >> 16) as usize % W.len()].as_bytes());
        out.push(b' ');
    }
    out.truncate(len);
    out
}

/// A mix that exercises literals, short and long matches, far distances and runs.
fn mixed(seed: u32, len: usize) -> Vec<u8> {
    let mut out = words(seed, len / 3);
    let block = noise(seed + 1, 3000);
    out.extend_from_slice(&block);
    out.extend_from_slice(&words(seed + 2, len / 6));
    // The same random block again, 10–60 KB later: long-distance matches.
    out.extend_from_slice(&block);
    out.extend(std::iter::repeat_n(0u8, len / 8));
    out.extend_from_slice(&noise(seed + 3, len / 10));
    out.extend_from_slice(&block[..1000]);
    out.truncate(len.max(out.len().min(len)));
    out
}

/// The tree every fixture holds. `big` adds a few hundred KB more.
fn make_tree(root: &Path, big: bool) -> PathBuf {
    let src = root.join("src");
    fs::create_dir_all(src.join("sub/deep")).unwrap();
    fs::create_dir_all(src.join("vacía")).unwrap();
    fs::write(src.join("hello.txt"), b"Hola, Astra Zip\n").unwrap();
    fs::write(src.join("empty.txt"), b"").unwrap();
    fs::write(src.join("sub/deep/d.txt"), words(5, 900)).unwrap();
    fs::write(src.join("sub/texto.txt"), words(7, 30_000)).unwrap();
    fs::write(src.join("sub/mixed.bin"), mixed(11, 40_000)).unwrap();
    fs::write(src.join("noise.bin"), noise(13, 3000)).unwrap();
    if big {
        fs::write(src.join("sub/grande.bin"), mixed(17, 400_000)).unwrap();
    }
    src
}

/// relative path → contents (None for folders)
fn snapshot(root: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut out = BTreeMap::new();
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<String, Option<Vec<u8>>>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let path = e.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                out.insert(rel, None);
                walk(base, &path, out);
            } else {
                out.insert(rel, Some(fs::read(&path).unwrap()));
            }
        }
    }
    walk(root, root, &mut out);
    out
}

fn has_tool(name: &str) -> bool {
    Command::new("sh").arg("-c").arg(format!("command -v {name}")).output().is_ok_and(|o| o.status.success())
}

fn run(dir: &Path, cmd: &str, args: &[&str]) {
    let out = Command::new(cmd).args(args).current_dir(dir).env("LC_ALL", "C.UTF-8").output().unwrap_or_else(|e| panic!("{cmd}: {e}"));
    assert!(out.status.success(), "{cmd} {args:?}: {}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

/// Opens, tests and extracts `archive`, comparing with `src` byte for byte.
/// `empty_dir`: the name the empty folder "vacía" is listed under (None when
/// the format doesn't store empty folders).
fn check(archive: &Path, fmt: Format, src: &Path, empty_dir: Option<&str>) {
    let mut a = Archive::open(archive, None).unwrap_or_else(|e| panic!("{}: {e}", archive.display()));
    assert_eq!(a.format(), fmt);
    let names: Vec<String> = a.entries().iter().map(|e| e.path.clone()).collect();
    for want in ["hello.txt", "empty.txt", "sub", "sub/deep", "sub/deep/d.txt", "sub/mixed.bin"] {
        assert!(names.iter().any(|n| n == want), "{}: no {want} in {names:?}", archive.display());
    }
    for (i, e) in a.entries().iter().enumerate() {
        assert_eq!(e.index, i);
        assert!(!e.path.starts_with('/') && !e.path.ends_with('/') && !e.path.is_empty(), "{e:?}");
        if !e.is_dir {
            let want = fs::read(src.join(&e.path)).map(|d| d.len() as u64).unwrap_or_else(|_| panic!("unexpected {}", e.path));
            assert_eq!(e.size, want, "{}", e.path);
        }
    }
    assert!(a.entries().iter().any(|e| e.path == "sub" && e.is_dir));
    let t = a.test(&Progress::new()).unwrap();
    assert!(t.failed.is_empty(), "{}: {:?}", archive.display(), t.failed);
    let files = a.entries().iter().filter(|e| !e.is_dir).count() as u64;
    assert_eq!(t.ok, files);

    let tmp = tempfile::tempdir().unwrap();
    let dest = tmp.path().join("out");
    let rep = a.extract(&ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    // Links are only created on Unix; elsewhere they are skipped with a warning.
    let warnings: Vec<&String> = rep.warnings.iter().filter(|w| cfg!(unix) || !w.contains("was not created")).collect();
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(rep.files, files);
    let mut want = snapshot(src);
    want.remove("vacía");
    if let Some(name) = empty_dir {
        assert!(a.entries().iter().any(|e| e.path == name && e.is_dir), "{}: no {name} in {names:?}", archive.display());
        want.insert(name.to_string(), None);
    }
    assert_eq!(snapshot(&dest).keys().collect::<Vec<_>>(), want.keys().collect::<Vec<_>>(), "{}", archive.display());
    assert!(snapshot(&dest) == want, "{}: contents differ", archive.display());

    // Preview of one entry.
    let i = a.entries().iter().position(|e| e.path == "hello.txt").unwrap();
    assert_eq!(a.read_entry(i, 4).unwrap(), b"Hola");
}

/// Flips bytes all over the archive: opening, testing and extracting must
/// fail cleanly or succeed, never panic or hang.
fn corrupt_loop(archive: &Path) {
    let data = fs::read(archive).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let ext = archive.extension().unwrap().to_string_lossy().into_owned();
    let step = (data.len() / 300).max(1);
    for (round, pos) in (0..data.len()).step_by(step).enumerate() {
        let mut bad = data.clone();
        for k in 0..3 {
            if let Some(b) = bad.get_mut(pos + k * 7) {
                *b ^= [0xFF, 0x55, 0x80][(round + k) % 3];
            }
        }
        let p = tmp.path().join(format!("bad.{ext}"));
        fs::write(&p, &bad).unwrap();
        let Ok(mut a) = Archive::open(&p, None) else { continue };
        let _ = a.test(&Progress::new());
        let dest = tmp.path().join("x");
        let _ = a.extract(&ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new());
        let _ = fs::remove_dir_all(&dest);
    }
    // Cut short at many lengths.
    for len in (0..data.len()).step_by(step * 3) {
        let p = tmp.path().join(format!("cut.{ext}"));
        fs::write(&p, &data[..len]).unwrap();
        if let Ok(mut a) = Archive::open(&p, None) {
            let _ = a.test(&Progress::new());
        }
    }
}

/// Flips one byte inside the compressed data of `name`: the damage must show
/// up in test() and as a warning when extracting.
fn crc_mismatch(archive: &Path, at: impl Fn(&[u8]) -> usize) {
    let mut data = fs::read(archive).unwrap();
    let pos = at(&data);
    data[pos] ^= 0x01;
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join(archive.file_name().unwrap());
    fs::write(&p, &data).unwrap();
    let mut a = Archive::open(&p, None).unwrap();
    let t = a.test(&Progress::new()).unwrap();
    assert!(!t.failed.is_empty(), "{}: damage not detected", archive.display());
    let rep = a.extract(&ExtractOptions { dest: tmp.path().join("out"), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert!(!rep.warnings.is_empty(), "{}: no warning", archive.display());
}

/// Rebuilds the committed fixtures with the real tools:
/// `cargo test -p azcore --test legacy -- --ignored make_fixtures`
#[test]
#[ignore]
fn make_fixtures() {
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), false);
    let out = fixtures();
    fs::create_dir_all(&out).unwrap();
    for m in 0..=4 {
        let name = out.join(format!("m{m}.arj"));
        let _ = fs::remove_file(&name);
        run(&src, "arj", &["a", "-r", "-a1", "-y", &format!("-m{m}"), name.to_str().unwrap(), "*"]);
    }
    let comment = tmp.path().join("comment.txt");
    fs::write(&comment, ARJ_COMMENT).unwrap();
    run(&src, "arj", &["c", out.join("m1.arj").to_str().unwrap(), &format!("-z{}", comment.display()), "-y"]);
    for f in fs::read_dir(&out).unwrap().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if n.starts_with("vol.") || n == "garbled.arj" {
            fs::remove_file(f.path()).unwrap();
        }
    }
    run(&src, "arj", &["a", "-r", "-a1", "-y", "-m4", "-v20k", out.join("vol.arj").to_str().unwrap(), "*"]);
    run(&src, "arj", &["a", "-y", "-gsecreto", out.join("garbled.arj").to_str().unwrap(), "hello.txt"]);
    for (level, method) in LZH {
        lha(&src, &out.join(format!("{level}-{method}.lzh")), level, method);
    }
    gcab(&src, &out.join("stored.cab"), false);
    gcab(&src, &out.join("mszip.cab"), true);
    let utf = tmp.path().join("utf");
    fs::create_dir_all(&utf).unwrap();
    fs::write(utf.join("ñandú.txt"), b"nandu").unwrap();
    run(&utf, "gcab", &["-c", "-z", out.join("utf8.cab").to_str().unwrap(), "ñandú.txt"]);
}

/// Makes a CAB with gcab (one folder; MSZIP with `zip`, else stored). CAB
/// keeps no folders, so the files are named one by one.
fn gcab(src: &Path, out: &Path, zip: bool) {
    let _ = fs::remove_file(out);
    let mut args = vec!["-c"];
    if zip {
        args.push("-z");
    }
    let out = out.to_str().unwrap();
    args.push(out);
    let mut files = Vec::new();
    for (name, data) in snapshot(src) {
        if data.is_some() {
            files.push(name);
        }
    }
    args.extend(files.iter().map(String::as_str));
    run(src, "gcab", &args);
}

/// (header level, method) of the committed LZH fixtures.
const LZH: [(u32, &str); 4] = [(0, "lh5"), (1, "lh6"), (2, "lh7"), (2, "lh0")];

/// Makes an LZH with jLHA (the `lha` Debian/Ubuntu ship); `lh0` stores.
fn lha(src: &Path, out: &Path, level: u32, method: &str) {
    let _ = fs::remove_file(out);
    // jLHA's options follow the command letter; "q" last or it eats the level digit.
    let opts = if method == "lh0" { format!("c{level}zq") } else { format!("c{level}o{}q", &method[2..]) };
    run(src, "lha", &[&opts, out.to_str().unwrap(), "hello.txt", "empty.txt", "noise.bin", "sub", "vacía"]);
}

// ---------------------------------------------------------------- ARJ

/// The archive comment of m1.arj.
const ARJ_COMMENT: &str = "Comentario del archivo\n";

#[test]
fn arj_fixtures() {
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), false);
    for m in 0..=4 {
        let p = fixtures().join(format!("m{m}.arj"));
        check(&p, Format::Arj, &src, Some("vacía"));
        let a = Archive::open(&p, None).unwrap();
        let e = a.entries().iter().find(|e| e.path == "sub/texto.txt").unwrap();
        assert_eq!(e.method.as_deref(), Some(format!("ARJ -m{m}").as_str()));
        if m > 0 {
            assert!(e.packed.unwrap() < e.size / 2, "-m{m} should compress: {e:?}");
        }
        assert_eq!(a.info().comment.as_deref(), (m == 1).then_some(ARJ_COMMENT));
        let hello = a.entries().iter().find(|e| e.path == "hello.txt").unwrap();
        assert!(hello.modified.unwrap() > 1_600_000_000 && hello.mode.is_some(), "{hello:?}");
    }
}

#[test]
fn arj_made_now() {
    if !has_tool("arj") {
        eprintln!("arj not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), true);
    for m in 0..=4 {
        let p = tmp.path().join(format!("big{m}.arj"));
        run(&src, "arj", &["a", "-r", "-a1", "-y", &format!("-m{m}"), p.to_str().unwrap(), "*"]);
        check(&p, Format::Arj, &src, Some("vacía"));
    }
}

fn find(data: &[u8], what: &[u8]) -> usize {
    data.windows(what.len()).position(|w| w == what).unwrap_or_else(|| panic!("{:?} not found", String::from_utf8_lossy(what)))
}

#[test]
fn arj_volumes() {
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), false);
    // The committed set: vol.arj, vol.a01… with sub/texto.txt split across them.
    let dir = tmp.path().join("set");
    fs::create_dir_all(&dir).unwrap();
    for f in fs::read_dir(fixtures()).unwrap().flatten() {
        if f.file_name().to_string_lossy().starts_with("vol.") {
            fs::copy(f.path(), dir.join(f.file_name())).unwrap();
        }
    }
    assert!(dir.join("vol.a01").exists());
    check(&dir.join("vol.arj"), Format::Arj, &src, Some("vacía"));
    // Opening a later volume opens the set.
    let a = Archive::open(&dir.join("vol.a01"), None).unwrap();
    assert!(a.info().volumes >= 2, "{:?}", a.info());
    assert!(a.entries().iter().any(|e| e.path == "hello.txt"));

    // Without its last volume, the files that reach it are reported, the rest extract.
    let last = (1..100).map(|n| dir.join(format!("vol.a{n:02}"))).take_while(|p| p.exists()).last().unwrap();
    fs::remove_file(&last).unwrap();
    let mut a = Archive::open(&dir.join("vol.arj"), None).unwrap();
    let rep = a.extract(&ExtractOptions { dest: tmp.path().join("partial"), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert!(rep.skipped >= 1 && rep.warnings.iter().any(|w| w.contains("volume")), "{rep:?}");
    assert!(rep.files >= 1, "{rep:?}");

    if has_tool("arj") {
        let big = make_tree(&tmp.path().join("b"), true);
        let p = tmp.path().join("bigvol.arj");
        run(&big, "arj", &["a", "-r", "-a1", "-y", "-m1", "-v30k", p.to_str().unwrap(), "*"]);
        assert!(tmp.path().join("bigvol.a03").exists());
        check(&p, Format::Arj, &big, Some("vacía"));
    }
}

#[test]
fn arj_garbled_is_reported() {
    let mut a = Archive::open(&fixtures().join("garbled.arj"), None).unwrap();
    assert!(a.entries().iter().all(|e| e.encrypted));
    assert!(a.info().encrypted);
    let tmp = tempfile::tempdir().unwrap();
    let rep = a.extract(&ExtractOptions { dest: tmp.path().to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(rep.files, 0);
    assert_eq!(rep.skipped, 1);
    assert!(rep.warnings[0].contains("encrypted ARJ"), "{rep:?}");
}

#[test]
fn arj_damage() {
    for m in 0..=4 {
        let p = fixtures().join(format!("m{m}.arj"));
        crc_mismatch(&p, |d| find(d, b"sub/texto.txt\0") + 300);
        corrupt_loop(&p);
    }
}

// ---------------------------------------------------------------- LZH

/// jLHA writes "vacía" in Latin-1; level-0 headers are read as DOS code page
/// 437 (where 0xED is 'φ'), the others as Windows 1252.
fn lzh_empty_dir(level: u32) -> &'static str {
    if level == 0 {
        "vacφa"
    } else {
        "vacía"
    }
}

#[test]
fn lzh_fixtures() {
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), false);
    for (level, method) in LZH {
        let p = fixtures().join(format!("{level}-{method}.lzh"));
        check(&p, Format::Lzh, &src, Some(lzh_empty_dir(level)));
        let a = Archive::open(&p, None).unwrap();
        let e = a.entries().iter().find(|e| e.path == "sub/texto.txt").unwrap();
        assert_eq!(e.method.as_deref(), Some(format!("-{method}-").as_str()));
        let hello = a.entries().iter().find(|e| e.path == "hello.txt").unwrap();
        assert!(hello.modified.unwrap() > 1_600_000_000, "{hello:?}");
    }
}

#[test]
fn lzh_made_now() {
    if !has_tool("lha") {
        eprintln!("lha not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), true);
    for level in 0..=2 {
        for method in ["lh0", "lh5", "lh6", "lh7"] {
            let p = tmp.path().join(format!("big-{level}-{method}.lzh"));
            lha(&src, &p, level, method);
            check(&p, Format::Lzh, &src, Some(lzh_empty_dir(level)));
        }
    }
}

#[test]
fn lzh_damage() {
    for (level, method) in LZH {
        let p = fixtures().join(format!("{level}-{method}.lzh"));
        crc_mismatch(&p, |d| find(d, b"texto.txt") + 400);
        corrupt_loop(&p);
    }
}

// ---------------------------------------------------------------- CAB

fn libmspack(name: &str) -> PathBuf {
    fixtures().join("libmspack").join(name)
}

#[test]
fn cab_fixtures() {
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), false);
    for (name, method) in [("stored.cab", "Stored"), ("mszip.cab", "MSZIP")] {
        let p = fixtures().join(name);
        check(&p, Format::Cab, &src, None);
        let a = Archive::open(&p, None).unwrap();
        assert!(a.entries().iter().filter(|e| !e.is_dir).all(|e| e.method.as_deref() == Some(method)));
        assert_eq!(a.info().solid, method == "MSZIP");
    }
    // Names flagged as UTF-8.
    let a = Archive::open(&fixtures().join("utf8.cab"), None).unwrap();
    assert_eq!(a.entries()[0].path, "ñandú.txt");
}

#[test]
fn cab_made_now() {
    if !has_tool("gcab") {
        eprintln!("gcab not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let src = make_tree(tmp.path(), true);
    for zip in [false, true] {
        let p = tmp.path().join(format!("big-{zip}.cab"));
        gcab(&src, &p, zip);
        check(&p, Format::Cab, &src, None);
    }
}

/// MSZIP and LZX folders in one cabinet (libmspack's test files), read in
/// every order: the shared folder decoder must restart or continue correctly.
#[test]
fn cab_lzx_and_any_order() {
    let mut a = Archive::open(&libmspack("normal_2files_2folders.cab"), None).unwrap();
    let want: [(&str, &[u8]); 4] = [
        ("mszip1.txt", b"This is compressed with MS-ZIP\n"),
        ("mszip2.txt", b"This also is compressed with MS-ZIP\n"),
        ("lzx1.txt", b"This is LZX compressed\n"),
        ("lzx2.txt", b"This is also LZX compressed\n"),
    ];
    let names: Vec<&str> = a.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, want.iter().map(|w| w.0).collect::<Vec<_>>());
    assert_eq!(a.entries()[2].method.as_deref(), Some("LZX"));
    for order in [[0, 1, 2, 3], [3, 2, 1, 0], [1, 0, 3, 2], [2, 0, 3, 1], [1, 1, 0, 0]] {
        for i in order {
            assert_eq!(a.read_entry(i, 1 << 20).unwrap(), want[i].1, "order {order:?}, entry {i}");
        }
    }
    // Reading a file partly, then the next one, keeps them apart.
    assert_eq!(a.read_entry(0, 4).unwrap(), b"This");
    assert_eq!(a.read_entry(1, 1 << 20).unwrap(), want[1].1);
    assert!(a.test(&Progress::new()).unwrap().failed.is_empty());

    // Quantum: listed, reported as unsupported, the others still extract.
    let mut a = Archive::open(&libmspack("mszip_lzx_qtm.cab"), None).unwrap();
    assert_eq!(a.entries().len(), 3);
    assert_eq!(a.entries()[2].method.as_deref(), Some("Quantum"));
    let tmp = tempfile::tempdir().unwrap();
    let rep = a.extract(&ExtractOptions { dest: tmp.path().to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!((rep.files, rep.skipped), (2, 1), "{rep:?}");
    assert!(rep.warnings[0].contains("Quantum"), "{rep:?}");
    // The same contents libmspack's own test checks (by MD5).
    let rule = "-".repeat(65);
    let lzx = format!("{rule}\nIf you can read this, the LZX decompressor is working!\n{rule}\n");
    assert_eq!(fs::read_to_string(tmp.path().join("lzx.txt")).unwrap(), lzx);
    assert_eq!(fs::read_to_string(tmp.path().join("mszip.txt")).unwrap(), "If you can read this, the MSZIP decompressor is working!\n");
}

/// libmspack's five-part cabinet set: one 190-byte block split over all five.
#[test]
fn cab_sets() {
    let tmp = tempfile::tempdir().unwrap();
    for n in 1..=5 {
        // The cabinets name each other "cabd_multi_basic_ptN.cab".
        fs::copy(libmspack(&format!("multi_basic_pt{n}.cab")), tmp.path().join(format!("cabd_multi_basic_pt{n}.cab"))).unwrap();
    }
    let text: Vec<u8> = (1..=5).flat_map(|n| format!("This is the data from cabinet part {n}.\n").into_bytes()).collect();
    assert_eq!(text.len(), 190);
    let want = [("test1.txt", &text[..76]), ("test2.txt", &text[76..114]), ("test3.txt", &text[114..])];
    for start in [1, 3, 5] {
        let mut a = Archive::open(&tmp.path().join(format!("cabd_multi_basic_pt{start}.cab")), None).unwrap();
        assert_eq!(a.info().volumes, 5, "opened from part {start}");
        assert_eq!(a.entries().len(), 3);
        for (i, (name, data)) in want.iter().enumerate() {
            assert_eq!(a.entries()[i].path, *name);
            assert_eq!(a.read_entry(i, 1 << 20).unwrap(), *data);
        }
    }
    // A missing last part: the files are reported, not extracted half-way.
    fs::remove_file(tmp.path().join("cabd_multi_basic_pt5.cab")).unwrap();
    let mut a = Archive::open(&tmp.path().join("cabd_multi_basic_pt1.cab"), None).unwrap();
    let rep = a.extract(&ExtractOptions { dest: tmp.path().join("x"), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!((rep.files, rep.skipped), (0, 3), "{rep:?}");
    assert!(rep.warnings.iter().all(|w| w.contains("next cabinet")), "{rep:?}");
    // A missing first part, opening the second.
    fs::remove_file(tmp.path().join("cabd_multi_basic_pt1.cab")).unwrap();
    let mut a = Archive::open(&tmp.path().join("cabd_multi_basic_pt2.cab"), None).unwrap();
    assert_eq!(a.entries().len(), 3);
    let t = a.test(&Progress::new()).unwrap();
    assert_eq!(t.failed.len(), 3);
}

#[test]
fn cab_reserved_areas() {
    for name in ["---", "--D", "-F-", "-FD", "H--", "H-D", "HF-", "HFD"] {
        let mut a = Archive::open(&libmspack(&format!("reserve_{name}.cab")), None).unwrap();
        assert_eq!(a.read_entry(0, 100).unwrap(), b"TEST\n", "{name}");
        assert_eq!(a.read_entry(1, 100).unwrap(), b"test\n", "{name}");
    }
}

/// libmspack's damaged and malicious cabinets (CVE reproducers and more):
/// errors are fine, panics and hangs are not.
#[test]
fn cab_hostile() {
    for f in fs::read_dir(fixtures().join("libmspack")).unwrap().flatten() {
        let p = f.path();
        let tmp = tempfile::tempdir().unwrap();
        if let Ok(mut a) = Archive::open(&p, None) {
            let _ = a.test(&Progress::new());
            let _ = a.extract(&ExtractOptions { dest: tmp.path().to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new());
        }
    }
}

#[test]
fn cab_damage() {
    // MSZIP data carries block checksums and a deflate structure: a flipped bit shows.
    crc_mismatch(&fixtures().join("mszip.cab"), |d| d.len() - 5000);
    for name in ["stored.cab", "mszip.cab", "utf8.cab"] {
        corrupt_loop(&fixtures().join(name));
    }
    for name in ["normal_2files_2folders.cab", "mszip_lzx_qtm.cab"] {
        corrupt_loop(&libmspack(name));
    }
}
