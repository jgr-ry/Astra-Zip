//! ARJ's own compression: methods 1–3 (LZ77 + static Huffman, the LHA-style
//! "decode" of unarj) and method 4 (the "fastest" one: LZ77 with simple
//! variable-length codes). Written from the ARJ technical notes and unarj's
//! algorithm, with every table, length and distance bounds-checked: a hostile
//! file gets an `InvalidData` error, never a panic or an endless loop.

use std::io::{self, Read};

/// Bits per Huffman code, at most.
const CODE_BIT: u32 = 16;
/// Shortest match.
const THRESHOLD: usize = 3;
const MAXMATCH: usize = 256;
/// Literals (256) + match lengths (THRESHOLD..=MAXMATCH).
const NC: usize = 255 + MAXMATCH + 2 - THRESHOLD;
/// Position codes: 0..=16 (DICBIT 16, NP = DICBIT + 1).
const NP: usize = 17;
/// Code-length codes.
const NT: usize = CODE_BIT as usize + 3;
const CBIT: u32 = 9;
const PBIT: u32 = 5;
const TBIT: u32 = 5;
/// ARJ's dictionary is 26 624 bytes, but the position codes reach 65 535;
/// a 64 KiB window decodes either and keeps the arithmetic a simple mask.
const WINDOW: usize = 1 << 16;
const WMASK: usize = WINDOW - 1;
/// Bits the decoder may look past the end of the data (its 16-bit lookahead
/// plus a partly used last byte); reading further means the data is cut short.
const SLACK_BITS: u64 = 32;

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("ARJ data is damaged: {msg}"))
}

/// MSB-first bit reader over the compressed bytes of one file.
struct Bits<R> {
    inner: R,
    buf: Vec<u8>,
    at: usize,
    filled: usize,
    acc: u64,
    count: u32,
    /// Compressed bytes not yet pulled from `inner`.
    left: u64,
    total_bits: u64,
    used_bits: u64,
}

impl<R: Read> Bits<R> {
    fn new(inner: R, packed: u64) -> Self {
        Bits { inner, buf: vec![0; 16 * 1024], at: 0, filled: 0, acc: 0, count: 0, left: packed, total_bits: packed.saturating_mul(8), used_bits: 0 }
    }

    fn next_byte(&mut self) -> io::Result<u8> {
        if self.at == self.filled {
            if self.left == 0 {
                // Past the end: zeros, like unarj; `skip` stops a runaway decoder.
                return Ok(0);
            }
            let want = self.buf.len().min(self.left.min(usize::MAX as u64) as usize);
            let n = self.inner.read(&mut self.buf[..want])?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the ARJ data ends early"));
            }
            self.left -= n as u64;
            self.at = 0;
            self.filled = n;
        }
        let b = self.buf[self.at];
        self.at += 1;
        Ok(b)
    }

    fn refill(&mut self) -> io::Result<()> {
        while self.count <= 56 {
            let b = self.next_byte()?;
            self.acc |= (b as u64) << (56 - self.count);
            self.count += 8;
        }
        Ok(())
    }

    /// The next 16 bits without consuming them.
    fn peek16(&mut self) -> io::Result<u32> {
        if self.count < 16 {
            self.refill()?;
        }
        Ok((self.acc >> 48) as u32)
    }

    fn skip(&mut self, n: u32) -> io::Result<()> {
        if n == 0 {
            return Ok(());
        }
        if self.count < n {
            self.refill()?;
        }
        self.acc <<= n;
        self.count -= n;
        self.used_bits += n as u64;
        if self.used_bits > self.total_bits + SLACK_BITS {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the ARJ data ends early"));
        }
        Ok(())
    }

    fn get(&mut self, n: u32) -> io::Result<u32> {
        if n == 0 {
            return Ok(0);
        }
        let v = self.peek16()? >> (16 - n);
        self.skip(n)?;
        Ok(v)
    }
}

