//! Multi-part RAR sets, written here as stored RAR5 volumes (the layout
//! RAR's own documentation describes), read back through UnRAR: listing,
//! extracting, and extracting while deleting each part once it is used up.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use azcore::{resume, Archive, ExtractOptions, Overwrite, Progress};

fn journal_dir() -> PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let d = tempfile::tempdir().unwrap().keep().join("jobs");
        azcore::journal::set_dir(&d);
        d
    })
    .clone()
}

fn vint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// A block: CRC32, size, then `body` (type, flags and the rest).
fn block(body: &[u8]) -> Vec<u8> {
    let mut size = Vec::new();
    vint(body.len() as u64, &mut size);
    let mut crc = crc32fast::Hasher::new();
    crc.update(&size);
    crc.update(body);
    let mut out = crc.finalize().to_le_bytes().to_vec();
    out.extend_from_slice(&size);
    out.extend_from_slice(body);
    out
}

fn main_header(volume_no: Option<u64>) -> Vec<u8> {
    let mut b = Vec::new();
    vint(1, &mut b); // main archive header
    vint(0, &mut b); // header flags
    vint(if volume_no.is_some() { 0x3 } else { 0x1 }, &mut b); // volume (+ number)
    if let Some(n) = volume_no {
        vint(n, &mut b);
    }
    block(&b)
}

fn file_header(name: &str, data: &[u8], piece: &[u8], before: bool, after: bool) -> Vec<u8> {
    let mut b = Vec::new();
    vint(2, &mut b); // file header
    vint(0x2 | if before { 0x8 } else { 0 } | if after { 0x10 } else { 0 }, &mut b);
    vint(piece.len() as u64, &mut b); // data size
    vint(0x2 | 0x4, &mut b); // mtime + CRC32
    vint(data.len() as u64, &mut b);
    vint(0x20, &mut b); // attributes (archive)
    b.extend_from_slice(&1_700_000_000u32.to_le_bytes());
    // Split files: each part carries the CRC32 of its packed data, the last the file's.
    let crc = if after { crc32fast::hash(piece) } else { crc32fast::hash(data) };
    b.extend_from_slice(&crc.to_le_bytes());
    vint(0, &mut b); // stored, version 0
    vint(0, &mut b); // Windows
    vint(name.len() as u64, &mut b);
    b.extend_from_slice(name.as_bytes());
    let mut out = block(&b);
    out.extend_from_slice(piece);
    out
}

fn end_header(last: bool) -> Vec<u8> {
    let mut b = Vec::new();
    vint(5, &mut b);
    vint(0, &mut b);
    vint(if last { 0 } else { 1 }, &mut b);
    block(&b)
}

const SIG: &[u8] = b"Rar!\x1a\x07\x01\x00";

