//! Astra Zip's own ZIP writer.
//!
//! - Files are compressed on every core at once; one thread writes them out in order.
//! - Big files are split into chunks deflated in parallel and joined into one
//!   valid Deflate stream (the pigz technique), so even a single 10 GB file
//!   uses all cores. Zstandard uses its own worker threads.
//! - Already-compressed files (photos, videos, archives) are stored, not
//!   squeezed again for nothing.
//! - ZIP64 when needed, UTF-8 names, WinZip AES-256 (AE-2) encryption.
//! - Entries of an existing ZIP can be copied raw (no recompression) for
//!   edits, repairs and appends.

pub mod aes;
pub mod build;
pub mod deflate;
pub mod raw;
pub mod repair;

use std::io::{self, Seek, SeekFrom, Write};

pub const SIG_LOCAL: u32 = 0x0403_4b50;
pub const SIG_CENTRAL: u32 = 0x0201_4b50;
pub const SIG_EOCD: u32 = 0x0605_4b50;
pub const SIG_EOCD64: u32 = 0x0606_4b50;
pub const SIG_LOCATOR64: u32 = 0x0706_4b50;
pub const SIG_DESCRIPTOR: u32 = 0x0807_4b50;

pub const METHOD_STORE: u16 = 0;
pub const METHOD_DEFLATE: u16 = 8;
pub const METHOD_ZSTD: u16 = 93;
pub const METHOD_AES: u16 = 99;

pub const FLAG_ENCRYPTED: u16 = 1;
pub const FLAG_DESCRIPTOR: u16 = 1 << 3;
pub const FLAG_UTF8: u16 = 1 << 11;

const U32_MAX: u64 = 0xFFFF_FFFF;

/// Everything about an entry except its data.
#[derive(Debug, Clone)]
pub struct Header {
    pub name: Vec<u8>,
    pub flags: u16,
    pub method: u16,
    pub dos_time: u16,
    pub dos_date: u16,
    pub crc: u32,
    pub csize: u64,
    pub usize: u64,
    /// Extra fields for the local header, without ZIP64 (added as needed).
    pub extra_local: Vec<u8>,
    /// Extra fields for the central directory, without ZIP64.
    pub extra_central: Vec<u8>,
    pub comment: Vec<u8>,
    pub made_by: u16,
    pub needed: u16,
    pub int_attr: u16,
    pub ext_attr: u32,
}

impl Header {
    fn needed_version(&self, zip64: bool) -> u16 {
        let base = self.needed.max(if self.name.ends_with(b"/") { 20 } else { 10 });
        if zip64 {
            base.max(45)
        } else {
            base
        }
    }
}

struct Record {
    h: Header,
    offset: u64,
    /// Where the entry's data starts and the CRC-32 of the bytes written
    /// there (compressed, encrypted: as on disk), to check them read back.
    data_start: u64,
    raw_crc: u32,
}

/// An entry as written, for the journal of a "move into the archive" job.
#[derive(Debug, Clone)]
pub struct Written {
    pub h: Header,
    pub offset: u64,
    pub data_start: u64,
    pub raw_crc: u32,
}

/// A ZIP being written: local headers and data go out as entries arrive,
/// the central directory at the end.
pub struct ZipOut<W: Write + Seek> {
    w: W,
    pos: u64,
    records: Vec<Record>,
    /// CRC of the data of the entry being streamed.
    raw: Option<crc32fast::Hasher>,
}

/// Where a local header's size fields are, to patch them after streaming.
pub struct Pending {
    header_offset: u64,
    zip64: bool,
    index: usize,
}

impl<W: Write + Seek> ZipOut<W> {
    pub fn new(mut w: W) -> io::Result<Self> {
        let pos = w.stream_position()?;
        Ok(ZipOut { w, pos, records: Vec::new(), raw: None })
    }

    /// Continues a ZIP whose entries up to `pos` are already written
    /// (`w` must be positioned at `pos`).
    pub fn resume(w: W, pos: u64, entries: Vec<(Header, u64)>) -> Self {
        let records = entries.into_iter().map(|(h, offset)| Record { h, offset, data_start: 0, raw_crc: 0 }).collect();
        ZipOut { w, pos, records, raw: None }
    }

