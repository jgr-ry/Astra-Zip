//! End-to-end: create every format, read it back, test it, extract it and
//! compare with the originals byte for byte. Plus passwords, volumes, edits,
//! repair, conversion, RAR fixtures and hostile archives.

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

use azcore::{
    create, edit, read::ConflictAnswer, read::ConflictChoice, repair_zip, Archive, CreateOptions, EditOp, EditOptions, Error, ExtractOptions, Format, Level, Overwrite, Progress,
    ZipMethod,
};

fn fixture_tree(root: &Path) -> PathBuf {
    let src = root.join("Proyecto");
    fs::create_dir_all(src.join("docs/2024")).unwrap();
    fs::create_dir_all(src.join("vacía")).unwrap();
    fs::create_dir_all(src.join("código/src")).unwrap();
    fs::write(src.join("léeme.txt"), "Hola, Astra Zip 👋\n".repeat(50)).unwrap();
    fs::write(src.join("docs/2024/informe.md"), "# Informe\n".repeat(2000)).unwrap();
    fs::write(src.join("docs/日本.txt"), "テスト").unwrap();
    fs::write(src.join("código/src/main.rs"), "fn main() { println!(\"hi\"); }\n".repeat(300)).unwrap();
    fs::write(src.join("vacío.bin"), b"").unwrap();
    // incompressible "photo"
    let mut noise = vec![0u8; 300_000];
    let mut s = 12345u32;
    for b in noise.iter_mut() {
        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
        *b = (s >> 16) as u8;
    }
    fs::write(src.join("foto.jpg"), &noise).unwrap();
    // > 16 MiB and compressible: goes through the streaming, chunk-parallel path
    let big = azcore::tools::bench_data(17 << 20);
    fs::write(src.join("docs/grande.csv"), &big).unwrap();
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

fn roundtrip(fmt: Format, level: Level, method: ZipMethod, password: Option<&str>, encrypt_names: bool, solid: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let out = tmp.path().join(format!("out.{}", fmt.extension()));
    let opts = CreateOptions {
        output: out.clone(),
        format: fmt,
        sources: vec![src.clone()],
        level,
        zip_method: method,
        password: password.map(str::to_string),
        encrypt_names,
        solid,
        ..Default::default()
    };
    let report = create(&opts, &Progress::new()).unwrap_or_else(|e| panic!("{fmt:?} create: {e}"));
    assert!(report.output_bytes > 0);

    let mut a = if encrypt_names {
        assert!(matches!(Archive::open(&out, None), Err(Error::PasswordRequired)), "names should be hidden");
        Archive::open(&out, password).unwrap()
    } else {
        Archive::open(&out, None).unwrap()
    };
    assert_eq!(a.format(), fmt);
    let names: Vec<&str> = a.entries().iter().map(|e| e.path.as_str()).collect();
    assert!(names.contains(&"Proyecto/docs/日本.txt"), "{fmt:?}: {names:?}");
    assert!(names.contains(&"Proyecto/vacía"), "{fmt:?} keeps empty folders: {names:?}");

    if password.is_some() && !encrypt_names {
        let dest = tmp.path().join("nopass");
        let r = a.extract(&ExtractOptions { dest, ..Default::default() }, None, &Progress::new());
        assert!(matches!(r, Err(Error::PasswordRequired)), "{fmt:?}: {r:?}");
        assert!(
            a.set_password(Some("wrong")).is_err() || {
                let r = a.extract(&ExtractOptions { dest: tmp.path().join("wrongpass"), ..Default::default() }, None, &Progress::new());
                matches!(r, Err(Error::WrongPassword))
            }
        );
        a.set_password(password).unwrap();
    }

    let t = a.test(&Progress::new()).unwrap();
    assert!(t.failed.is_empty(), "{fmt:?} test: {:?}", t.failed);
    assert_eq!(t.ok, 7, "{fmt:?}");

    let dest = tmp.path().join("extracted");
    let rep = a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(rep.files, 7, "{fmt:?}");
    assert_eq!(snapshot(&src), snapshot(&dest.join("Proyecto")), "{fmt:?} content differs");
}

#[test]
fn zip_deflate() {
    roundtrip(Format::Zip, Level::Normal, ZipMethod::Deflate, None, false, true);
}
#[test]
fn zip_zstd() {
    roundtrip(Format::Zip, Level::Fast, ZipMethod::Zstd, None, false, true);
}
#[test]
fn zip_store() {
    roundtrip(Format::Zip, Level::Store, ZipMethod::Deflate, None, false, true);
}
#[test]
fn zip_aes() {
    roundtrip(Format::Zip, Level::Normal, ZipMethod::Deflate, Some("contraseña segura"), false, true);
}
#[test]
fn sevenz_solid() {
    roundtrip(Format::SevenZ, Level::Normal, ZipMethod::Deflate, None, false, true);
}
#[test]
fn sevenz_not_solid() {
    roundtrip(Format::SevenZ, Level::Fast, ZipMethod::Deflate, None, false, false);
}
#[test]
fn sevenz_encrypted_names() {
    roundtrip(Format::SevenZ, Level::Fastest, ZipMethod::Deflate, Some("pw"), true, true);
}
#[test]
fn sevenz_encrypted_data() {
    roundtrip(Format::SevenZ, Level::Fastest, ZipMethod::Deflate, Some("pw"), false, false);
}
#[test]
fn tar_plain() {
    roundtrip(Format::Tar, Level::Normal, ZipMethod::Deflate, None, false, true);
}
#[test]
fn tar_gz() {
    roundtrip(Format::TarGz, Level::Normal, ZipMethod::Deflate, None, false, true);
}
#[test]
fn tar_xz() {
    roundtrip(Format::TarXz, Level::Fast, ZipMethod::Deflate, None, false, true);
}
#[test]
fn tar_bz2() {
    roundtrip(Format::TarBz2, Level::Fast, ZipMethod::Deflate, None, false, true);
}
#[test]
fn tar_zst() {
    roundtrip(Format::TarZst, Level::Normal, ZipMethod::Deflate, None, false, true);
}

fn tool(name: &str) -> bool {
    Command::new("sh").arg("-c").arg(format!("command -v {name}")).output().is_ok_and(|o| o.status.success())
}

/// Our ZIPs and TARs must open in other tools too (Unix tools; CI runs it on Linux).
#[cfg(unix)]
#[test]
fn other_tools_read_our_archives() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    for (fmt, check) in [(Format::Zip, "unzip -tq"), (Format::TarGz, "tar -tzf"), (Format::TarXz, "tar -tJf"), (Format::TarBz2, "tar -tjf")] {
        let bin = check.split(' ').next().unwrap();
        if !tool(bin) {
            continue;
        }
        let out = tmp.path().join(format!("x.{}", fmt.extension()));
        create(&CreateOptions { output: out.clone(), format: fmt, sources: vec![src.clone()], overwrite: true, ..Default::default() }, &Progress::new()).unwrap();
        let st = Command::new("sh").arg("-c").arg(format!("{check} '{}' > /dev/null", out.display())).status().unwrap();
        assert!(st.success(), "{check} rejected our {fmt:?}");
    }
    // AES ZIP and 7z through Python (pyzipper / py7zr) when installed.
    if Command::new("python3").args(["-c", "import pyzipper, py7zr"]).status().is_ok_and(|s| s.success()) {
        let z = tmp.path().join("aes.zip");
        create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src.clone()], password: Some("clave".into()), ..Default::default() }, &Progress::new())
            .unwrap();
        let py = format!("import pyzipper\nz=pyzipper.AESZipFile('{}')\nz.setpassword(b'clave')\nassert z.testzip() is None\nprint(len(z.namelist()))", z.display());
        let o = Command::new("python3").args(["-c", &py]).output().unwrap();
        assert!(o.status.success(), "pyzipper: {}", String::from_utf8_lossy(&o.stderr));

        let s = tmp.path().join("enc.7z");
        create(
            &CreateOptions {
                output: s.clone(),
                format: Format::SevenZ,
                sources: vec![src.clone()],
                password: Some("clave".into()),
                encrypt_names: true,
                level: Level::Fastest,
                ..Default::default()
            },
            &Progress::new(),
        )
        .unwrap();
        let py = format!("import py7zr\nwith py7zr.SevenZipFile('{}', password='clave') as a:\n    assert a.test() in (None, True)\n    print(len(a.getnames()))", s.display());
        let o = Command::new("python3").args(["-c", &py]).output().unwrap();
        assert!(o.status.success(), "py7zr: {}", String::from_utf8_lossy(&o.stderr));
    }
}

