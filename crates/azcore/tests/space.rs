//! Space-saving extraction and jobs that continue after a crash: the
//! archive is used up as files come out, a killed process leaves a job that
//! continues to the same result, damaged files are never lost.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
};

use azcore::{create, resume, Archive, CreateOptions, ExtractOptions, Format, Level, Overwrite, Progress};

/// One journal folder for this test process (and the children it starts).
fn journal_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::var_os("AZ_TEST_JOURNAL").map(PathBuf::from).unwrap_or_else(|| tempfile::tempdir().unwrap().keep().join("jobs"));
        azcore::journal::set_dir(&d);
        d
    })
    .clone()
}

/// The journal folder and the truncate switch are global: one test at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static M: Mutex<()> = Mutex::new(());
    M.lock().unwrap_or_else(|e| e.into_inner())
}

fn noise(n: usize, seed: u32) -> Vec<u8> {
    let mut s = seed;
    (0..n)
        .map(|_| {
            s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (s >> 16) as u8
        })
        .collect()
}

fn tree(root: &Path) -> PathBuf {
    let src = root.join("Juego");
    fs::create_dir_all(src.join("datos/mapas")).unwrap();
    fs::create_dir_all(src.join("vacía")).unwrap();
    for i in 0..40u32 {
        let dir = if i % 3 == 0 { "datos/mapas" } else { "datos" };
        let body = if i % 2 == 0 { noise(200_000 + (i as usize * 7919) % 300_000, i + 1) } else { format!("nivel {i}\n").repeat(20_000 + i as usize * 100).into_bytes() };
        fs::write(src.join(dir).join(format!("pieza{i:02}.dat")), body).unwrap();
    }
    fs::write(src.join("léeme.txt"), "Hola 👋").unwrap();
    fs::write(src.join("vacío.bin"), b"").unwrap();
    src
}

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

fn make(root: &Path, format: Format, solid: bool) -> (PathBuf, PathBuf) {
    let src = tree(root);
    let out = root.join("descargas").join(format!("Juego.{}", format.extension()));
    fs::create_dir_all(out.parent().unwrap()).unwrap();
    let opts = CreateOptions { output: out.clone(), format, sources: vec![src.clone()], level: Level::Fast, solid, ..Default::default() };
    let r = create(&opts, &Progress::new()).unwrap();
    (src, r.output)
}

fn extract_opts(dest: &Path) -> ExtractOptions {
    ExtractOptions { dest: dest.to_path_buf(), overwrite: Overwrite::Rename, save_space: true, threads: 3, ..Default::default() }
}

fn check_same(src: &Path, dest: &Path) {
    let a = snapshot(src);
    let b = snapshot(&dest.join("Juego"));
    assert_eq!(a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
    assert!(a == b, "contents differ");
    // No temporary names left behind.
    assert!(!b.keys().any(|k| k.ends_with(".azpart")));
}

fn run_save_space(format: Format, solid: bool, truncate: bool) {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(truncate);
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), format, solid);
    let dest = dir.path().join("juegos");
    let mut a = Archive::open(&archive, None).unwrap();
    let r = a.extract(&extract_opts(&dest), None, &Progress::new()).unwrap();
    drop(a);
    assert!(r.save_space && r.archive_removed, "{r:?}");
    assert!(!archive.exists());
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    check_same(&src, &dest);
    assert!(azcore::journal::pending().is_empty());
    azcore::testing::force_truncate(false);
}

#[test]
fn zip_punch() {
    run_save_space(Format::Zip, false, false);
}

#[test]
fn zip_truncate() {
    run_save_space(Format::Zip, false, true);
}

#[test]
fn sevenz_blocks_punch() {
    run_save_space(Format::SevenZ, false, false);
}

#[test]
fn sevenz_blocks_truncate() {
    run_save_space(Format::SevenZ, false, true);
}

#[test]
fn solid_7z_is_refused_with_a_reason() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let (_, archive) = make(dir.path(), Format::SevenZ, true);
    let mut a = Archive::open(&archive, None).unwrap();
    let err = a.extract(&extract_opts(&dir.path().join("x")), None, &Progress::new()).unwrap_err();
    assert!(err.to_string().contains("solid"), "{err}");
    assert!(archive.exists());
}

#[test]
fn tar_gz_is_refused() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let (_, archive) = make(dir.path(), Format::TarGz, false);
    let mut a = Archive::open(&archive, None).unwrap();
    let err = a.extract(&extract_opts(&dir.path().join("x")), None, &Progress::new()).unwrap_err();
    assert!(err.to_string().contains("format"), "{err}");
}

