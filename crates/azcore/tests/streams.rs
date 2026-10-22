//! The legacy single-stream formats (.Z, .lz and their tar variants), the
//! text encodings (UUE, XXE, base64) and ZIPX methods, read against files made
//! by the real tools (compress, lzip, uuencode, 7-Zip).

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use azcore::{Archive, ExtractOptions, Format, Overwrite, Progress};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/streams")
}

fn extract(archive: &Path) -> (tempfile::TempDir, Archive) {
    let out = tempfile::tempdir().unwrap();
    let mut a = Archive::open(archive, None).unwrap_or_else(|e| panic!("{}: {e}", archive.display()));
    let r = a.extract(&ExtractOptions { dest: out.path().to_path_buf(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new()).unwrap();
    assert!(r.warnings.is_empty(), "{}: {:?}", archive.display(), r.warnings);
    let t = a.test(&Progress::new()).unwrap();
    assert!(t.failed.is_empty(), "{}: {:?}", archive.display(), t.failed);
    (out, a)
}

fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut m = BTreeMap::new();
    for e in walk(root) {
        let rel = e.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
        m.insert(rel, if e.is_dir() { Vec::new() } else { fs::read(&e).unwrap() });
    }
    m
}

fn walk(p: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for e in fs::read_dir(p).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            v.extend(walk(&path));
        }
        v.push(path);
    }
    v
}

#[test]
fn unix_compress_and_lzip() {
    let want = fs::read(fixtures().join("texto.txt")).unwrap();
    for (name, fmt) in [("texto.txt.Z", Format::Z), ("texto.txt.lz", Format::Lz)] {
        let (out, a) = extract(&fixtures().join(name));
        assert_eq!(a.format(), fmt);
        assert_eq!(fs::read(out.path().join("texto.txt")).unwrap(), want, "{name}");
    }
}

#[test]
fn tar_z_and_tar_lz() {
    let want = tree(&fixtures().join("arbol"));
    for (name, fmt) in [("arbol.tar.Z", Format::TarZ), ("arbol.tar.lz", Format::TarLz)] {
        let (out, a) = extract(&fixtures().join(name));
        assert_eq!(a.format(), fmt, "{name}");
        assert_eq!(tree(out.path()), want, "{name}");
    }
}

#[test]
fn renamed_files_are_found_by_content() {
    let dir = tempfile::tempdir().unwrap();
    for (name, fmt) in [("texto.txt.Z", Format::Z), ("texto.txt.lz", Format::Lz), ("arbol.tar.Z", Format::TarZ), ("dos.uue", Format::Uue)] {
        let p = dir.path().join(format!("{name}.dat"));
        fs::copy(fixtures().join(name), &p).unwrap();
        assert_eq!(azcore::format::detect(&p).unwrap(), fmt, "{name}");
    }
}

#[test]
fn uuencoded_files() {
    let (out, a) = extract(&fixtures().join("dos.uue"));
    let names: Vec<&str> = a.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, ["a.txt", "b.bin"]);
    assert_eq!(fs::read(out.path().join("a.txt")).unwrap(), fs::read(fixtures().join("arbol/a.txt")).unwrap());
    assert_eq!(fs::read(out.path().join("b.bin")).unwrap(), fs::read(fixtures().join("arbol/sub/b.bin")).unwrap());
    assert_eq!(a.entries()[1].size, 3000);

    let (out, _) = extract(&fixtures().join("base64.uue"));
    assert_eq!(fs::read(out.path().join("b64.bin")).unwrap(), fs::read(fixtures().join("arbol/sub/b.bin")).unwrap());

    let (out, _) = extract(&fixtures().join("hola.xxe"));
    assert_eq!(fs::read(out.path().join("hola.txt")).unwrap(), fs::read(fixtures().join("hola.txt")).unwrap());
}

#[test]
fn zipx_methods() {
    let want = tree(&fixtures().join("arbol"));
    for name in ["ppmd.zipx", "lzma.zip", "bzip2.zip", "d64.zip"] {
        let (out, _) = extract(&fixtures().join(name));
        assert_eq!(tree(out.path()), want, "{name}");
    }
}

/// A big file makes compress fill its table and send CLEAR codes, the
/// trickiest part of the format. Needs `compress` (ncompress) on PATH.
#[test]
fn big_unix_compress_with_table_resets() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("grande.bin");
    // Text that changes vocabulary halfway: the ratio drops and compress resets its table.
    let mut data = azcore::tools::bench_data(3 << 20);
    let mut s = 99u32;
    for b in data.iter_mut().skip(1 << 20).step_by(7) {
        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
        *b = (s >> 16) as u8;
    }
    fs::write(&src, &data).unwrap();
    for bits in ["10", "12", "16"] {
        let z = dir.path().join(format!("grande{bits}.bin.Z"));
        let Ok(out) = Command::new("compress").args(["-c", &format!("-b{bits}")]).arg(&src).output() else {
            eprintln!("compress not installed: skipped");
            return;
        };
        fs::write(&z, out.stdout).unwrap();
        let (got, _) = extract(&z);
        assert!(fs::read(got.path().join(format!("grande{bits}.bin"))).unwrap() == data, "-b{bits}");
    }
}

#[test]
fn damaged_streams_fail_cleanly() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["texto.txt.Z", "texto.txt.lz", "arbol.tar.Z", "dos.uue", "hola.xxe"] {
        let good = fs::read(fixtures().join(name)).unwrap();
        for cut in [good.len() / 3, good.len() / 2, good.len() - 5] {
            let p = dir.path().join(name);
            let mut bad = good.clone();
            bad.truncate(cut);
            if cut > 40 {
                bad[cut / 2] ^= 0x5A;
            }
            fs::write(&p, &bad).unwrap();
            // Any result is fine as long as nothing panics or hangs.
            if let Ok(mut a) = Archive::open(&p, None) {
                let out = dir.path().join("out");
                let _ = a.extract(&ExtractOptions { dest: out.clone(), overwrite: Overwrite::Replace, ..Default::default() }, None, &Progress::new());
                let _ = a.test(&Progress::new());
                let _ = fs::remove_dir_all(out);
            }
        }
    }
}