#[test]
fn zip64_many_entries() {
    use azcore::zipw::build::{write_zip, Item, ItemData, ZipOptions};
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("many.zip");
    let items: Vec<Item> = (0..70_000).map(|i| Item { name: format!("d{i}"), data: ItemData::Dir, size: 0, mtime: 1_700_000_000, mode: 0o040755 }).collect();
    let zo = ZipOptions { method: ZipMethod::Deflate, level: 6, password: None, threads: 2, smart_store: true, comment: "zip64".into() };
    write_zip(fs::File::create(&out).unwrap(), items, &zo, &Progress::new()).unwrap();
    let a = Archive::open(&out, None).unwrap();
    assert_eq!(a.entries().len(), 70_000);
    assert_eq!(a.info().comment.as_deref(), Some("zip64"));
    if tool("unzip") {
        assert!(Command::new("unzip").args(["-tq"]).arg(&out).status().unwrap().success());
    }
}

#[test]
fn single_stream_formats() {
    for fmt in [Format::Gz, Format::Xz, Format::Bz2, Format::Zst] {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("datos.csv");
        fs::write(&f, azcore::tools::bench_data(3 << 20)).unwrap();
        let out = tmp.path().join(format!("datos.csv.{}", fmt.extension()));
        create(&CreateOptions { output: out.clone(), format: fmt, sources: vec![f.clone()], ..Default::default() }, &Progress::new()).unwrap();
        let mut a = Archive::open(&out, None).unwrap();
        assert_eq!(a.format(), fmt);
        assert_eq!(a.entries()[0].path, "datos.csv");
        let dest = tmp.path().join("x");
        a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
        assert_eq!(fs::read(dest.join("datos.csv")).unwrap(), fs::read(&f).unwrap(), "{fmt:?}");
        if fmt == Format::Gz && tool("gzip") {
            assert!(Command::new("gzip").arg("-t").arg(&out).status().unwrap().success());
        }
        if fmt == Format::Bz2 && tool("bzip2") {
            assert!(Command::new("bzip2").arg("-t").arg(&out).status().unwrap().success());
        }
    }
}