    pub fn writer_mut(&mut self) -> &mut W {
        &mut self.w
    }

    /// The writer, without writing a central directory.
    pub fn into_writer(self) -> W {
        self.w
    }

    /// The entries written from the `from`-th on.
    pub fn written_since(&self, from: usize) -> Vec<Written> {
        self.records[from.min(self.records.len())..].iter().map(|r| Written { h: r.h.clone(), offset: r.offset, data_start: r.data_start, raw_crc: r.raw_crc }).collect()
    }

    pub fn position(&self) -> u64 {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        self.w.write_all(b)?;
        self.pos += b.len() as u64;
        Ok(())
    }

    /// Writes a local header. With `reserve_zip64`, room for 64-bit sizes is
    /// kept even if the sizes known now are small (they get patched later).
    fn local_header(&mut self, h: &Header, reserve_zip64: bool) -> io::Result<bool> {
        let zip64 = reserve_zip64 || h.usize >= U32_MAX || h.csize >= U32_MAX;
        let descriptor = h.flags & FLAG_DESCRIPTOR != 0;
        let mut b = Vec::with_capacity(30 + h.name.len() + h.extra_local.len() + 20);
        b.extend_from_slice(&SIG_LOCAL.to_le_bytes());
        b.extend_from_slice(&h.needed_version(zip64).to_le_bytes());
        b.extend_from_slice(&h.flags.to_le_bytes());
        b.extend_from_slice(&h.method.to_le_bytes());
        b.extend_from_slice(&h.dos_time.to_le_bytes());
        b.extend_from_slice(&h.dos_date.to_le_bytes());
        let (crc, cs, us) = if descriptor && !zip64 { (0, 0, 0) } else { (h.crc, h.csize, h.usize) };
        b.extend_from_slice(&crc.to_le_bytes());
        if zip64 {
            b.extend_from_slice(&u32::MAX.to_le_bytes());
            b.extend_from_slice(&u32::MAX.to_le_bytes());
        } else {
            b.extend_from_slice(&(cs as u32).to_le_bytes());
            b.extend_from_slice(&(us as u32).to_le_bytes());
        }
        b.extend_from_slice(&(h.name.len() as u16).to_le_bytes());
        let extra_len = h.extra_local.len() + if zip64 { 20 } else { 0 };
        b.extend_from_slice(&(extra_len as u16).to_le_bytes());
        b.extend_from_slice(&h.name);
        if zip64 {
            b.extend_from_slice(&1u16.to_le_bytes());
            b.extend_from_slice(&16u16.to_le_bytes());
            b.extend_from_slice(&h.usize.to_le_bytes());
            b.extend_from_slice(&h.csize.to_le_bytes());
        }
        b.extend_from_slice(&h.extra_local);
        self.put(&b)?;
        Ok(zip64)
    }

