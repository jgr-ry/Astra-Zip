//! Building a ZIP from files (and raw entries of another ZIP).
//!
//! Work is split in windows of files: while one thread writes window N, the
//! others compress window N+1 on every core. Files up to `IN_MEMORY` are
//! compressed whole in memory by the workers; bigger ones are streamed by the
//! writer with chunk-parallel Deflate or multi-threaded Zstandard.

use std::{
    fs::File,
    io::{self, BufReader, Seek, Write},
    path::PathBuf,
    sync::{mpsc, Arc},
};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use super::{
    aes::{self, EncryptWriter, Encryptor},
    deflate, extra_mtime,
    raw::{self, CdEntry},
    Header, ZipOut, FLAG_ENCRYPTED, FLAG_UTF8, METHOD_AES, METHOD_DEFLATE, METHOD_STORE, METHOD_ZSTD,
};
use crate::{
    error::{Error, Result},
    progress::{Progress, ProgressReader},
    source::Source,
    util::{is_precompressed, unix_to_dos},
};

const IN_MEMORY: u64 = 16 << 20;
const WINDOW_BYTES: u64 = 192 << 20;
const WINDOW_ITEMS: usize = 4096;
const MADE_BY_UNIX: u16 = (3 << 8) | 63;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ZipMethod {
    Store,
    #[default]
    Deflate,
    Zstd,
}

#[derive(Debug, Clone)]
pub struct ZipOptions {
    pub method: ZipMethod,
    /// Deflate 1–9, Zstandard 1–22.
    pub level: i32,
    pub password: Option<String>,
    pub threads: usize,
    pub smart_store: bool,
    pub comment: String,
}

pub enum ItemData {
    File(PathBuf),
    Dir,
    /// An entry copied byte-for-byte from another ZIP.
    Raw(Arc<Source>, Box<CdEntry>),
}

pub struct Item {
    /// Archive path, '/'-separated, no trailing '/'.
    pub name: String,
    pub data: ItemData,
    pub size: u64,
    pub mtime: i64,
    pub mode: u32,
}

enum Prepared {
    Ready(Header, Vec<u8>, Option<Origin>),
    Stream(Item),
    Raw(Arc<Source>, Box<CdEntry>, String),
}

/// The file an entry was made from, as it was when read.
#[derive(Debug, Clone)]
pub struct Origin {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
}

impl Item {
    fn origin(&self) -> Option<Origin> {
        match &self.data {
            ItemData::File(p) => Some(Origin { path: p.clone(), size: self.size, mtime: self.mtime }),
            _ => None,
        }
    }
}

/// Called after each entry is written, with the file it came from.
pub type AfterEntry<'a, W> = dyn FnMut(&mut ZipOut<W>, Option<&Origin>) -> Result<()> + 'a;

fn base_header(item: &Item, is_dir: bool) -> Header {
    let mut name = item.name.clone();
    if is_dir {
        name.push('/');
    }
    let (dos_date, dos_time) = unix_to_dos(item.mtime);
    let mut ext_attr = (item.mode & 0xFFFF) << 16;
    if is_dir {
        ext_attr |= 0x10;
    }
    if item.mode & 0o222 == 0 && item.mode != 0 {
        ext_attr |= 0x01; // read-only
    }
    Header {
        flags: if name.is_ascii() { 0 } else { FLAG_UTF8 },
        name: name.into_bytes(),
        method: METHOD_STORE,
        dos_time,
        dos_date,
        crc: 0,
        csize: 0,
        usize: 0,
        extra_local: extra_mtime(item.mtime),
        extra_central: extra_mtime(item.mtime),
        comment: Vec::new(),
        made_by: MADE_BY_UNIX,
        needed: if is_dir { 20 } else { 10 },
        int_attr: 0,
        ext_attr,
    }
}

fn needed_for(method: u16) -> u16 {
    match method {
        METHOD_DEFLATE => 20,
        METHOD_ZSTD => 63,
        _ => 10,
    }
}

/// Marks a header as AE-2 encrypted with `actual` as the real method.
fn set_aes(h: &mut Header, actual: u16) {
    h.flags |= FLAG_ENCRYPTED;
    h.method = METHOD_AES;
    h.crc = 0; // AE-2 leaves the CRC out (the HMAC protects the data)
    h.extra_local.extend_from_slice(&aes::extra_field(actual));
    h.extra_central.extend_from_slice(&aes::extra_field(actual));
    h.needed = h.needed.max(51);
}

fn choose_method(item: &Item, opts: &ZipOptions) -> u16 {
    if item.size == 0 || opts.method == ZipMethod::Store || (opts.smart_store && is_precompressed(&item.name)) {
        METHOD_STORE
    } else if opts.method == ZipMethod::Zstd {
        METHOD_ZSTD
    } else {
        METHOD_DEFLATE
    }
}