#[test]
fn volumes_split_and_read() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let out = tmp.path().join("partes.7z");
    let r = create(
        &CreateOptions { output: out.clone(), format: Format::SevenZ, sources: vec![src.clone()], level: Level::Fastest, volume_size: Some(1 << 20), ..Default::default() },
        &Progress::new(),
    )
    .unwrap();
    assert!(r.volumes.len() > 1);
    assert!(r.output.to_string_lossy().ends_with(".7z.001"));
    let mut a = Archive::open(&r.volumes[0], None).unwrap();
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(snapshot(&src), snapshot(&dest.join("Proyecto")));
    // opening a later piece opens the set
    assert!(Archive::open(&r.volumes[1], None).is_ok());
}

#[test]
fn zip_edits_are_lossless() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("e.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
    let extra = tmp.path().join("nuevo.txt");
    fs::write(&extra, "nuevo").unwrap();
    let ops = vec![
        EditOp::Delete { paths: vec!["Proyecto/foto.jpg".into()] },
        EditOp::Rename { from: "Proyecto/docs".into(), to: "Proyecto/documentos".into() },
        EditOp::NewFolder { path: "Proyecto/nueva".into() },
        EditOp::Add { sources: vec![extra.clone()], into: "Proyecto/nueva".into() },
        EditOp::Comment { text: "editado".into() },
    ];
    edit(&z, &ops, &EditOptions::default(), &Progress::new()).unwrap();
    let mut a = Archive::open(&z, None).unwrap();
    let names: Vec<String> = a.entries().iter().map(|e| e.path.clone()).collect();
    assert!(!names.iter().any(|n| n.ends_with("foto.jpg")));
    assert!(names.contains(&"Proyecto/documentos/2024/informe.md".to_string()));
    assert!(!names.iter().any(|n| n.starts_with("Proyecto/docs/")));
    assert!(names.contains(&"Proyecto/nueva/nuevo.txt".to_string()));
    assert_eq!(a.info().comment.as_deref(), Some("editado"));
    assert!(a.test(&Progress::new()).unwrap().failed.is_empty());
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(fs::read(dest.join("Proyecto/documentos/grande.csv")).unwrap(), fs::read(src.join("docs/grande.csv")).unwrap());
    if tool("unzip") {
        assert!(Command::new("unzip").args(["-tq"]).arg(&z).status().unwrap().success());
    }
}