/// Pausing (cancel) keeps the job; continuing finishes it.
fn pause_and_continue(format: Format, truncate: bool) {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(truncate);
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), format, false);
    let before = fs::metadata(&archive).unwrap().len();
    let dest = dir.path().join("juegos");
    let progress = Progress::new();
    let watcher = {
        let p = progress.clone();
        std::thread::spawn(move || {
            while p.snapshot().files_done < 15 {
                std::thread::yield_now();
            }
            p.cancel();
        })
    };
    let mut a = Archive::open(&archive, None).unwrap();
    let err = a.extract(&extract_opts(&dest), None, &progress).unwrap_err();
    watcher.join().unwrap();
    drop(a);
    assert!(matches!(err, azcore::Error::Paused), "{err:?}");
    let pending = azcore::journal::pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert!(pending[0].consuming && pending[0].files_done > 0);
    if truncate {
        assert!(fs::metadata(&archive).map(|m| m.len()).unwrap_or(0) < before, "the archive should be shorter");
    }
    let out = resume::resume(&pending[0].id, None, &Progress::new()).unwrap();
    let resume::Outcome::Extract(r) = out else { panic!("not an extraction") };
    assert!(r.archive_removed, "{r:?}");
    assert!(!archive.exists());
    check_same(&src, &dest);
    assert!(azcore::journal::pending().is_empty());
    azcore::testing::force_truncate(false);
}

#[test]
fn pause_continue_zip_punch() {
    pause_and_continue(Format::Zip, false);
}

#[test]
fn pause_continue_zip_truncate() {
    pause_and_continue(Format::Zip, true);
}

#[test]
fn pause_continue_7z_truncate() {
    pause_and_continue(Format::SevenZ, true);
}

/// The child half of `killed_mid_extraction`: extracts and kills its own
/// process (no cleanup at all, like a power cut) once part of the archive
/// has been released.
#[test]
fn crash_child() {
    let Some(archive) = std::env::var_os("AZ_CRASH_ARCHIVE") else { return };
    journal_dir();
    azcore::testing::force_truncate(std::env::var_os("AZ_CRASH_TRUNCATE").is_some());
    let dest = PathBuf::from(std::env::var_os("AZ_CRASH_DEST").unwrap());
    let progress = Progress::new();
    let p = progress.clone();
    let jdir = journal_dir();
    std::thread::spawn(move || loop {
        let logged = fs::read_dir(&jdir).ok().into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "log") && e.metadata().is_ok_and(|m| m.len() > 0));
        if logged && p.snapshot().files_done >= 20 {
            std::process::abort();
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    });
    let mut a = Archive::open(Path::new(&archive), None).unwrap();
    let _ = a.extract(&extract_opts(&dest), None, &progress);
    // Finished before the kill: tell the parent.
    std::process::exit(3);
}

fn killed_mid_extraction(format: Format, truncate: bool) {
    let _g = serial();
    let jdir = journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), format, false);
    let dest = dir.path().join("juegos");
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["crash_child", "--exact", "--nocapture", "--test-threads=1"]).env("AZ_CRASH_ARCHIVE", &archive).env("AZ_CRASH_DEST", &dest).env("AZ_TEST_JOURNAL", &jdir);
    if truncate {
        cmd.env("AZ_CRASH_TRUNCATE", "1");
    }
    let status = cmd.status().unwrap();
    assert!(!status.success() && status.code() != Some(3), "the child should have died mid-way: {status:?}");
    let pending = azcore::journal::pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    let out = resume::resume(&pending[0].id, None, &Progress::new()).unwrap();
    let resume::Outcome::Extract(r) = out else { panic!() };
    assert!(r.archive_removed && r.warnings.is_empty(), "{r:?}");
    check_same(&src, &dest);
    assert!(azcore::journal::pending().is_empty());
}

#[test]
fn killed_zip_punch() {
    killed_mid_extraction(Format::Zip, false);
}

#[test]
fn killed_zip_truncate() {
    killed_mid_extraction(Format::Zip, true);
}

#[test]
fn killed_7z_punch() {
    killed_mid_extraction(Format::SevenZ, false);
}

/// A damaged file keeps its copy: the used-up ZIP ends up holding only it.
#[test]
fn damaged_entry_is_kept_in_the_archive() {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(false);
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(&src).unwrap();
    for i in 0..6 {
        fs::write(src.join(format!("f{i}.bin")), noise(100_000, i + 7)).unwrap();
    }
    let archive = dir.path().join("a.zip");
    let opts = CreateOptions { output: archive.clone(), format: Format::Zip, sources: vec![src.clone()], level: Level::Store, ..Default::default() };
    create(&opts, &Progress::new()).unwrap();
    // Flip bytes in the middle of the third file's data.
    let mut data = fs::read(&archive).unwrap();
    let needle = &noise(100_000, 2 + 7)[50_000..50_016];
    let at = data.windows(16).position(|w| w == needle).unwrap();
    data[at] ^= 0xFF;
    fs::write(&archive, &data).unwrap();
    let dest = dir.path().join("out");
    let mut a = Archive::open(&archive, None).unwrap();
    let r = a.extract(&extract_opts(&dest), None, &Progress::new()).unwrap();
    drop(a);
    assert!(!r.archive_removed && !r.warnings.is_empty(), "{r:?}");
    let left = Archive::open(&archive, None).unwrap();
    let names: Vec<&str> = left.entries().iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, vec!["src/f2.bin"]);
    for i in [0, 1, 3, 4, 5] {
        assert_eq!(fs::read(dest.join(format!("src/f{i}.bin"))).unwrap(), noise(100_000, i + 7));
    }
}