/// A canonical Huffman decoding table: direct lookup for short codes, a small
/// binary tree for the longer ones (unarj's `make_table`).
struct Huff {
    nchar: usize,
    bits: u32,
    len: Vec<u8>,
    table: Vec<u16>,
    left: Vec<u16>,
    right: Vec<u16>,
}

impl Huff {
    fn new(nchar: usize, bits: u32) -> Self {
        Huff { nchar, bits, len: vec![0; nchar], table: vec![0; 1 << bits], left: vec![0; 2 * nchar], right: vec![0; 2 * nchar] }
    }

    /// Every code decodes to `sym` and uses no bits.
    fn constant(&mut self, sym: u32) -> io::Result<()> {
        if sym as usize >= self.nchar {
            return Err(bad("bad Huffman table"));
        }
        self.len.fill(0);
        self.table.fill(sym as u16);
        Ok(())
    }

    fn build(&mut self) -> io::Result<()> {
        let tb = self.bits;
        let mut count = [0u32; 17];
        for &l in &self.len {
            // `len` only ever holds 0..=16 (checked where it is read).
            count[l as usize] += 1;
        }
        let mut start = [0u32; 18];
        for i in 1..=16 {
            start[i + 1] = start[i] + (count[i] << (16 - i));
        }
        // Only a complete prefix code is valid; an incomplete or overfull one
        // would leave holes or overlaps in the table.
        if start[17] != 1 << 16 {
            return Err(bad("bad Huffman table"));
        }
        let jut = 16 - tb;
        let mut weight = [0u32; 17];
        for i in 1..=16usize {
            if i as u32 <= tb {
                start[i] >>= jut;
                weight[i] = 1 << (tb - i as u32);
            } else {
                weight[i] = 1 << (16 - i);
            }
        }
        let tsize = 1usize << tb;
        let first_long = (start[tb as usize + 1] >> jut) as usize;
        for t in self.table.iter_mut().skip(first_long) {
            *t = 0;
        }
        let mut avail = self.nchar;
        let mask = 1u32 << (15 - tb);
        for ch in 0..self.nchar {
            let len = self.len[ch] as usize;
            if len == 0 {
                continue;
            }
            let k = start[len];
            let next = k + weight[len];
            if len as u32 <= tb {
                if next as usize > tsize {
                    return Err(bad("bad Huffman table"));
                }
                self.table[k as usize..next as usize].fill(ch as u16);
            } else {
                // Walk (and grow) the tree hanging from this table slot.
                #[derive(Clone, Copy)]
                enum Slot {
                    Table(usize),
                    Left(usize),
                    Right(usize),
                }
                let mut slot = Slot::Table((k >> jut) as usize);
                let mut kk = k;
                for _ in 0..(len as u32 - tb) {
                    let cur = match slot {
                        Slot::Table(i) => self.table.get(i),
                        Slot::Left(i) => self.left.get(i),
                        Slot::Right(i) => self.right.get(i),
                    }
                    .copied()
                    .ok_or_else(|| bad("bad Huffman table"))?;
                    let node = if cur == 0 {
                        if avail >= self.left.len() {
                            return Err(bad("bad Huffman table"));
                        }
                        self.left[avail] = 0;
                        self.right[avail] = 0;
                        let n = avail;
                        avail += 1;
                        match slot {
                            Slot::Table(i) => self.table[i] = n as u16,
                            Slot::Left(i) => self.left[i] = n as u16,
                            Slot::Right(i) => self.right[i] = n as u16,
                        }
                        n
                    } else {
                        cur as usize
                    };
                    slot = if kk & mask != 0 { Slot::Right(node) } else { Slot::Left(node) };
                    kk <<= 1;
                }
                let target = match slot {
                    Slot::Table(i) => self.table.get_mut(i),
                    Slot::Left(i) => self.left.get_mut(i),
                    Slot::Right(i) => self.right.get_mut(i),
                };
                *target.ok_or_else(|| bad("bad Huffman table"))? = ch as u16;
            }
            start[len] = next;
        }
        Ok(())
    }