#[test]
fn encrypted_zip_edit_keeps_encryption() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("aes.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src], password: Some("pw".into()), ..Default::default() }, &Progress::new()).unwrap();
    let extra = tmp.path().join("añadido.txt");
    fs::write(&extra, "secreto").unwrap();
    edit(&z, &[EditOp::Add { sources: vec![extra], into: String::new() }], &EditOptions { password: Some("pw".into()), ..Default::default() }, &Progress::new()).unwrap();
    let mut a = Archive::open(&z, None).unwrap();
    assert!(a.entries().iter().filter(|e| !e.is_dir).all(|e| e.encrypted));
    a.set_password(Some("pw")).unwrap();
    assert!(a.test(&Progress::new()).unwrap().failed.is_empty());
}

#[test]
fn sevenz_edit_rebuilds() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let s = tmp.path().join("e.7z");
    create(&CreateOptions { output: s.clone(), format: Format::SevenZ, sources: vec![src], level: Level::Fastest, ..Default::default() }, &Progress::new()).unwrap();
    edit(&s, &[EditOp::Delete { paths: vec!["Proyecto/código".into()] }], &EditOptions { level: Level::Fastest, ..Default::default() }, &Progress::new()).unwrap();
    let a = Archive::open(&s, None).unwrap();
    assert!(!a.entries().iter().any(|e| e.path.contains("código")));
    assert!(a.entries().iter().any(|e| e.path == "Proyecto/léeme.txt"));
}

#[test]
fn repair_recovers_a_cut_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("r.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
    // Cut off the central directory, like an interrupted download.
    let data = fs::read(&z).unwrap();
    let cut = data.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let broken = tmp.path().join("cortado.zip");
    fs::write(&broken, &data[..cut]).unwrap();
    assert!(Archive::open(&broken, None).is_err());

    let fixed = tmp.path().join("arreglado.zip");
    let rep = repair_zip(&broken, &fixed, false, &Progress::new()).unwrap();
    assert!(!rep.used_central_directory);
    assert!(rep.damaged.is_empty(), "{:?}", rep.damaged);
    let mut a = Archive::open(&fixed, None).unwrap();
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(snapshot(&src), snapshot(&dest.join("Proyecto")));

    // Now damage one entry's data: only that file is lost.
    let mut bad = data.clone();
    let pos = bad.windows(7).position(|w| w == b"# Infor").unwrap_or(0);
    let target = if pos > 0 { pos } else { data.len() / 3 };
    for b in &mut bad[target..target + 64] {
        *b ^= 0x5A;
    }
    let bad_path = tmp.path().join("dañado.zip");
    fs::write(&bad_path, &bad).unwrap();
    let rep = repair_zip(&bad_path, &tmp.path().join("ok.zip"), false, &Progress::new()).unwrap();
    assert!(rep.used_central_directory);
    assert!(rep.recovered >= 5);
}