/// Normal (not space-saving) extraction: a paused job continues and the
/// archive is left alone.
#[test]
fn normal_job_continues() {
    let _g = serial();
    journal_dir();
    azcore::testing::journal_min(1);
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), Format::Zip, false);
    let dest = dir.path().join("juegos");
    let progress = Progress::new();
    let p = progress.clone();
    let w = std::thread::spawn(move || {
        while p.snapshot().files_done < 10 {
            std::thread::yield_now();
        }
        p.cancel();
    });
    let mut a = Archive::open(&archive, None).unwrap();
    let opts = ExtractOptions { save_space: false, ..extract_opts(&dest) };
    // A normal cancel is a cancel: the job is not kept.
    let err = a.extract(&opts, None, &progress).unwrap_err();
    w.join().unwrap();
    assert!(matches!(err, azcore::Error::Cancelled), "{err:?}");
    assert!(azcore::journal::pending().is_empty());
    let r = a.extract(&ExtractOptions { overwrite: Overwrite::Replace, ..opts }, None, &Progress::new()).unwrap();
    assert!(!r.archive_removed && archive.exists());
    check_same(&src, &dest);
    azcore::testing::journal_min(256 << 20);
}

/// Files skipped because the user kept theirs are never given up: the
/// archive ends as a valid one holding just them (ZIP rewritten in place,
/// 7z repacked), in both ways of giving space back.
fn kept_by_choice(format: Format, truncate: bool) {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(truncate);
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), format, false);
    let dest = dir.path().join("juegos");
    // The user already has two of the files, different from the archive's.
    let mine = ["Juego/datos/pieza01.dat", "Juego/datos/mapas/pieza39.dat"];
    for m in mine {
        fs::create_dir_all(dest.join(m).parent().unwrap()).unwrap();
        fs::write(dest.join(m), b"mi version").unwrap();
    }
    let mut a = Archive::open(&archive, None).unwrap();
    let opts = ExtractOptions { overwrite: Overwrite::Skip, ..extract_opts(&dest) };
    let r = a.extract(&opts, None, &Progress::new()).unwrap();
    drop(a);
    assert!(!r.archive_removed, "{r:?}");
    for m in mine {
        assert_eq!(fs::read(dest.join(m)).unwrap(), b"mi version");
    }
    // What is left opens with any reader and holds exactly the two skipped files.
    let mut left = Archive::open(&archive, None).unwrap();
    let mut names: Vec<String> = left.entries().iter().filter(|e| !e.is_dir).map(|e| e.path.clone()).collect();
    names.sort();
    let mut want = mine.map(String::from).to_vec();
    want.sort();
    if format == Format::Tar {
        // A TAR can only be cut from its end: files before the kept ones stay too.
        assert!(want.iter().all(|w| names.contains(w)), "{names:?}");
    } else {
        assert_eq!(names, want);
    }
    let check = tempfile::tempdir().unwrap();
    left.extract(&ExtractOptions { dest: check.path().into(), ..Default::default() }, None, &Progress::new()).unwrap();
    for m in mine {
        assert_eq!(fs::read(check.path().join(m)).unwrap(), fs::read(src.parent().unwrap().join(m)).unwrap());
    }
    assert!(azcore::journal::pending().is_empty());
    azcore::testing::force_truncate(false);
}

#[test]
fn kept_zip_punch() {
    kept_by_choice(Format::Zip, false);
}

#[test]
fn kept_zip_truncate() {
    kept_by_choice(Format::Zip, true);
}

#[test]
fn kept_7z_punch() {
    kept_by_choice(Format::SevenZ, false);
}

#[test]
fn kept_7z_truncate() {
    kept_by_choice(Format::SevenZ, true);
}

