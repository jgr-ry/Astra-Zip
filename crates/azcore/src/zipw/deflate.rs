//! Parallel Deflate for big files.
//!
//! The input is cut into chunks; each chunk is deflated on its own core and
//! ends with a sync flush (an empty stored block that byte-aligns it), the
//! last one with a final block. Joined, they are one valid Deflate stream any
//! unzip tool reads. The cost is a fraction of a percent of ratio.

use std::io::{self, Read};

use flate2::{Compress, Compression, FlushCompress, Status};
use rayon::prelude::*;

pub const CHUNK: usize = 1 << 20;

/// Raw-deflates one chunk. `last` closes the stream.
pub fn deflate_chunk(input: &[u8], level: u32, last: bool) -> io::Result<Vec<u8>> {
    let mut c = Compress::new(Compression::new(level), false);
    let mut out = Vec::with_capacity(input.len() / 2 + 1024);
    let flush = if last { FlushCompress::Finish } else { FlushCompress::Sync };
    loop {
        let consumed = c.total_in() as usize;
        if out.capacity() - out.len() < 64 * 1024 {
            out.reserve(256 * 1024);
        }
        let status = c.compress_vec(&input[consumed..], &mut out, flush).map_err(io::Error::other)?;
        let done_input = c.total_in() as usize == input.len();
        match status {
            Status::StreamEnd => break,
            _ if done_input && !last && out.capacity() > out.len() => break,
            _ => {}
        }
    }
    Ok(out)
}

/// Deflates a whole small buffer (one thread).
pub fn deflate_all(input: &[u8], level: u32) -> io::Result<Vec<u8>> {
    deflate_chunk(input, level, true)
}

/// Streams `src` through parallel deflate, calling `out` with compressed
/// pieces in order. Returns (crc32, uncompressed size).
pub fn deflate_parallel(src: &mut dyn Read, level: u32, threads: usize, mut out: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<(u32, u64)> {
    let batch = threads.max(1) * 2;
    let mut crc = crc32fast::Hasher::new();
    let mut total = 0u64;
    let mut pending: Option<Vec<u8>> = None;
    loop {
        // Read a batch of chunks; hold the last one back until we know
        // whether more input follows (only the very last may say "final").
        let mut chunks: Vec<Vec<u8>> = Vec::with_capacity(batch + 1);
        if let Some(p) = pending.take() {
            chunks.push(p);
        }
        let mut eof = false;
        while chunks.len() < batch + 1 {
            let mut buf = vec![0u8; CHUNK];
            let n = read_full(src, &mut buf)?;
            if n == 0 {
                eof = true;
                break;
            }
            buf.truncate(n);
            chunks.push(buf);
            if n < CHUNK {
                eof = true;
                break;
            }
        }
        if !eof {
            pending = chunks.pop();
        }
        let n_chunks = chunks.len();
        for c in &chunks {
            crc.update(c);
            total += c.len() as u64;
        }
        let compressed: Vec<io::Result<Vec<u8>>> = chunks.par_iter().enumerate().map(|(i, c)| deflate_chunk(c, level, eof && i + 1 == n_chunks)).collect();
        for c in compressed {
            out(&c?)?;
        }
        if eof {
            if n_chunks == 0 {
                // Empty input still needs a final (empty) block.
                out(&deflate_chunk(&[], level, true)?)?;
            }
            break;
        }
    }
    Ok((crc.finalize(), total))
}

/// A writer that compresses in parallel: input is cut into `chunk` sized
/// pieces, a batch of pieces is compressed on every core, results are written
/// in order. `compress(piece, is_last)` produces each piece's bytes.
pub struct ParallelWriter<W: io::Write, F: Fn(&[u8], bool) -> io::Result<Vec<u8>> + Sync> {
    inner: W,
    chunk: usize,
    batch: usize,
    buf: Vec<u8>,
    compress: F,
    crc: crc32fast::Hasher,
    total: u64,
    wrote_any: bool,
}

impl<W: io::Write, F: Fn(&[u8], bool) -> io::Result<Vec<u8>> + Sync> ParallelWriter<W, F> {
    pub fn new(inner: W, chunk: usize, threads: usize, compress: F) -> Self {
        let batch = threads.max(1) * 2;
        ParallelWriter { inner, chunk, batch, buf: Vec::with_capacity(chunk * (batch + 1)), compress, crc: crc32fast::Hasher::new(), total: 0, wrote_any: false }
    }

    fn flush_batch(&mut self, last: bool) -> io::Result<()> {
        if self.buf.is_empty() && !(last && !self.wrote_any) {
            return Ok(());
        }
        let data = std::mem::take(&mut self.buf);
        let out: Vec<io::Result<Vec<u8>>> = {
            let pieces: Vec<&[u8]> = if data.is_empty() { vec![&data[..]] } else { data.chunks(self.chunk).collect() };
            let n = pieces.len();
            pieces.par_iter().enumerate().map(|(i, p)| (self.compress)(p, last && i + 1 == n)).collect()
        };
        for o in out {
            self.inner.write_all(&o?)?;
        }
        self.wrote_any = true;
        let mut data = data;
        data.clear();
        self.buf = data;
        Ok(())
    }

    /// Compresses what is left; returns (inner writer, crc32, input size).
    pub fn finish(mut self) -> io::Result<(W, u32, u64)> {
        self.flush_batch(true)?;
        Ok((self.inner, self.crc.finalize(), self.total))
    }
}

impl<W: io::Write, F: Fn(&[u8], bool) -> io::Result<Vec<u8>> + Sync> io::Write for ParallelWriter<W, F> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.crc.update(data);
        self.total += data.len() as u64;
        let mut rest = data;
        let cap = self.chunk * self.batch;
        while !rest.is_empty() {
            // Keep one byte of headroom so the final piece is always compressed in `finish`.
            let room = cap + 1 - self.buf.len();
            let take = room.min(rest.len());
            self.buf.extend_from_slice(&rest[..take]);
            rest = &rest[take..];
            if self.buf.len() > cap {
                let tail = self.buf.split_off(cap);
                self.flush_batch(false)?;
                self.buf.extend_from_slice(&tail);
            }
        }
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

pub fn read_full(r: &mut dyn Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_stream_is_valid_deflate() {
        let mut data = Vec::new();
        for i in 0..(5 * CHUNK + 12345) {
            data.push(((i * 7) % 251) as u8 ^ ((i / 1000) as u8));
        }
        let mut out = Vec::new();
        let (crc, n) = deflate_parallel(&mut &data[..], 6, 4, |b| {
            out.extend_from_slice(b);
            Ok(())
        })
        .unwrap();
        assert_eq!(n, data.len() as u64);
        assert_eq!(crc, crc32fast::hash(&data));
        let mut back = Vec::new();
        flate2::read::DeflateDecoder::new(&out[..]).read_to_end(&mut back).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn exact_multiple_and_empty() {
        for len in [0, CHUNK, 3 * CHUNK] {
            let data = vec![42u8; len];
            let mut out = Vec::new();
            deflate_parallel(&mut &data[..], 1, 2, |b| {
                out.extend_from_slice(b);
                Ok(())
            })
            .unwrap();
            let mut back = Vec::new();
            flate2::read::DeflateDecoder::new(&out[..]).read_to_end(&mut back).unwrap();
            assert_eq!(back.len(), len);
        }
    }
}