#[cfg(unix)]
#[test]
fn streamed_zip_from_other_tools_is_repaired() {
    // Info-ZIP's "zip -fd" writes data descriptors when reading from stdin.
    if !tool("zip") {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let z = tmp.path().join("stream.zip");
    let st = Command::new("sh").arg("-c").arg(format!("printf 'hola mundo %.0s' $(seq 1 5000) | zip -q '{}' -", z.display())).status().unwrap();
    assert!(st.success());
    let data = fs::read(&z).unwrap();
    let cut = data.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    let broken = tmp.path().join("b.zip");
    fs::write(&broken, &data[..cut]).unwrap();
    let rep = repair_zip(&broken, &tmp.path().join("f.zip"), false, &Progress::new()).unwrap();
    assert_eq!(rep.recovered, 1);
}

#[test]
fn convert_zip_to_7z() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("c.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
    let out = tmp.path().join("c.7z");
    azcore::convert(&z, None, &CreateOptions { output: out.clone(), format: Format::SevenZ, level: Level::Fastest, ..Default::default() }, &Progress::new()).unwrap();
    let mut a = Archive::open(&out, None).unwrap();
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(snapshot(&src), snapshot(&dest.join("Proyecto")));
}

#[test]
fn rar_fixtures() {
    let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let tmp = tempfile::tempdir().unwrap();

    let mut a = Archive::open(&fx.join("version.rar"), None).unwrap();
    assert_eq!(a.format(), Format::Rar);
    assert_eq!(a.entries()[0].path, "VERSION");
    a.extract(&ExtractOptions { dest: tmp.path().join("v"), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(fs::read_to_string(tmp.path().join("v/VERSION")).unwrap(), "unrar-0.4.0");
    assert_eq!(a.read_entry(0, 100).unwrap(), b"unrar-0.4.0");
    assert!(a.test(&Progress::new()).unwrap().failed.is_empty());

    let mut c = Archive::open(&fx.join("crypted.rar"), None).unwrap();
    assert!(c.entries()[0].encrypted);
    let r = c.extract(&ExtractOptions { dest: tmp.path().join("c"), ..Default::default() }, None, &Progress::new());
    assert!(matches!(r, Err(Error::PasswordRequired)), "{r:?}");
    c.set_password(Some("unrar")).unwrap();
    c.extract(&ExtractOptions { dest: tmp.path().join("c"), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(fs::read_to_string(tmp.path().join("c/.gitignore")).unwrap(), "target\nCargo.lock\n");

    assert!(matches!(Archive::open(&fx.join("comment-hpw-password.rar"), None), Err(Error::PasswordRequired)));
    let h = Archive::open(&fx.join("comment-hpw-password.rar"), Some("password")).unwrap();
    assert!(h.info().encrypted_names);
    assert!(!h.entries().is_empty());

    assert!(Archive::open(&fx.join("solid.rar"), None).unwrap().info().solid);
    let u = Archive::open(&fx.join("unicode.rar"), None).unwrap();
    assert!(u.entries().iter().any(|e| !e.path.is_ascii()), "{:?}", u.entries());
}

#[test]
fn hostile_paths_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let z = tmp.path().join("evil.zip");
    {
        let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
        let o: zip::write::SimpleFileOptions = Default::default();
        w.start_file("bueno.txt", o).unwrap();
        w.write_all(b"ok").unwrap();
        w.start_file("../../fuera.txt", o).unwrap();
        w.write_all(b"evil").unwrap();
        w.finish().unwrap();
    }
    let mut a = Archive::open(&z, None).unwrap();
    let dest = tmp.path().join("dest");
    let r = a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new());
    assert!(matches!(r, Err(Error::UnsafePath(_))), "{r:?}");
    assert!(!tmp.path().join("fuera.txt").exists());
}

#[test]
fn conflicts_are_asked_once_with_apply_to_all() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("k.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src], ..Default::default() }, &Progress::new()).unwrap();
    let mut a = Archive::open(&z, None).unwrap();
    let dest = tmp.path().join("d");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    let asked = std::sync::atomic::AtomicUsize::new(0);
    let ask = |_c: &azcore::read::Conflict| {
        asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        ConflictAnswer { choice: ConflictChoice::Skip, apply_to_all: true }
    };
    let r = a.extract(&ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Ask, ..Default::default() }, Some(&ask), &Progress::new()).unwrap();
    assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 1);
    assert_eq!(r.files, 0);
    assert_eq!(r.skipped, 7);
    let r = a.extract(&ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Rename, ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(r.files, 7);
    assert!(dest.join("Proyecto/léeme (2).txt").exists());
}

#[test]
fn smart_destination_and_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let z = tmp.path().join("Proyecto.zip");
    create(&CreateOptions { output: z.clone(), format: Format::Zip, sources: vec![src.clone()], ..Default::default() }, &Progress::new()).unwrap();
    let a = Archive::open(&z, None).unwrap();
    // One top folder already, and it exists next to the zip: use a new folder.
    assert_eq!(a.smart_destination(tmp.path()), tmp.path().join("Proyecto (2)"));
    let empty = tmp.path().join("vacío");
    fs::create_dir_all(&empty).unwrap();
    assert_eq!(a.smart_destination(&empty), empty);

    let mut a = Archive::open(&z, None).unwrap();
    let p = Progress::new();
    p.cancel();
    let r = a.extract(&ExtractOptions { dest: tmp.path().join("c"), ..Default::default() }, None, &p);
    assert!(matches!(r, Err(Error::Cancelled)), "{r:?}");
}

#[test]
fn checksums() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("abc.txt");
    fs::write(&f, "abc").unwrap();
    let r = azcore::hash_files(&[f], &Progress::new());
    assert_eq!(r[0].crc32, "352441C2");
    assert_eq!(r[0].sha256, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(r[0].blake3, "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85");
}

// ── Regressions from the independent review ─────────────────────────────

#[test]
fn delete_sources_only_deletes_what_was_archived() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    fs::create_dir_all(proj.join("node_modules")).unwrap();
    fs::write(proj.join("keep.txt"), "a").unwrap();
    fs::write(proj.join("node_modules/dep.js"), "b").unwrap();
    // the archive goes inside the folder being compressed
    let out = proj.join("proj.zip");
    let opts =
        CreateOptions { output: out.clone(), format: Format::Zip, sources: vec![proj.clone()], exclude: vec!["node_modules".into()], delete_sources: true, ..Default::default() };
    create(&opts, &Progress::new()).unwrap();
    assert!(out.exists(), "the archive itself survives");
    assert!(proj.join("node_modules/dep.js").exists(), "excluded files are not deleted");
    assert!(!proj.join("keep.txt").exists());
}