/// "Stop here" on a half-used archive gives back a normal archive with
/// everything not extracted yet; nothing is lost.
fn stop_here(format: Format, truncate: bool) {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(truncate);
    let dir = tempfile::tempdir().unwrap();
    let (src, archive) = make(dir.path(), format, false);
    let dest = dir.path().join("juegos");
    let progress = Progress::new();
    let p = progress.clone();
    let w = std::thread::spawn(move || {
        while p.snapshot().files_done < 15 {
            std::thread::yield_now();
        }
        p.cancel();
    });
    let mut a = Archive::open(&archive, None).unwrap();
    assert!(matches!(a.extract(&extract_opts(&dest), None, &progress), Err(azcore::Error::Paused)));
    w.join().unwrap();
    drop(a);
    let pending = azcore::journal::pending();
    resume::discard(&pending[0].id, None).unwrap();
    assert!(azcore::journal::pending().is_empty());
    // Extracted files + what the archive still holds = everything.
    let left = tempfile::tempdir().unwrap();
    Archive::open(&archive, None).unwrap().extract(&ExtractOptions { dest: left.path().into(), ..Default::default() }, None, &Progress::new()).unwrap();
    let mut all = snapshot(&dest.join("Juego"));
    let rest = snapshot(&left.path().join("Juego"));
    assert!(!rest.is_empty());
    for (k, v) in rest {
        if v.is_some() {
            assert!(all.insert(k.clone(), v).is_none_or(|old| old.is_none()), "{k} both extracted and left");
        }
    }
    assert!(all == snapshot(&src), "something was lost");
    azcore::testing::force_truncate(false);
}

#[test]
fn stop_here_zip_truncate() {
    stop_here(Format::Zip, true);
}

#[test]
fn stop_here_7z_truncate() {
    stop_here(Format::SevenZ, true);
}

#[test]
fn stop_here_7z_punch() {
    stop_here(Format::SevenZ, false);
}

/// Another file put under the archive's name is never touched by a continued job.
#[test]
fn a_different_archive_is_refused() {
    let _g = serial();
    journal_dir();
    azcore::testing::force_truncate(false);
    let dir = tempfile::tempdir().unwrap();
    let (_, archive) = make(dir.path(), Format::Zip, false);
    let dest = dir.path().join("juegos");
    let progress = Progress::new();
    let p = progress.clone();
    let w = std::thread::spawn(move || {
        while p.snapshot().files_done < 10 {
            std::thread::yield_now();
        }
        p.cancel();
    });
    let mut a = Archive::open(&archive, None).unwrap();
    let _ = a.extract(&extract_opts(&dest), None, &progress);
    w.join().unwrap();
    drop(a);
    // A new download under the same name.
    let fresh = fs::read(&archive).unwrap();
    fs::remove_file(&archive).unwrap();
    fs::write(&archive, &fresh).unwrap();
    let before = fs::read(&archive).unwrap();
    let pending = azcore::journal::pending();
    assert!(resume::resume(&pending[0].id, None, &Progress::new()).is_err());
    assert!(resume::discard(&pending[0].id, None).is_err());
    assert_eq!(fs::read(&archive).unwrap(), before);
    // Clean up the journal for the other tests.
    let jd = journal_dir();
    for e in fs::read_dir(&jd).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with(&pending[0].id) {
            let _ = fs::remove_file(e.path());
        }
    }
}

#[test]
fn tar_from_the_end() {
    run_save_space(Format::Tar, false, false);
}

#[test]
fn pause_continue_tar() {
    pause_and_continue(Format::Tar, true);
}

#[test]
fn kept_tar() {
    kept_by_choice(Format::Tar, true);
}

#[test]
fn stop_here_tar() {
    stop_here(Format::Tar, true);
}

/// Checking first: a damaged archive is refused before any byte of it goes.
#[test]
fn verify_first_touches_nothing_when_damaged() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    fs::create_dir_all(&src).unwrap();
    for i in 0..4 {
        fs::write(src.join(format!("f{i}.bin")), noise(80_000, i + 3)).unwrap();
    }
    let archive = dir.path().join("a.zip");
    create(&CreateOptions { output: archive.clone(), format: Format::Zip, sources: vec![src.clone()], level: Level::Store, ..Default::default() }, &Progress::new()).unwrap();
    let mut data = fs::read(&archive).unwrap();
    let needle = &noise(80_000, 2 + 3)[40_000..40_016];
    let at = data.windows(16).position(|w| w == needle).unwrap();
    data[at] ^= 0xFF;
    fs::write(&archive, &data).unwrap();
    let mut a = Archive::open(&archive, None).unwrap();
    let opts = ExtractOptions { verify_first: true, ..extract_opts(&dir.path().join("out")) };
    let err = a.extract(&opts, None, &Progress::new()).unwrap_err();
    assert!(matches!(err, azcore::Error::Corrupt(_)), "{err:?}");
    assert_eq!(fs::read(&archive).unwrap(), data);
    assert!(azcore::journal::pending().is_empty());
}