    /// Adds an entry whose header (crc, sizes) is final and whose data is
    /// exactly `h.csize` bytes from `data`.
    pub fn add(&mut self, h: Header, data: &mut dyn io::Read) -> io::Result<()> {
        let offset = self.pos;
        let zip64 = self.local_header(&h, false)?;
        let data_start = self.pos;
        let mut hashing = Hashing { w: &mut self.w, crc: crc32fast::Hasher::new() };
        let copied = crate::progress::copy_big(&mut io::Read::take(data, h.csize), &mut hashing)?;
        let raw_crc = hashing.crc.finalize();
        self.pos += copied;
        if copied != h.csize {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "entry data ended early"));
        }
        if h.flags & FLAG_DESCRIPTOR != 0 {
            self.descriptor(&h, zip64)?;
        }
        self.records.push(Record { h, offset, data_start, raw_crc });
        Ok(())
    }

    /// Adds an entry from an in-memory buffer.
    pub fn add_bytes(&mut self, h: Header, data: &[u8]) -> io::Result<()> {
        let mut r = data;
        self.add(h, &mut r)
    }

    fn descriptor(&mut self, h: &Header, zip64: bool) -> io::Result<()> {
        let mut b = Vec::with_capacity(24);
        b.extend_from_slice(&SIG_DESCRIPTOR.to_le_bytes());
        b.extend_from_slice(&h.crc.to_le_bytes());
        if zip64 {
            b.extend_from_slice(&h.csize.to_le_bytes());
            b.extend_from_slice(&h.usize.to_le_bytes());
        } else {
            b.extend_from_slice(&(h.csize as u32).to_le_bytes());
            b.extend_from_slice(&(h.usize as u32).to_le_bytes());
        }
        self.put(&b)
    }

    /// Starts an entry whose data will be streamed with `stream_write`; crc
    /// and sizes are fixed afterwards with `end_stream` (the file is seekable,
    /// so no data descriptor is needed and every reader is happy).
    pub fn begin_stream(&mut self, h: Header, expected_size: u64) -> io::Result<Pending> {
        let header_offset = self.pos;
        // Reserve ZIP64 room when the result might not fit in 32 bits.
        let zip64 = self.local_header(&h, expected_size >= 0xFFFF_0000)?;
        self.records.push(Record { h, offset: header_offset, data_start: self.pos, raw_crc: 0 });
        self.raw = Some(crc32fast::Hasher::new());
        Ok(Pending { header_offset, zip64, index: self.records.len() - 1 })
    }

    pub fn stream_write(&mut self, data: &[u8]) -> io::Result<()> {
        if let Some(h) = self.raw.as_mut() {
            h.update(data);
        }
        self.put(data)
    }

    pub fn end_stream(&mut self, p: Pending, crc: u32, csize: u64, usize: u64) -> io::Result<()> {
        if !p.zip64 && (csize >= U32_MAX || usize >= U32_MAX) {
            return Err(io::Error::other("entry grew past 4 GiB without ZIP64 room"));
        }
        let end = self.pos;
        let raw_crc = self.raw.take().map(|h| h.finalize()).unwrap_or(0);
        let rec = &mut self.records[p.index];
        rec.raw_crc = raw_crc;
        rec.h.crc = crc;
        rec.h.csize = csize;
        rec.h.usize = usize;
        self.w.seek(SeekFrom::Start(p.header_offset + 14))?;
        self.w.write_all(&crc.to_le_bytes())?;
        if p.zip64 {
            let name_len = rec.h.name.len() as u64;
            self.w.seek(SeekFrom::Start(p.header_offset + 30 + name_len + 4))?;
            self.w.write_all(&usize.to_le_bytes())?;
            self.w.write_all(&csize.to_le_bytes())?;
        } else {
            self.w.write_all(&(csize as u32).to_le_bytes())?;
            self.w.write_all(&(usize as u32).to_le_bytes())?;
        }
        self.w.seek(SeekFrom::Start(end))?;
        Ok(())
    }

    /// Writes the central directory and returns the writer.
    pub fn finish(mut self, comment: &[u8]) -> io::Result<W> {
        let cd_start = self.pos;
        let records = std::mem::take(&mut self.records);
        for r in &records {
            let h = &r.h;
            let mut z64 = Vec::new();
            if h.usize >= U32_MAX {
                z64.extend_from_slice(&h.usize.to_le_bytes());
            }
            if h.csize >= U32_MAX {
                z64.extend_from_slice(&h.csize.to_le_bytes());
            }
            if r.offset >= U32_MAX {
                z64.extend_from_slice(&r.offset.to_le_bytes());
            }
            let zip64 = !z64.is_empty();
            let mut b = Vec::with_capacity(46 + h.name.len() + h.extra_central.len() + 28);
            b.extend_from_slice(&SIG_CENTRAL.to_le_bytes());
            b.extend_from_slice(&h.made_by.to_le_bytes());
            b.extend_from_slice(&h.needed_version(zip64).to_le_bytes());
            b.extend_from_slice(&h.flags.to_le_bytes());
            b.extend_from_slice(&h.method.to_le_bytes());
            b.extend_from_slice(&h.dos_time.to_le_bytes());
            b.extend_from_slice(&h.dos_date.to_le_bytes());
            b.extend_from_slice(&h.crc.to_le_bytes());
            b.extend_from_slice(&(h.csize.min(U32_MAX) as u32).to_le_bytes());
            b.extend_from_slice(&(h.usize.min(U32_MAX) as u32).to_le_bytes());
            b.extend_from_slice(&(h.name.len() as u16).to_le_bytes());
            let extra_len = h.extra_central.len() + if zip64 { 4 + z64.len() } else { 0 };
            b.extend_from_slice(&(extra_len as u16).to_le_bytes());
            b.extend_from_slice(&(h.comment.len() as u16).to_le_bytes());
            b.extend_from_slice(&0u16.to_le_bytes()); // disk number
            b.extend_from_slice(&h.int_attr.to_le_bytes());
            b.extend_from_slice(&h.ext_attr.to_le_bytes());
            b.extend_from_slice(&(r.offset.min(U32_MAX) as u32).to_le_bytes());
            b.extend_from_slice(&h.name);
            if zip64 {
                b.extend_from_slice(&1u16.to_le_bytes());
                b.extend_from_slice(&(z64.len() as u16).to_le_bytes());
                b.extend_from_slice(&z64);
            }
            b.extend_from_slice(&h.extra_central);
            b.extend_from_slice(&h.comment);
            self.put(&b)?;
        }
        let cd_size = self.pos - cd_start;
        let count = records.len() as u64;
        if count >= 0xFFFF || cd_size >= U32_MAX || cd_start >= U32_MAX {
            let eocd64 = self.pos;
            let mut b = Vec::with_capacity(56 + 20);
            b.extend_from_slice(&SIG_EOCD64.to_le_bytes());
            b.extend_from_slice(&44u64.to_le_bytes());
            b.extend_from_slice(&(0x0300u16 | 63).to_le_bytes());
            b.extend_from_slice(&45u16.to_le_bytes());
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&count.to_le_bytes());
            b.extend_from_slice(&count.to_le_bytes());
            b.extend_from_slice(&cd_size.to_le_bytes());
            b.extend_from_slice(&cd_start.to_le_bytes());
            b.extend_from_slice(&SIG_LOCATOR64.to_le_bytes());
            b.extend_from_slice(&0u32.to_le_bytes());
            b.extend_from_slice(&eocd64.to_le_bytes());
            b.extend_from_slice(&1u32.to_le_bytes());
            self.put(&b)?;
        }
        let comment = &comment[..comment.len().min(0xFFFF)];
        let mut b = Vec::with_capacity(22 + comment.len());
        b.extend_from_slice(&SIG_EOCD.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        b.extend_from_slice(&(count.min(0xFFFF) as u16).to_le_bytes());
        b.extend_from_slice(&(count.min(0xFFFF) as u16).to_le_bytes());
        b.extend_from_slice(&(cd_size.min(U32_MAX) as u32).to_le_bytes());
        b.extend_from_slice(&(cd_start.min(U32_MAX) as u32).to_le_bytes());
        b.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        b.extend_from_slice(comment);
        self.put(&b)?;
        self.w.flush()?;
        Ok(self.w)
    }
}

struct Hashing<'a, W: Write> {
    w: &'a mut W,
    crc: crc32fast::Hasher,
}

impl<W: Write> Write for Hashing<'_, W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.w.write(b)?;
        self.crc.update(&b[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.w.flush()
    }
}

/// Extended-timestamp extra field (0x5455) with the modification time.
pub fn extra_mtime(mtime: i64) -> Vec<u8> {
    let t = mtime.clamp(0, u32::MAX as i64) as u32;
    let mut b = Vec::with_capacity(9);
    b.extend_from_slice(&0x5455u16.to_le_bytes());
    b.extend_from_slice(&5u16.to_le_bytes());
    b.push(1);
    b.extend_from_slice(&t.to_le_bytes());
    b
}

/// Removes one extra field by id from an extra block.
pub fn strip_extra(extra: &[u8], id: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(extra.len());
    let mut i = 0;
    while i + 4 <= extra.len() {
        let fid = u16::from_le_bytes([extra[i], extra[i + 1]]);
        let len = u16::from_le_bytes([extra[i + 2], extra[i + 3]]) as usize;
        let end = (i + 4 + len).min(extra.len());
        if fid != id {
            out.extend_from_slice(&extra[i..end]);
        }
        i = end;
    }
    out
}