#[test]
fn compressing_onto_itself_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("report.zip");
    fs::write(&f, vec![7u8; 100_000]).unwrap();
    let r = create(&CreateOptions { output: f.clone(), format: Format::Zip, sources: vec![f.clone()], overwrite: true, ..Default::default() }, &Progress::new());
    assert!(r.is_err());
    assert_eq!(fs::read(&f).unwrap().len(), 100_000);
}

#[cfg(unix)]
#[test]
fn symlink_chains_cannot_escape() {
    let tmp = tempfile::tempdir().unwrap();
    let t = tmp.path().join("evil.tar");
    {
        let mut b = tar::Builder::new(fs::File::create(&t).unwrap());
        for (name, target) in [("a/l", ".."), ("x", "a/l/.."), ("y", "x/..")] {
            let mut h = tar::Header::new_gnu();
            h.set_entry_type(tar::EntryType::Symlink);
            h.set_size(0);
            h.set_mode(0o777);
            b.append_link(&mut h, name, target).unwrap();
        }
        let mut h = tar::Header::new_gnu();
        h.set_size(5);
        h.set_mode(0o644);
        b.append_data(&mut h, "y/PWNED.txt", &b"pwned"[..]).unwrap();
        b.finish().unwrap();
    }
    let dest = tmp.path().join("out/dest");
    let mut a = Archive::open(&t, None).unwrap();
    let _ = a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new());
    assert!(!tmp.path().join("out/PWNED.txt").exists());
    assert!(!tmp.path().join("PWNED.txt").exists());
    // a link that stays inside is still created
    let ok = tmp.path().join("ok.tar");
    {
        let mut b = tar::Builder::new(fs::File::create(&ok).unwrap());
        let mut h = tar::Header::new_gnu();
        h.set_size(2);
        h.set_mode(0o644);
        b.append_data(&mut h, "lib/real.so", &b"so"[..]).unwrap();
        let mut h = tar::Header::new_gnu();
        h.set_entry_type(tar::EntryType::Symlink);
        h.set_size(0);
        b.append_link(&mut h, "lib/link.so", "real.so").unwrap();
        b.finish().unwrap();
    }
    let d2 = tmp.path().join("ok");
    Archive::open(&ok, None).unwrap().extract(&ExtractOptions { dest: d2.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(fs::read_link(d2.join("lib/link.so")).unwrap(), Path::new("real.so"));
}

fn damaged_7z(tmp: &Path, solid: bool) -> PathBuf {
    let src = tmp.join("cinco");
    fs::create_dir_all(&src).unwrap();
    for i in 0..5 {
        fs::write(src.join(format!("f{i}.txt")), format!("contenido {i} ").repeat(20_000)).unwrap();
    }
    let s = tmp.join(format!("d{solid}.7z"));
    create(&CreateOptions { output: s.clone(), format: Format::SevenZ, sources: vec![src], solid, level: Level::Fastest, ..Default::default() }, &Progress::new()).unwrap();
    let mut b = fs::read(&s).unwrap();
    b[40] ^= 0xFF; // inside the first packed stream
    fs::write(&s, &b).unwrap();
    s
}

#[test]
fn damaged_7z_edit_is_refused_and_other_blocks_survive() {
    let tmp = tempfile::tempdir().unwrap();
    for solid in [true, false] {
        let s = damaged_7z(tmp.path(), solid);
        let before = fs::read(&s).unwrap();
        let r = edit(&s, &[EditOp::NewFolder { path: "nueva".into() }], &EditOptions { level: Level::Fastest, ..Default::default() }, &Progress::new());
        assert!(r.is_err(), "solid={solid}: the edit must not drop files");
        assert_eq!(fs::read(&s).unwrap(), before, "original untouched");
        if !solid {
            let mut a = Archive::open(&s, None).unwrap();
            let rep = a.extract(&ExtractOptions { dest: tmp.path().join("x"), ..Default::default() }, None, &Progress::new()).unwrap();
            assert_eq!(rep.files, 4, "the undamaged blocks are still extracted");
            assert_eq!(rep.warnings.len(), 1);
            let t = a.test(&Progress::new()).unwrap();
            assert_eq!(t.failed.len(), 1);
            assert!(t.failed[0].path.ends_with(".txt"), "{:?}", t.failed);
        }
    }
}

#[test]
fn sevenz_edit_keeps_hidden_names() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("s");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("a.txt"), "a").unwrap();
    let s = tmp.path().join("h.7z");
    create(
        &CreateOptions { output: s.clone(), format: Format::SevenZ, sources: vec![src], password: Some("pw".into()), encrypt_names: true, ..Default::default() },
        &Progress::new(),
    )
    .unwrap();
    edit(&s, &[EditOp::NewFolder { path: "s/b".into() }], &EditOptions { password: Some("pw".into()), ..Default::default() }, &Progress::new()).unwrap();
    assert!(matches!(Archive::open(&s, None), Err(Error::PasswordRequired)));
}

