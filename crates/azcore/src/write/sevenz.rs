//! 7z with LZMA2. Files are grouped into blocks (solid) or kept one per block,
//! and blocks are compressed on every core at once, then written in order.

use std::{
    fs::File,
    io::{BufReader, BufWriter},
    sync::Arc,
};

use rayon::prelude::*;
use sevenz_rust2::{
    encoder_options::{AesEncoderOptions, Lzma2Options},
    prepare_block, ArchiveEntry, ArchiveWriter, EncoderConfiguration, EncoderMethod, NtTime, Password, SourceReader,
};

use super::{collect::CollectedItem, Collected, CreateOptions, Level};
use crate::{
    error::{Error, Result},
    progress::{Progress, ProgressReader},
};

/// Uncompressed bytes per solid block. Blocks are what runs in parallel;
/// bigger blocks compress a little better.
const SOLID_BLOCK: u64 = 256 << 20;
const SOLID_FILES: usize = 20_000;
/// With a password every block pays a key derivation, so blocks stay large
/// even when not solid.
const ENCRYPTED_BLOCK: u64 = 64 << 20;

fn entry_for(item: &CollectedItem) -> ArchiveEntry {
    let mut e = if item.path.is_some() { ArchiveEntry::new_file(&item.name) } else { ArchiveEntry::new_directory(&item.name) };
    if let Ok(t) = NtTime::try_from(std::time::UNIX_EPOCH + std::time::Duration::from_secs(item.mtime.max(0) as u64)) {
        e.last_modified_date = t;
        e.has_last_modified_date = true;
    }
    // 7-Zip's convention: Unix mode in the high 16 bits, flag 0x8000.
    let dos = if item.path.is_none() {
        0x10
    } else if item.mode & 0o222 == 0 && item.mode != 0 {
        0x01
    } else {
        0x20
    };
    e.windows_attributes = dos | 0x8000 | ((item.mode & 0xFFFF) << 16);
    e.has_windows_attributes = true;
    e
}

fn methods(opts: &CreateOptions, threads_inside: u32, block_bytes: u64) -> Vec<EncoderConfiguration> {
    let mut m: Vec<EncoderConfiguration> = Vec::new();
    if let Some(pw) = opts.password.as_deref().filter(|p| !p.is_empty()) {
        let mut aes = AesEncoderOptions::new(Password::from(pw));
        // 2^19 SHA-256 rounds, like 7-Zip (the library default is far weaker).
        aes.num_cycles_power = 19;
        m.push(aes.into());
    }
    if opts.level == Level::Store {
        m.push(EncoderMethod::COPY.into());
    } else if threads_inside > 1 {
        let chunk = (block_bytes / threads_inside as u64).max(4 << 20);
        m.push(Lzma2Options::from_level_mt(opts.level.lzma(), threads_inside, chunk).into());
    } else {
        m.push(Lzma2Options::from_level(opts.level.lzma()).into());
    }
    m
}

pub fn write(file: File, collected: Collected, opts: &CreateOptions, threads: usize, progress: &Progress) -> Result<()> {
    let mut w = ArchiveWriter::new(BufWriter::with_capacity(1 << 20, file))?;
    let encrypted = opts.password.as_deref().is_some_and(|p| !p.is_empty());
    w.set_encrypt_header(encrypted && opts.encrypt_names);
    if encrypted {
        // The header is encrypted with the writer's own method list.
        w.set_content_methods(methods(opts, 1, 0));
    }

    // Folders (no data) first, then the files grouped into blocks.
    let (dirs, files): (Vec<_>, Vec<_>) = collected.items.into_iter().partition(|i| i.path.is_none());
    for d in &dirs {
        w.push_archive_entry::<std::io::Empty>(entry_for(d), None)?;
    }
    let cap = if opts.solid {
        SOLID_BLOCK
    } else if encrypted {
        ENCRYPTED_BLOCK
    } else {
        0
    };
    let mut blocks: Vec<Vec<CollectedItem>> = Vec::new();
    let mut cur: Vec<CollectedItem> = Vec::new();
    let mut cur_bytes = 0;
    for f in files {
        cur_bytes += f.size;
        cur.push(f);
        if cur_bytes >= cap || cur.len() >= SOLID_FILES || cap == 0 {
            blocks.push(std::mem::take(&mut cur));
            cur_bytes = 0;
        }
    }
    if !cur.is_empty() {
        blocks.push(cur);
    }

    // Few big blocks: let LZMA2 use the threads inside each block.
    // Many blocks: one thread per block, many blocks at once.
    let inside = if blocks.len() >= threads { 1 } else { (threads / blocks.len().max(1)).max(1) as u32 };
    let biggest = blocks.iter().map(|b| b.iter().map(|i| i.size).sum::<u64>()).max().unwrap_or(0);
    // Without a password one method list serves every block. With one, each
    // block gets its own random IV and salt.
    let shared = Arc::new(methods(opts, inside, biggest));
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| Error::Other(e.to_string()))?;

    // Windows of blocks: compress a window in parallel, write it, next.
    let window = threads.max(1) * 2;
    for chunk in blocks.chunks(window) {
        progress.check()?;
        let prepared: Vec<Result<sevenz_rust2::PreparedBlock>> = pool.install(|| {
            chunk
                .par_iter()
                .map(|block| {
                    let m = if encrypted { Arc::new(methods(opts, inside, biggest)) } else { Arc::clone(&shared) };
                    let entries: Vec<ArchiveEntry> = block.iter().map(entry_for).collect();
                    let mut readers = Vec::with_capacity(block.len());
                    for item in block {
                        let p = item.path.as_ref().expect("file");
                        let f = File::open(p).map_err(|e| Error::at(p, e))?;
                        readers.push(SourceReader::new(ProgressReader::new(BufReader::with_capacity(256 * 1024, f), progress)));
                    }
                    if let Some(first) = block.first() {
                        progress.set_current(&first.name);
                    }
                    let r = prepare_block(m, entries, readers).map_err(Error::from);
                    for _ in block {
                        progress.file_done();
                    }
                    r
                })
                .collect()
        });
        for p in prepared {
            w.push_prepared_block(p?)?;
        }
    }
    progress.check()?;
    w.finish().map_err(Error::from_io)?;
    Ok(())
}