    fn decode<R: Read>(&self, bits: &mut Bits<R>) -> io::Result<usize> {
        let peek = bits.peek16()?;
        let mut j = *self.table.get((peek >> (16 - self.bits)) as usize).ok_or_else(|| bad("bad code"))? as usize;
        if j >= self.nchar {
            let mut mask = 1u32 << (15 - self.bits);
            loop {
                if mask == 0 {
                    return Err(bad("bad code"));
                }
                let side = if peek & mask != 0 { &self.right } else { &self.left };
                j = *side.get(j).ok_or_else(|| bad("bad code"))? as usize;
                mask >>= 1;
                if j < self.nchar {
                    break;
                }
            }
        }
        bits.skip(self.len[j] as u32)?;
        Ok(j)
    }
}

enum Mode {
    /// Methods 1, 2, 3.
    Huffman { blocksize: u16, c: Box<Huff>, p: Box<Huff>, t: Box<Huff> },
    /// Method 4.
    Fast,
}

/// Streams one file's decompressed bytes (exactly `size` of them).
pub(crate) struct Decoder<R> {
    bits: Bits<R>,
    mode: Mode,
    window: Vec<u8>,
    pos: usize,
    /// A match still being copied: bytes left and where they come from.
    copy_len: usize,
    copy_from: usize,
    left: u64,
}

impl<R: Read> Decoder<R> {
    pub fn new(inner: R, packed: u64, size: u64, method: u8) -> Self {
        let mode =
            if method == 4 { Mode::Fast } else { Mode::Huffman { blocksize: 0, c: Box::new(Huff::new(NC, 12)), p: Box::new(Huff::new(NP, 8)), t: Box::new(Huff::new(NT, 8)) } };
        Decoder { bits: Bits::new(inner, packed), mode, window: vec![0; WINDOW], pos: 0, copy_len: 0, copy_from: 0, left: size }
    }

    /// Next symbol: `Ok((literal, 0, 0))` or `Ok((0, length, distance))`.
    fn next(&mut self) -> io::Result<(u8, usize, usize)> {
        let bits = &mut self.bits;
        match &mut self.mode {
            Mode::Huffman { blocksize, c, p, t } => {
                if *blocksize == 0 {
                    // A stored 0 means 65 536 symbols (unarj counts in a 16-bit word).
                    *blocksize = bits.get(16)? as u16;
                    read_pt_len(bits, t, TBIT, Some(3))?;
                    read_c_len(bits, c, t)?;
                    read_pt_len(bits, p, PBIT, None)?;
                }
                *blocksize = blocksize.wrapping_sub(1);
                let sym = c.decode(bits)?;
                if sym <= 255 {
                    return Ok((sym as u8, 0, 0));
                }
                let len = sym - (256 - THRESHOLD);
                let mut d = p.decode(bits)?;
                if d != 0 {
                    d -= 1;
                    d = (1 << d) + bits.get(d as u32)? as usize;
                }
                Ok((0, len, d))
            }
            Mode::Fast => {
                // Length: unary prefix (0..7 bits) then that many bits.
                let c = fast_number(bits, 0, 7)?;
                if c == 0 {
                    return Ok((bits.get(8)? as u8, 0, 0));
                }
                let len = c - 1 + THRESHOLD;
                let d = fast_number(bits, 9, 13)?;
                Ok((0, len, d))
            }
        }
    }
}

/// Method 4's variable-length numbers: up to `stop - start` one-bits pick a
/// width, then the value follows in that many bits.
fn fast_number<R: Read>(bits: &mut Bits<R>, start: u32, stop: u32) -> io::Result<usize> {
    let mut plus = 0usize;
    let mut pwr = 1usize << start;
    let mut width = start;
    while width < stop {
        if bits.get(1)? == 0 {
            break;
        }
        plus += pwr;
        pwr <<= 1;
        width += 1;
    }
    if width == 0 {
        return Ok(0);
    }
    Ok(bits.get(width)? as usize + plus)
}