#[test]
fn stale_volumes_are_never_mixed_in() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("bk");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("big.bin"), azcore::tools::bench_data(600_000)).unwrap();
    let out = tmp.path().join("bk.zip");
    let opts = |size, overwrite| CreateOptions {
        output: out.clone(),
        format: Format::Zip,
        sources: vec![src.clone()],
        level: Level::Store,
        volume_size: Some(size),
        overwrite,
        ..Default::default()
    };
    let first = create(&opts(100_000, false), &Progress::new()).unwrap();
    assert!(first.volumes.len() >= 6);
    // Without overwrite a new name is chosen; the old set is untouched.
    let second = create(&opts(300_000, false), &Progress::new()).unwrap();
    assert_ne!(second.output, first.output);
    assert!(Archive::open(&first.output, None).is_ok());
    // With overwrite, the old (longer) set is fully replaced.
    let third = create(&opts(300_000, true), &Progress::new()).unwrap();
    assert_eq!(third.output, first.output);
    assert!(!azcore::volumes::piece(&out, third.volumes.len() as u32 + 1).exists());
    let mut a = Archive::open(&third.output, None).unwrap();
    assert!(a.test(&Progress::new()).unwrap().failed.is_empty());
}

#[test]
fn fake_end_record_in_comment_is_ignored_by_edits() {
    let tmp = tempfile::tempdir().unwrap();
    let z = tmp.path().join("c.zip");
    {
        let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
        let o: zip::write::SimpleFileOptions = Default::default();
        for n in ["uno.txt", "dos.txt"] {
            w.start_file(n, o).unwrap();
            w.write_all(b"hola").unwrap();
        }
        let mut fake = b"PK\x05\x06".to_vec();
        fake.extend_from_slice(&[0u8; 18]);
        w.set_raw_comment(fake.into()).unwrap();
        w.finish().unwrap();
    }
    edit(&z, &[EditOp::NewFolder { path: "nueva".into() }], &EditOptions::default(), &Progress::new()).unwrap();
    // Readers (Info-ZIP included) are fooled by such a comment; the edit must
    // still keep every entry, which our own directory reader confirms.
    let (entries, _) = azcore::zipw::raw::read_central(&azcore::source::Source::open(&z).unwrap()).unwrap();
    let names: Vec<String> = entries.iter().map(|e| e.name_lossy().trim_end_matches('/').to_string()).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert!(names.contains(&"uno.txt") && names.contains(&"dos.txt") && names.contains(&"nueva"), "{names:?}");
}

#[test]
fn self_extracting_exe_is_a_valid_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let src = fixture_tree(tmp.path());
    let stub = tmp.path().join("azsfx.exe");
    fs::write(&stub, b"MZ fake extractor program".repeat(1000)).unwrap();
    let out = tmp.path().join("Proyecto.zip");
    let r =
        create(&CreateOptions { output: out, format: Format::Zip, sources: vec![src.clone()], sfx: true, sfx_stub: Some(stub.clone()), ..Default::default() }, &Progress::new())
            .unwrap();
    assert_eq!(r.output.extension().unwrap(), "exe");
    let bytes = fs::read(&r.output).unwrap();
    assert!(bytes.starts_with(&fs::read(&stub).unwrap()));
    let mut a = Archive::open(&r.output, None).unwrap();
    assert_eq!(a.format(), Format::Zip);
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(snapshot(&src), snapshot(&dest.join("Proyecto")));
    if tool("unzip") {
        assert!(Command::new("unzip").args(["-tq"]).arg(&r.output).status().unwrap().success());
    }
    // a password can't be asked by the extractor
    let pw = create(
        &CreateOptions {
            output: tmp.path().join("p.zip"),
            format: Format::Zip,
            sources: vec![src],
            sfx: true,
            sfx_stub: Some(stub),
            password: Some("x".into()),
            ..Default::default()
        },
        &Progress::new(),
    );
    assert!(pw.is_err());
}