/// Compresses a small/medium file entirely in memory.
fn prepare_small(item: &Item, path: &PathBuf, opts: &ZipOptions, progress: &Progress) -> Result<Prepared> {
    progress.check()?;
    let data = std::fs::read(path).map_err(|e| Error::at(path, e))?;
    progress.add_bytes(data.len() as u64);
    let mut h = base_header(item, false);
    h.crc = crc32fast::hash(&data);
    h.usize = data.len() as u64;
    let mut method = choose_method(item, opts);
    let mut payload = match method {
        METHOD_DEFLATE => deflate::deflate_all(&data, opts.level.clamp(1, 9) as u32)?,
        METHOD_ZSTD => zstd::bulk::compress(&data, opts.level.clamp(1, 22))?,
        _ => Vec::new(),
    };
    if method != METHOD_STORE && payload.len() >= data.len() {
        method = METHOD_STORE;
    }
    if method == METHOD_STORE {
        payload = data;
    }
    h.method = method;
    h.needed = needed_for(method);
    if let Some(pw) = &opts.password {
        let mut w = EncryptWriter::new(Vec::with_capacity(payload.len() + 28), pw)?;
        w.write_all(&payload)?;
        payload = w.finish()?;
        set_aes(&mut h, method);
    }
    h.csize = payload.len() as u64;
    progress.file_done();
    Ok(Prepared::Ready(h, payload, item.origin()))
}

fn prepare(item: Item, opts: &ZipOptions, progress: &Progress) -> Result<Prepared> {
    Ok(match &item.data {
        ItemData::Dir => Prepared::Ready(base_header(&item, true), Vec::new(), None),
        ItemData::File(path) if item.size <= IN_MEMORY => prepare_small(&item, &path.clone(), opts, progress)?,
        ItemData::File(_) => Prepared::Stream(item),
        ItemData::Raw(..) => match item.data {
            ItemData::Raw(src, e) => Prepared::Raw(src, e, item.name),
            _ => unreachable!(),
        },
    })
}

/// Sends compressed bytes to the archive, encrypting on the way if needed.
struct Sink<'a, W: Write + Seek> {
    out: &'a mut ZipOut<W>,
    enc: Option<Encryptor>,
    written: u64,
    buf: Vec<u8>,
}

impl<W: Write + Seek> Sink<'_, W> {
    fn put(&mut self, data: &[u8]) -> io::Result<()> {
        match &mut self.enc {
            Some(enc) => {
                self.buf.clear();
                self.buf.extend_from_slice(data);
                enc.encrypt(&mut self.buf);
                self.out.stream_write(&self.buf)?;
            }
            None => self.out.stream_write(data)?,
        }
        self.written += data.len() as u64;
        Ok(())
    }
}

impl<W: Write + Seek> Write for Sink<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.put(data)?;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Streams a big file straight into the archive.
fn write_stream<W: Write + Seek>(out: &mut ZipOut<W>, item: &Item, opts: &ZipOptions, progress: &Progress) -> Result<()> {
    let ItemData::File(path) = &item.data else { unreachable!() };
    progress.set_current(&item.name);
    let file = File::open(path).map_err(|e| Error::at(path, e))?;
    let mut src = ProgressReader::new(BufReader::with_capacity(1 << 20, file), progress);
    let method = choose_method(item, opts);
    let mut h = base_header(item, false);
    h.method = method;
    h.needed = needed_for(method);
    let encrypted = opts.password.is_some();
    if encrypted {
        set_aes(&mut h, method);
    }
    let pending = out.begin_stream(h, item.size + aes::OVERHEAD + item.size / 100)?;
    let (enc, prefix) = match &opts.password {
        Some(pw) => {
            let (e, p) = Encryptor::new(pw)?;
            (Some(e), Some(p))
        }
        None => (None, None),
    };
    if let Some(p) = prefix {
        out.stream_write(&p)?;
    }
    let mut sink = Sink { out, enc, written: 0, buf: Vec::new() };
    let threads = crate::read::threads(opts.threads);
    let res: io::Result<(u32, u64)> = match method {
        METHOD_STORE => {
            let mut crc = crc32fast::Hasher::new();
            let mut buf = vec![0u8; 1 << 20];
            let mut total = 0;
            loop {
                let n = deflate::read_full(&mut src, &mut buf)?;
                if n == 0 {
                    break;
                }
                crc.update(&buf[..n]);
                sink.put(&buf[..n])?;
                total += n as u64;
            }
            Ok((crc.finalize(), total))
        }
        METHOD_DEFLATE => deflate::deflate_parallel(&mut src, opts.level.clamp(1, 9) as u32, threads, |c| sink.put(c)),
        _ => (|| {
            let mut crc = crc32fast::Hasher::new();
            let mut total = 0u64;
            let mut enc = zstd::stream::write::Encoder::new(&mut sink, opts.level.clamp(1, 22))?;
            enc.multithread(threads as u32)?;
            enc.include_contentsize(false)?;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = deflate::read_full(&mut src, &mut buf)?;
                if n == 0 {
                    break;
                }
                crc.update(&buf[..n]);
                enc.write_all(&buf[..n])?;
                total += n as u64;
            }
            enc.finish()?;
            Ok((crc.finalize(), total))
        })(),
    };
    let (crc, total) = res.map_err(|e| Error::at(path, e))?;
    let mut csize = sink.written;
    let enc = sink.enc.take();
    if let Some(enc) = enc {
        out.stream_write(&enc.finish())?;
        csize += aes::OVERHEAD;
    }
    out.end_stream(pending, if encrypted { 0 } else { crc }, csize, total)?;
    progress.file_done();
    Ok(())
}