/// Code lengths of the code-length table (`t`) or of the position table (`p`).
fn read_pt_len<R: Read>(bits: &mut Bits<R>, h: &mut Huff, nbit: u32, special: Option<usize>) -> io::Result<()> {
    let nn = h.nchar;
    let n = bits.get(nbit)? as usize;
    if n == 0 {
        let c = bits.get(nbit)?;
        return h.constant(c);
    }
    if n > nn {
        return Err(bad("bad table size"));
    }
    let mut i = 0;
    while i < n {
        let peek = bits.peek16()?;
        let mut c = (peek >> 13) as usize;
        if c == 7 {
            let mut mask = 1u32 << 12;
            while mask & peek != 0 {
                mask >>= 1;
                c += 1;
            }
        }
        if c > 16 {
            return Err(bad("bad code length"));
        }
        bits.skip(if c < 7 { 3 } else { c as u32 - 3 })?;
        h.len[i] = c as u8;
        i += 1;
        if Some(i) == special {
            let zeros = bits.get(2)? as usize;
            if i + zeros > nn {
                return Err(bad("bad table size"));
            }
            h.len[i..i + zeros].fill(0);
            i += zeros;
        }
    }
    h.len[i..].fill(0);
    h.build()
}

/// Code lengths of the literal/length table, coded with `t`.
fn read_c_len<R: Read>(bits: &mut Bits<R>, c: &mut Huff, t: &Huff) -> io::Result<()> {
    let n = bits.get(CBIT)? as usize;
    if n == 0 {
        let sym = bits.get(CBIT)?;
        return c.constant(sym);
    }
    if n > NC {
        return Err(bad("bad table size"));
    }
    let mut i = 0;
    while i < n {
        let sym = t.decode(bits)?;
        if sym <= 2 {
            let zeros = match sym {
                0 => 1,
                1 => bits.get(4)? as usize + 3,
                _ => bits.get(CBIT)? as usize + 20,
            };
            if i + zeros > NC {
                return Err(bad("bad table size"));
            }
            c.len[i..i + zeros].fill(0);
            i += zeros;
        } else {
            c.len[i] = (sym - 2) as u8;
            i += 1;
        }
    }
    c.len[i..].fill(0);
    c.build()
}

impl<R: Read> Read for Decoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut n = 0;
        while n < buf.len() && self.left > 0 {
            if self.copy_len > 0 {
                let run = self.copy_len.min(buf.len() - n).min(self.left.min(usize::MAX as u64) as usize);
                for slot in &mut buf[n..n + run] {
                    let b = self.window[self.copy_from];
                    self.window[self.pos] = b;
                    self.pos = (self.pos + 1) & WMASK;
                    self.copy_from = (self.copy_from + 1) & WMASK;
                    *slot = b;
                }
                n += run;
                self.copy_len -= run;
                self.left -= run as u64;
                continue;
            }
            let (lit, len, dist) = self.next()?;
            if len == 0 {
                self.window[self.pos] = lit;
                self.pos = (self.pos + 1) & WMASK;
                buf[n] = lit;
                n += 1;
                self.left -= 1;
            } else {
                // A match reaching before the first byte reads zeros, as in
                // unarj; the CRC check reports such data as damaged.
                self.copy_len = len;
                self.copy_from = (self.pos + WINDOW * 2 - dist - 1) & WMASK;
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_streams_end_cleanly() {
        // Random garbage must either decode to something or fail, never hang or panic.
        let mut s = 7u32;
        for method in 1..=4u8 {
            for round in 0..200 {
                let data: Vec<u8> = (0..64 + round)
                    .map(|_| {
                        s = s.wrapping_mul(1_103_515_245).wrapping_add(12345);
                        (s >> 16) as u8
                    })
                    .collect();
                let mut d = Decoder::new(&data[..], data.len() as u64, 1 << 20, method);
                let mut out = Vec::new();
                let _ = d.read_to_end(&mut out);
                assert!(out.len() <= 1 << 20);
            }
        }
    }
}
