//! "Move into the archive": originals go as their copies are safely in the
//! ZIP; a paused, killed or settled job never loses a file.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Mutex, OnceLock},
};

use azcore::{create, resume, Archive, CreateOptions, ExtractOptions, Format, Level, Progress};

fn journal_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = std::env::var_os("AZ_TEST_JOURNAL").map(PathBuf::from).unwrap_or_else(|| tempfile::tempdir().unwrap().keep().join("jobs"));
        azcore::journal::set_dir(&d);
        d
    })
    .clone()
}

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
    let src = root.join("Partidas");
    fs::create_dir_all(src.join("slot1/capturas")).unwrap();
    fs::create_dir_all(src.join("vacía")).unwrap();
    for i in 0..300u32 {
        let dir = if i % 4 == 0 { "slot1/capturas" } else { "slot1" };
        let body = if i % 2 == 0 { noise(20_000 + (i as usize * 331) % 50_000, i + 1) } else { format!("partida {i}\n").repeat(2_000).into_bytes() };
        fs::write(src.join(dir).join(format!("f{i:03}.sav")), body).unwrap();
    }
    // One big file streamed in pieces.
    fs::write(src.join("mundo.bin"), noise(20 << 20, 99)).unwrap();
    src
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    fn walk(base: &Path, p: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(p) else { return };
        for e in rd.flatten() {
            let path = e.path();
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                walk(base, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    walk(root, root, &mut out);
    out
}

fn archive_files(archive: &Path, password: Option<&str>) -> BTreeMap<String, Vec<u8>> {
    let dir = tempfile::tempdir().unwrap();
    let mut a = Archive::open(archive, password).unwrap();
    let r = a.extract(&ExtractOptions { dest: dir.path().to_path_buf(), ..Default::default() }, None, &Progress::new()).unwrap();
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    snapshot(dir.path())
}

fn opts(src: &Path, out: &Path) -> CreateOptions {
    CreateOptions { output: out.to_path_buf(), format: Format::Zip, sources: vec![src.to_path_buf()], level: Level::Fast, move_files: true, threads: 3, ..Default::default() }
}

#[test]
fn files_move_into_the_zip() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let r = create(&opts(&src, &out), &Progress::new()).unwrap();
    assert_eq!(r.moved_files, 301, "{r:?}");
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert!(!src.exists(), "the emptied folders go too");
    assert_eq!(archive_files(&out, None), before);
    assert!(azcore::journal::pending().is_empty());
}

#[test]
fn only_zip_can_move() {
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let o = CreateOptions { format: Format::SevenZ, ..opts(&src, &dir.path().join("x.7z")) };
    assert!(create(&o, &Progress::new()).is_err());
    assert!(src.join("mundo.bin").exists());
}

/// Pauses the job once `gone` was moved (deleted) into the archive.
fn pause_when_moved(progress: &Progress, gone: PathBuf) -> std::thread::JoinHandle<()> {
    let p = progress.clone();
    std::thread::spawn(move || {
        while gone.exists() && !p.is_cancelled() {
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
        p.cancel();
    })
}

#[test]
fn paused_move_continues() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let progress = Progress::new();
    let w = pause_when_moved(&progress, src.join("mundo.bin"));
    let err = create(&opts(&src, &out), &progress).unwrap_err();
    w.join().unwrap();
    assert!(matches!(err, azcore::Error::Paused), "{err:?}");
    let pending = azcore::journal::pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    assert!(pending[0].moving && pending[0].kind == "create");
    // Some originals are gone already (they're in the unfinished archive).
    assert!(!src.join("mundo.bin").exists());
    let r = resume::resume(&pending[0].id, None, &Progress::new()).unwrap();
    let resume::Outcome::Create(r) = r else { panic!() };
    assert_eq!(r.moved_files, 301);
    assert_eq!(archive_files(&out, None), before);
    assert!(azcore::journal::pending().is_empty());
}

#[test]
fn settled_move_loses_nothing() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let progress = Progress::new();
    let w = pause_when_moved(&progress, src.join("mundo.bin"));
    let _ = create(&opts(&src, &out), &progress).unwrap_err();
    w.join().unwrap();
    let pending = azcore::journal::pending();
    resume::discard(&pending[0].id, None).unwrap();
    assert!(azcore::journal::pending().is_empty());
    // What is in the archive plus what stayed on disk is everything.
    let mut all = archive_files(&out, None);
    let left = snapshot(dir.path());
    let in_zip = all.len();
    assert!(in_zip > 0);
    for (k, v) in left {
        if k == "Partidas.zip" {
            continue;
        }
        assert!(all.insert(k, v).is_none(), "a file is both in the archive and on disk");
    }
    let mut expected = before.clone();
    expected.retain(|k, _| k != "Partidas.zip");
    assert_eq!(all, expected);
}

