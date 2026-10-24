//! TAR archives and single-file streams (.gz/.xz/.bz2/.zst), all compressed
//! on every core: gzip and bzip2 in independent parallel chunks, xz and
//! zstd with their own multi-threaded encoders.

use std::{
    fs::File,
    io::{self, BufReader, BufWriter, Write},
};

use super::{Collected, Level};
use crate::{
    error::{Error, Result},
    format::Format,
    progress::{copy_big, Progress, ProgressReader},
    zipw::deflate::{deflate_chunk, ParallelWriter},
};

type Chunker = fn(&[u8], bool, u32) -> io::Result<Vec<u8>>;
type ChunkFn = Box<dyn Fn(&[u8], bool) -> io::Result<Vec<u8>> + Sync>;

/// A compressing writer for one of the stream formats.
pub enum Encoder<W: Write> {
    Plain(W),
    Gz(ParallelWriter<W, ChunkFn>),
    Bz2(ParallelWriter<W, ChunkFn>),
    Xz(liblzma::write::XzEncoder<W>),
    Zst(zstd::stream::write::Encoder<'static, W>),
}

fn bz2_chunk(data: &[u8], _last: bool, level: u32) -> io::Result<Vec<u8>> {
    let mut e = bzip2::write::BzEncoder::new(Vec::with_capacity(data.len() / 3), bzip2::Compression::new(level));
    e.write_all(data)?;
    e.finish()
}

fn gz_chunk(data: &[u8], last: bool, level: u32) -> io::Result<Vec<u8>> {
    deflate_chunk(data, level, last)
}

impl<W: Write> Encoder<W> {
    pub fn new(mut w: W, fmt: Format, level: Level, threads: usize) -> io::Result<Self> {
        Ok(match fmt {
            Format::Tar => Encoder::Plain(w),
            Format::TarGz | Format::Gz => {
                // gzip header: magic, deflate, no flags, no mtime, OS unknown
                w.write_all(&[0x1F, 0x8B, 8, 0, 0, 0, 0, 0, 0, 0xFF])?;
                let lvl = level.deflate().clamp(1, 9) as u32;
                let f: Chunker = gz_chunk;
                Encoder::Gz(ParallelWriter::new(w, 1 << 20, threads, Box::new(move |d, last| f(d, last, lvl))))
            }
            Format::TarBz2 | Format::Bz2 => {
                let lvl = level.bzip2();
                let f: Chunker = bz2_chunk;
                // Independent bzip2 streams, concatenated: every bzip2 reads them.
                Encoder::Bz2(ParallelWriter::new(w, 8 << 20, threads, Box::new(move |d, last| f(d, last, lvl))))
            }
            Format::TarXz | Format::Xz => {
                let stream = liblzma::stream::MtStreamBuilder::new()
                    .threads(threads.clamp(1, 64) as u32)
                    .preset(level.lzma())
                    .check(liblzma::stream::Check::Crc64)
                    .encoder()
                    .map_err(io::Error::other)?;
                Encoder::Xz(liblzma::write::XzEncoder::new_stream(w, stream))
            }
            Format::TarZst | Format::Zst => {
                let mut e = zstd::stream::write::Encoder::new(w, level.zstd())?;
                e.multithread(threads as u32)?;
                e.long_distance_matching(matches!(level, Level::Maximum | Level::Ultra))?;
                Encoder::Zst(e)
            }
            _ => return Err(io::Error::other("not a stream format")),
        })
    }

    pub fn finish(self) -> io::Result<W> {
        match self {
            Encoder::Plain(w) => Ok(w),
            Encoder::Gz(p) => {
                let (mut w, crc, size) = p.finish()?;
                w.write_all(&crc.to_le_bytes())?;
                w.write_all(&(size as u32).to_le_bytes())?;
                Ok(w)
            }
            Encoder::Bz2(p) => Ok(p.finish()?.0),
            Encoder::Xz(e) => e.finish(),
            Encoder::Zst(e) => e.finish(),
        }
    }
}

impl<W: Write> Write for Encoder<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Encoder::Plain(w) => w.write(buf),
            Encoder::Gz(w) => w.write(buf),
            Encoder::Bz2(w) => w.write(buf),
            Encoder::Xz(w) => w.write(buf),
            Encoder::Zst(w) => w.write(buf),
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        match self {
            Encoder::Plain(w) => w.flush(),
            Encoder::Gz(w) => w.flush(),
            Encoder::Bz2(w) => w.flush(),
            Encoder::Xz(w) => w.flush(),
            Encoder::Zst(w) => w.flush(),
        }
    }
}

pub fn write_tar<W: Write + Send>(file: W, collected: Collected, fmt: Format, level: Level, threads: usize, progress: &Progress) -> Result<()> {
    let enc = Encoder::new(BufWriter::with_capacity(1 << 20, file), fmt, level, threads)?;
    let mut b = tar::Builder::new(enc);
    b.follow_symlinks(true);
    for item in &collected.items {
        progress.check()?;
        progress.set_current(&item.name);
        match (&item.path, &item.dir_path) {
            (Some(p), _) => {
                let f = File::open(p).map_err(|e| Error::at(p, e))?;
                let meta = f.metadata().map_err(|e| Error::at(p, e))?;
                let mut h = tar::Header::new_gnu();
                h.set_metadata_in_mode(&meta, tar::HeaderMode::Complete);
                h.set_size(meta.len());
                let mut r = ProgressReader::new(BufReader::with_capacity(1 << 20, f), progress);
                b.append_data(&mut h, &item.name, &mut r).map_err(|e| Error::at(p, e))?;
                progress.file_done();
            }
            (None, Some(d)) => b.append_dir(&item.name, d).map_err(|e| Error::at(d, e))?,
            (None, None) => {
                let mut h = tar::Header::new_gnu();
                h.set_entry_type(tar::EntryType::Directory);
                h.set_mode(0o755);
                h.set_mtime(item.mtime.max(0) as u64);
                h.set_size(0);
                b.append_data(&mut h, format!("{}/", item.name), io::empty())?;
            }
        }
    }
    let enc = b.into_inner().map_err(Error::from_io)?;
    let mut w = enc.finish().map_err(Error::from_io)?;
    w.flush()?;
    Ok(())
}

pub fn write_single<W: Write + Send>(file: W, collected: Collected, fmt: Format, level: Level, threads: usize, progress: &Progress) -> Result<()> {
    let item = &collected.items[0];
    let path = item.path.as_ref().ok_or_else(|| Error::Other("a folder can't be a single-file archive".into()))?;
    let mut enc = Encoder::new(BufWriter::with_capacity(1 << 20, file), fmt, level, threads)?;
    let f = File::open(path).map_err(|e| Error::at(path, e))?;
    progress.set_current(&item.name);
    let mut r = ProgressReader::new(BufReader::with_capacity(1 << 20, f), progress);
    copy_big(&mut r, &mut enc).map_err(|e| Error::at(path, e))?;
    let mut w = enc.finish()?;
    w.flush()?;
    progress.file_done();
    Ok(())
}