/// Writes `items` as a ZIP into `w`.
pub fn write_zip<W: Write + Seek + Send>(w: W, items: Vec<Item>, opts: &ZipOptions, progress: &Progress) -> Result<W> {
    let mut out = ZipOut::new(w)?;
    write_items(&mut out, items, opts, progress, None)?;
    Ok(out.finish(opts.comment.as_bytes())?)
}

/// Writes `items` into `out` (without the central directory), calling
/// `after` once each entry is in.
pub fn write_items<W: Write + Seek + Send>(out: &mut ZipOut<W>, items: Vec<Item>, opts: &ZipOptions, progress: &Progress, mut after: Option<&mut AfterEntry<'_, W>>) -> Result<()> {
    // Split into windows, in order.
    let mut windows: Vec<Vec<Item>> = Vec::new();
    let (mut cur, mut cur_bytes) = (Vec::new(), 0u64);
    for it in items {
        if matches!(it.data, ItemData::File(_)) && it.size <= IN_MEMORY {
            cur_bytes += it.size;
        }
        cur.push(it);
        if cur_bytes >= WINDOW_BYTES || cur.len() >= WINDOW_ITEMS {
            windows.push(std::mem::take(&mut cur));
            cur_bytes = 0;
        }
    }
    if !cur.is_empty() {
        windows.push(cur);
    }

    let threads = crate::read::threads(opts.threads);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| Error::Other(e.to_string()))?;
    let (tx, rx) = mpsc::sync_channel::<Result<Vec<Prepared>>>(1);

    std::thread::scope(|scope| -> Result<()> {
        let producer = scope.spawn(|| {
            for window in windows {
                if progress.is_cancelled() {
                    break;
                }
                let prepared: Result<Vec<Prepared>> = pool.install(|| window.into_par_iter().map(|it| prepare(it, opts, progress)).collect());
                let stop = prepared.is_err();
                if tx.send(prepared).is_err() || stop {
                    break;
                }
            }
            drop(tx);
        });
        let mut result = Ok(());
        for window in rx.iter() {
            let window = match window {
                Ok(w) => w,
                Err(e) => {
                    result = Err(e);
                    break;
                }
            };
            for p in window {
                if progress.is_cancelled() {
                    result = Err(Error::Cancelled);
                    break;
                }
                let r = match p {
                    Prepared::Ready(h, data, origin) => out.add_bytes(h, &data).map_err(Error::from_io).and_then(|_| match after.as_mut() {
                        Some(f) => f(out, origin.as_ref()),
                        None => Ok(()),
                    }),
                    Prepared::Stream(item) => pool.install(|| write_stream(out, &item, opts, progress)).and_then(|_| match after.as_mut() {
                        Some(f) => f(out, item.origin().as_ref()),
                        None => Ok(()),
                    }),
                    Prepared::Raw(src, e, name) => {
                        let original = e.name_lossy();
                        let rename = (original.trim_end_matches('/') != name).then(|| if e.h.name.ends_with(b"/") { format!("{name}/") } else { name.clone() });
                        let r = raw::copy_entry(out, &src, &e, rename.as_deref());
                        progress.add_bytes(e.h.usize);
                        progress.file_done();
                        r.and_then(|_| match after.as_mut() {
                            Some(f) => f(out, None),
                            None => Ok(()),
                        })
                    }
                };
                if let Err(e) = r {
                    result = Err(e);
                    break;
                }
            }
            if result.is_err() {
                break;
            }
        }
        // Unblock the producer if we stopped early.
        drop(rx);
        let _ = producer.join();
        result
    })?;
    if progress.is_cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(())
}