#[test]
fn converting_a_damaged_archive_says_what_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let (a, b) = (tmp.path().join("a.txt"), tmp.path().join("b.txt"));
    fs::write(&a, "good").unwrap();
    fs::write(&b, "THIS-ONE-BREAKS").unwrap();
    let z = tmp.path().join("d.zip");
    create(&CreateOptions { output: z.clone(), sources: vec![a, b], level: Level::Store, zip_method: ZipMethod::Store, ..Default::default() }, &Progress::new()).unwrap();
    let mut raw = fs::read(&z).unwrap();
    let at = raw.windows(15).position(|w| w == b"THIS-ONE-BREAKS").unwrap();
    raw[at] ^= 0xFF;
    fs::write(&z, raw).unwrap();
    let out = tmp.path().join("d.7z");
    let rep = azcore::convert(&z, None, &CreateOptions { output: out, format: Format::SevenZ, ..Default::default() }, &Progress::new()).unwrap();
    assert_eq!(rep.files, 1);
    assert!(rep.warnings.iter().any(|w| w.contains("b.txt")), "{:?}", rep.warnings);
}

#[test]
fn more_than_999_pieces_can_be_read_back() {
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("a.bin");
    let data = azcore::tools::bench_data(120_000);
    fs::write(&src, &data).unwrap();
    let out = tmp.path().join("a.zip");
    let o = CreateOptions { output: out, sources: vec![src], level: Level::Store, zip_method: ZipMethod::Store, volume_size: Some(100), ..Default::default() };
    let rep = create(&o, &Progress::new()).unwrap();
    assert!(rep.volumes.len() > 1000);
    let mut a = Archive::open(&rep.volumes[0], None).unwrap();
    let dest = tmp.path().join("x");
    a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert_eq!(fs::read(dest.join("a.bin")).unwrap(), data);
    drop(a);
    // The last piece finds its set too, and joining takes every piece.
    assert_eq!(azcore::source::volume_set(rep.volumes.last().unwrap()).len(), rep.volumes.len());
    let joined = azcore::volumes::join(&rep.volumes[0], &Progress::new()).unwrap();
    assert!(Archive::open(&joined, None).is_ok());
}

#[test]
fn splitting_never_replaces_another_files_pieces() {
    let tmp = tempfile::tempdir().unwrap();
    let f = tmp.path().join("video.mp4");
    fs::write(&f, vec![1u8; 250]).unwrap();
    // Pieces of something else, under the same name.
    fs::write(tmp.path().join("video.mp4.001"), "other").unwrap();
    fs::write(tmp.path().join("video.mp4.002"), "other").unwrap();
    let r = azcore::volumes::split(&f, 100, &Progress::new());
    assert_eq!(fs::read(tmp.path().join("video.mp4.001")).unwrap(), b"other");
    assert_eq!(fs::read(tmp.path().join("video.mp4.002")).unwrap(), b"other");
    assert!(r.is_err());
    assert_eq!(fs::read(&f).unwrap(), vec![1u8; 250], "the file stays whole");
}

/// Something edited while the archive was being made is not in it as it is now.
#[test]
fn delete_sources_keeps_a_file_that_changed_meanwhile() {
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("proj");
    fs::create_dir_all(&proj).unwrap();
    let (doc, big) = (proj.join("a.txt"), proj.join("big.bin"));
    fs::write(&doc, "first").unwrap();
    fs::write(&big, azcore::tools::bench_data(64 << 20)).unwrap();
    let progress = Progress::new();
    let (p, d) = (progress.clone(), doc.clone());
    let editor = std::thread::spawn(move || {
        while p.snapshot().phase != "verify" {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        fs::write(d, "first, and what I added later").unwrap();
    });
    let o = CreateOptions { output: tmp.path().join("p.zip"), sources: vec![proj], delete_sources: true, ..Default::default() };
    let rep = create(&o, &progress).unwrap();
    editor.join().unwrap();
    assert!(!big.exists());
    assert_eq!(fs::read_to_string(&doc).unwrap(), "first, and what I added later");
    assert!(rep.warnings.iter().any(|w| w.contains("a.txt")), "{:?}", rep.warnings);
}
