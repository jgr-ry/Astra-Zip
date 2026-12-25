//! Conversion between formats, checksums and the benchmark.

use std::{
    fs::File,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    time::Instant,
};

use rayon::prelude::*;
use serde::Serialize;
use sha2::Digest;

use crate::{
    error::{Error, Result},
    progress::Progress,
    read::{Archive, ExtractOptions, Overwrite},
    write::{create, CreateOptions, CreateReport},
};

/// Converts any readable archive into another format (e.g. RAR → 7Z).
pub fn convert(input: &Path, password: Option<&str>, opts: &CreateOptions, progress: &Progress) -> Result<CreateReport> {
    let out_dir = opts.output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let work = tempfile::Builder::new().prefix(".astrazip-convert-").tempdir_in(out_dir).or_else(|_| tempfile::tempdir()).map_err(Error::from_io)?;
    let root = work.path().join("content");
    // What could not be read is not in the new archive: the report says so.
    let missing = {
        progress.set_phase("extract");
        let mut a = Archive::open(input, password)?;
        let eo = ExtractOptions { dest: root.clone(), overwrite: Overwrite::Replace, threads: opts.threads, ..Default::default() };
        a.extract(&eo, None, progress)?.warnings
    };
    progress.reset_done();
    let mut sources: Vec<PathBuf> = std::fs::read_dir(&root)?.flatten().map(|e| e.path()).collect();
    sources.sort();
    if sources.is_empty() {
        return Err(Error::Other("the archive is empty".into()));
    }
    let co = CreateOptions { sources, ..opts.clone() };
    let mut report = create(&co, progress)?;
    report.warnings.splice(0..0, missing);
    Ok(report)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HashResult {
    pub path: String,
    pub size: u64,
    pub crc32: String,
    pub sha256: String,
    pub blake3: String,
    pub error: Option<String>,
}

/// CRC32, SHA-256 and BLAKE3 of each file in one read, files in parallel.
pub fn hash_files(paths: &[PathBuf], progress: &Progress) -> Vec<HashResult> {
    let total = paths.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    progress.set_totals(total, paths.len() as u64);
    paths
        .par_iter()
        .map(|p| {
            let r = hash_one(p, progress);
            progress.file_done();
            match r {
                Ok(h) => h,
                Err(e) => {
                    HashResult { path: p.to_string_lossy().into_owned(), size: 0, crc32: String::new(), sha256: String::new(), blake3: String::new(), error: Some(e.to_string()) }
                }
            }
        })
        .collect()
}

fn hash_one(p: &Path, progress: &Progress) -> Result<HashResult> {
    let mut f = File::open(p).map_err(|e| Error::at(p, e))?;
    let mut crc = crc32fast::Hasher::new();
    let mut sha = sha2::Sha256::new();
    let mut b3 = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut size = 0u64;
    loop {
        progress.check()?;
        let n = f.read(&mut buf).map_err(|e| Error::at(p, e))?;
        if n == 0 {
            break;
        }
        crc.update(&buf[..n]);
        sha.update(&buf[..n]);
        b3.update(&buf[..n]);
        size += n as u64;
        progress.add_bytes(n as u64);
    }
    Ok(HashResult {
        path: p.to_string_lossy().into_owned(),
        size,
        crc32: format!("{:08X}", crc.finalize()),
        sha256: hex(&sha.finalize()),
        blake3: b3.finalize().to_hex().to_string(),
        error: None,
    })
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchRow {
    pub codec: String,
    pub level: String,
    #[serde(rename = "compressMBs")]
    pub compress_mbs: f64,
    #[serde(rename = "decompressMBs")]
    pub decompress_mbs: f64,
    pub ratio: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BenchResult {
    pub threads: usize,
    pub rows: Vec<BenchRow>,
}

/// Test data that compresses like real files: text, structured records,
/// and some incompressible noise.
pub fn bench_data(len: usize) -> Vec<u8> {
    const WORDS: &[&str] = &[
        "archivo",
        "datos",
        "compresión",
        "the",
        "of",
        "and",
        "astra",
        "zip",
        "rápido",
        "función",
        "return",
        "let",
        "value",
        "struct",
        "impl",
        "<div class=\"row\">",
        "</div>",
        "{\"id\":",
        "\"name\":",
        "2024-10-22",
        "Vacarisses",
        "Barcelona",
        "\n",
        "    ",
        "error",
        "ok",
        "true",
        "false",
        "null",
    ];
    let mut out = Vec::with_capacity(len);
    let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    while out.len() < len {
        let r = next();
        match r % 16 {
            0 => {
                // a little noise
                for _ in 0..64 {
                    out.push(next() as u8);
                }
            }
            1..=3 => out.extend_from_slice(format!("{},{},{:.3};", r % 100_000, (r >> 20) % 977, (r % 10_000) as f64 / 7.0).as_bytes()),
            _ => {
                out.extend_from_slice(WORDS[(r >> 8) as usize % WORDS.len()].as_bytes());
                out.push(b' ');
            }
        }
    }
    out.truncate(len);
    out
}

fn mbs(bytes: usize, secs: f64) -> f64 {
    (bytes as f64 / (1024.0 * 1024.0)) / secs.max(1e-6)
}

/// Measures the codecs Astra Zip uses, with all cores where the codec allows.
pub fn benchmark(progress: &Progress) -> Result<BenchResult> {
    let threads = crate::read::threads(0);
    let data = bench_data(64 << 20);
    let small = &data[..32 << 20];
    let mut rows = Vec::new();
    let steps = 6u64;
    progress.set_totals(steps, steps);
    let step = |name: &str| {
        progress.set_current(name);
        progress.add_bytes(1);
        progress.file_done();
    };

    // Deflate, one thread (what most ZIP tools do) and Astra Zip's parallel deflate.
    {
        progress.check()?;
        let t = Instant::now();
        let c = crate::zipw::deflate::deflate_all(&data, 6)?;
        let ct = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut back = Vec::with_capacity(data.len());
        flate2::read::DeflateDecoder::new(&c[..]).read_to_end(&mut back)?;
        let dt = t.elapsed().as_secs_f64();
        rows.push(BenchRow {
            codec: "Deflate (1 hilo)".into(),
            level: "6".into(),
            compress_mbs: mbs(data.len(), ct),
            decompress_mbs: mbs(data.len(), dt),
            ratio: c.len() as f64 / data.len() as f64,
        });
        step("deflate");

        progress.check()?;
        let t = Instant::now();
        let mut out = Vec::new();
        crate::zipw::deflate::deflate_parallel(&mut &data[..], 6, threads, |b| {
            out.extend_from_slice(b);
            Ok(())
        })?;
        let ct = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut back = Vec::with_capacity(data.len());
        flate2::read::DeflateDecoder::new(&out[..]).read_to_end(&mut back)?;
        let dt = t.elapsed().as_secs_f64();
        rows.push(BenchRow {
            codec: format!("Deflate Astra ({threads} hilos)"),
            level: "6".into(),
            compress_mbs: mbs(data.len(), ct),
            decompress_mbs: mbs(data.len(), dt),
            ratio: out.len() as f64 / data.len() as f64,
        });
        step("deflate-mt");
    }
    // Zstandard
    for level in [3, 19] {
        progress.check()?;
        let input: &[u8] = if level > 10 { small } else { &data };
        let t = Instant::now();
        let mut e = zstd::stream::write::Encoder::new(Vec::new(), level)?;
        e.multithread(threads as u32)?;
        e.write_all(input)?;
        let c = e.finish()?;
        let ct = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let back = zstd::stream::decode_all(&c[..])?;
        let dt = t.elapsed().as_secs_f64();
        debug_assert_eq!(back.len(), input.len());
        rows.push(BenchRow {
            codec: "Zstandard".into(),
            level: level.to_string(),
            compress_mbs: mbs(input.len(), ct),
            decompress_mbs: mbs(input.len(), dt),
            ratio: c.len() as f64 / input.len() as f64,
        });
        step("zstd");
    }
    // LZMA2 (xz), multi-threaded
    {
        progress.check()?;
        let stream = liblzma::stream::MtStreamBuilder::new().threads(threads as u32).preset(6).block_size(4 << 20).encoder().map_err(|e| Error::Other(e.to_string()))?;
        let t = Instant::now();
        let mut e = liblzma::write::XzEncoder::new_stream(Vec::new(), stream);
        e.write_all(small)?;
        let c = e.finish()?;
        let ct = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let dec = liblzma::stream::MtStreamBuilder::new()
            .threads(threads as u32)
            .memlimit_threading(u64::MAX / 2)
            .memlimit_stop(u64::MAX)
            .decoder()
            .map_err(|e| Error::Other(e.to_string()))?;
        let mut back = Vec::new();
        liblzma::read::XzDecoder::new_stream(&c[..], dec).read_to_end(&mut back)?;
        let dt = t.elapsed().as_secs_f64();
        rows.push(BenchRow {
            codec: "LZMA2 / XZ".into(),
            level: "6".into(),
            compress_mbs: mbs(small.len(), ct),
            decompress_mbs: mbs(small.len(), dt),
            ratio: c.len() as f64 / small.len() as f64,
        });
        step("xz");
    }
    // BZip2 in parallel independent streams
    {
        progress.check()?;
        let t = Instant::now();
        let chunks: Vec<io::Result<Vec<u8>>> = small
            .par_chunks(8 << 20)
            .map(|c| {
                let mut e = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::new(9));
                e.write_all(c)?;
                e.finish()
            })
            .collect();
        let mut c = Vec::new();
        for x in chunks {
            c.extend_from_slice(&x?);
        }
        let ct = t.elapsed().as_secs_f64();
        let t = Instant::now();
        let mut back = Vec::new();
        bzip2::read::MultiBzDecoder::new(&c[..]).read_to_end(&mut back)?;
        let dt = t.elapsed().as_secs_f64();
        rows.push(BenchRow {
            codec: "BZip2".into(),
            level: "9".into(),
            compress_mbs: mbs(small.len(), ct),
            decompress_mbs: mbs(small.len(), dt),
            ratio: c.len() as f64 / small.len() as f64,
        });
        step("bzip2");
    }
    Ok(BenchResult { threads, rows })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundEntry {
    pub archive: String,
    pub path: String,
    pub size: u64,
    pub modified: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FindReport {
    pub found: Vec<FoundEntry>,
    pub archives_searched: u64,
    /// Archives that could not be listed (password-protected names, damage).
    pub skipped: Vec<String>,
}

/// Searches the names inside every archive under `root` (WinRAR's "Find
/// files"): `pattern` is a glob ("*.pdf", "factura*") or plain text to contain.
pub fn find_in_archives(root: &Path, pattern: &str, recursive: bool, progress: &Progress) -> Result<FindReport> {
    let pat = pattern.trim();
    let glob = if pat.contains(['*', '?', '[']) {
        Some(globset::GlobBuilder::new(pat).case_insensitive(true).literal_separator(false).build().map_err(|e| Error::Other(e.to_string()))?.compile_matcher())
    } else {
        None
    };
    let needle = pat.to_lowercase();
    let mut report = FindReport::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        progress.check()?;
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                if recursive {
                    stack.push(p);
                }
                continue;
            }
            let fname = e.file_name().to_string_lossy().into_owned();
            // Later pieces of a split set are searched through their first piece.
            let later_piece = fname.rsplit_once('.').is_some_and(|(_, x)| x.len() == 3 && x.bytes().all(|b| b.is_ascii_digit()) && x != "001");
            if !ft.is_file() || later_piece || crate::format::Format::from_name(&fname).is_none() && crate::format::detect(&p).is_err() {
                continue;
            }
            progress.set_current(&p.to_string_lossy());
            match Archive::open(&p, None) {
                Ok(a) => {
                    report.archives_searched += 1;
                    for en in a.entries().iter().filter(|e| !e.is_dir) {
                        let name = en.name();
                        let hit = match &glob {
                            Some(g) => g.is_match(name) || g.is_match(&en.path),
                            None => en.path.to_lowercase().contains(&needle),
                        };
                        if hit {
                            report.found.push(FoundEntry { archive: p.to_string_lossy().into_owned(), path: en.path.clone(), size: en.size, modified: en.modified });
                        }
                    }
                }
                Err(_) => report.skipped.push(p.to_string_lossy().into_owned()),
            }
            progress.file_done();
        }
    }
    Ok(report)
}