#[test]
fn password_is_asked_again_to_continue() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let progress = Progress::new();
    let w = pause_when_moved(&progress, src.join("mundo.bin"));
    let o = CreateOptions { password: Some("clave secreta".into()), ..opts(&src, &out) };
    let _ = create(&o, &progress).unwrap_err();
    w.join().unwrap();
    let pending = azcore::journal::pending();
    assert!(pending[0].needs_password);
    // The password is not in the journal.
    let record = fs::read_to_string(journal_dir().join(format!("{}.json", pending[0].id))).unwrap();
    assert!(!record.contains("clave secreta"));
    assert!(matches!(resume::resume(&pending[0].id, None, &Progress::new()), Err(azcore::Error::PasswordRequired)));
    resume::resume(&pending[0].id, Some("clave secreta"), &Progress::new()).unwrap();
    assert_eq!(archive_files(&out, Some("clave secreta")), before);
}

/// Child half of `killed_mid_move`.
#[test]
fn move_child() {
    let Some(src) = std::env::var_os("AZ_MOVE_SRC") else { return };
    let jdir = journal_dir();
    let out = PathBuf::from(std::env::var_os("AZ_MOVE_OUT").unwrap());
    let progress = Progress::new();
    let p = progress.clone();
    std::thread::spawn(move || loop {
        let logged = fs::read_dir(&jdir).ok().into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x == "log") && e.metadata().is_ok_and(|m| m.len() > 0));
        if logged && p.snapshot().files_done >= 200 {
            std::process::abort();
        }
        std::thread::sleep(std::time::Duration::from_micros(200));
    });
    let _ = create(&opts(Path::new(&src), &out), &progress);
    std::process::exit(3);
}

#[test]
fn killed_mid_move() {
    let _g = serial();
    let jdir = journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["move_child", "--exact", "--nocapture", "--test-threads=1"])
        .env("AZ_MOVE_SRC", &src)
        .env("AZ_MOVE_OUT", &out)
        .env("AZ_TEST_JOURNAL", &jdir)
        .status()
        .unwrap();
    assert!(!status.success() && status.code() != Some(3), "{status:?}");
    let pending = azcore::journal::pending();
    assert_eq!(pending.len(), 1, "{pending:?}");
    let r = resume::resume(&pending[0].id, None, &Progress::new()).unwrap();
    let resume::Outcome::Create(_) = r else { panic!() };
    assert_eq!(archive_files(&out, None), before);
    // No unfinished archive left behind.
    assert!(!fs::read_dir(dir.path()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".part")));
}

#[test]
fn moving_into_pieces_pauses_and_continues() {
    let _g = serial();
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let src = tree(dir.path());
    let before = snapshot(dir.path());
    let out = dir.path().join("Partidas.zip");
    let o = CreateOptions { volume_size: Some(3 << 20), ..opts(&src, &out) };
    let progress = Progress::new();
    let w = pause_when_moved(&progress, src.join("mundo.bin"));
    let _ = create(&o, &progress).unwrap_err();
    w.join().unwrap();
    let pending = azcore::journal::pending();
    let r = resume::resume(&pending[0].id, None, &Progress::new()).unwrap();
    let resume::Outcome::Create(r) = r else { panic!() };
    assert!(r.volumes.len() > 3, "{:?}", r.volumes);
    assert_eq!(r.volumes[0], azcore::volumes::piece(&out, 1));
    assert_eq!(archive_files(&r.volumes[0], None), before);
}