/// Writes `files` as volumes of about `per_volume` bytes of data each;
/// files may be split across volumes when `split` is set.
fn write_set(dir: &Path, stem: &str, files: &[(String, Vec<u8>)], per_volume: usize, split: bool) -> Vec<PathBuf> {
    let mut vols: Vec<Vec<u8>> = vec![];
    let mut cur = SIG.to_vec();
    cur.extend(main_header(None));
    let mut room = per_volume;
    let mut n = 0u64;
    let new_volume = |vols: &mut Vec<Vec<u8>>, cur: &mut Vec<u8>, n: &mut u64| {
        cur.extend(end_header(false));
        vols.push(std::mem::take(cur));
        *n += 1;
        *cur = SIG.to_vec();
        cur.extend(main_header(Some(*n)));
    };
    for (name, data) in files {
        if !split {
            if room < data.len() && room != per_volume {
                new_volume(&mut vols, &mut cur, &mut n);
                room = per_volume;
            }
            cur.extend(file_header(name, data, data, false, false));
            room = room.saturating_sub(data.len());
            continue;
        }
        let mut off = 0;
        loop {
            let take = (data.len() - off).min(room.max(1));
            let before = off > 0;
            let after = off + take < data.len();
            cur.extend(file_header(name, data, &data[off..off + take], before, after));
            off += take;
            room -= take.min(room);
            if room == 0 {
                new_volume(&mut vols, &mut cur, &mut n);
                room = per_volume;
            }
            if off >= data.len() {
                break;
            }
        }
    }
    cur.extend(end_header(true));
    vols.push(cur);
    let width = vols.len().to_string().len();
    vols.iter()
        .enumerate()
        .map(|(i, v)| {
            let p = dir.join(format!("{stem}.part{:0width$}.rar", i + 1));
            fs::write(&p, v).unwrap();
            p
        })
        .collect()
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

fn files() -> Vec<(String, Vec<u8>)> {
    (0..12).map(|i| (format!("Juego/datos/pieza{i:02}.dat"), noise(400_000 + i * 30_000, i as u32 + 1))).collect()
}

fn check(dest: &Path, files: &[(String, Vec<u8>)]) {
    for (name, data) in files {
        let got = fs::read(dest.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(&got == data, "{name} differs");
    }
}

#[test]
fn unrar_reads_our_volumes() {
    let dir = tempfile::tempdir().unwrap();
    let files = files();
    for split in [false, true] {
        let sub = dir.path().join(format!("s{split}"));
        fs::create_dir_all(&sub).unwrap();
        let vols = write_set(&sub, "Juego", &files, 1_500_000, split);
        assert!(vols.len() >= 3, "{}", vols.len());
        let mut a = Archive::open(&vols[0], None).unwrap();
        assert_eq!(a.entries().iter().filter(|e| !e.is_dir).count(), files.len());
        assert_eq!(a.info().volumes as usize, vols.len());
        let dest = sub.join("out");
        a.extract(&ExtractOptions { dest: dest.clone(), ..Default::default() }, None, &Progress::new()).unwrap();
        check(&dest, &files);
    }
}

#[test]
fn volumes_go_as_they_are_used_up() {
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let files = files();
    for split in [false, true] {
        let sub = dir.path().join(format!("s{split}"));
        fs::create_dir_all(&sub).unwrap();
        let vols = write_set(&sub, "Juego", &files, 1_500_000, split);
        let dest = sub.join("out");
        let mut a = Archive::open(&vols[0], None).unwrap();
        // Every part, for whoever deletes the whole set.
        assert_eq!(a.volume_paths(), vols);
        let r = a.extract(&ExtractOptions { dest: dest.clone(), save_space: true, overwrite: Overwrite::Rename, ..Default::default() }, None, &Progress::new()).unwrap();
        drop(a);
        assert!(r.archive_removed, "{r:?}");
        assert!(vols.iter().all(|v| !v.exists()));
        check(&dest, &files);
    }
}

#[test]
fn paused_rar_set_continues_from_its_remaining_parts() {
    journal_dir();
    let dir = tempfile::tempdir().unwrap();
    let files = files();
    for split in [false, true] {
        let sub = dir.path().join(format!("s{split}"));
        fs::create_dir_all(&sub).unwrap();
        let vols = write_set(&sub, "Juego", &files, 1_200_000, split);
        let dest = sub.join("out");
        let progress = Progress::new();
        let p = progress.clone();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let st = stop.clone();
        let w = std::thread::spawn(move || {
            // Pause about halfway (UnRAR checks between files).
            while p.snapshot().files_done < 6 && !st.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::yield_now();
            }
            p.cancel();
        });
        let mut a = Archive::open(&vols[0], None).unwrap();
        let res = a.extract(&ExtractOptions { dest: dest.clone(), save_space: true, overwrite: Overwrite::Rename, ..Default::default() }, None, &progress);
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        w.join().unwrap();
        let err = res.unwrap_err();
        drop(a);
        assert!(matches!(err, azcore::Error::Paused), "{err:?}");
        assert!(!vols[0].exists());
        let pending = azcore::journal::pending();
        let job = pending.iter().find(|p| p.archive == vols[0]).expect("listed");
        let out = resume::resume(&job.id, None, &Progress::new()).unwrap();
        let resume::Outcome::Extract(r) = out else { panic!() };
        assert!(r.archive_removed, "{r:?}");
        assert!(vols.iter().all(|v| !v.exists()));
        check(&dest, &files);
    }
}
