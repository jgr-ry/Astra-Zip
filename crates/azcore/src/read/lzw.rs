//! Unix `compress` (.Z) decoder: LZW with 9..16-bit codes, written from the
//! format's description (compress 4.x behaviour, including its quirk of
//! reading codes in groups of `n_bits` bytes and skipping the rest of a group
//! when the code width changes or the table is cleared).

use std::io::{self, Read};

const CLEAR: u32 = 256;

pub struct Decoder<R> {
    inner: R,
    started: bool,
    done: bool,
    block_mode: bool,
    max_bits: u32,
    max_max_code: u32,
    n_bits: u32,
    max_code: u32,
    free_ent: u32,
    clear_flag: bool,
    // The current group of codes.
    group: [u8; 16],
    bit_offset: usize,
    bit_size: usize,
    prefix: Vec<u16>,
    suffix: Vec<u8>,
    old_code: Option<u32>,
    fin_char: u8,
    stack: Vec<u8>,
    out: Vec<u8>,
    out_pos: usize,
}

impl<R: Read> Decoder<R> {
    pub fn new(inner: R) -> Self {
        Decoder {
            inner,
            started: false,
            done: false,
            block_mode: true,
            max_bits: 16,
            max_max_code: 1 << 16,
            n_bits: 9,
            max_code: 511,
            free_ent: 257,
            clear_flag: false,
            group: [0; 16],
            bit_offset: 0,
            bit_size: 0,
            prefix: vec![0; 1 << 16],
            suffix: (0..=255u8).chain(std::iter::repeat_n(0, (1 << 16) - 256)).collect(),
            old_code: None,
            fin_char: 0,
            stack: Vec::with_capacity(1 << 16),
            out: Vec::with_capacity(64 * 1024),
            out_pos: 0,
        }
    }

    fn header(&mut self) -> io::Result<()> {
        let mut h = [0u8; 3];
        self.inner.read_exact(&mut h)?;
        if h[0] != 0x1F || h[1] != 0x9D {
            return Err(bad("not a .Z file"));
        }
        self.max_bits = (h[2] & 0x1F) as u32;
        self.block_mode = h[2] & 0x80 != 0;
        if !(9..=16).contains(&self.max_bits) {
            return Err(bad("unsupported .Z code size"));
        }
        self.max_max_code = 1 << self.max_bits;
        self.free_ent = if self.block_mode { 257 } else { 256 };
        Ok(())
    }

    fn fill_group(&mut self, n: usize) -> io::Result<usize> {
        let mut got = 0;
        while got < n {
            match self.inner.read(&mut self.group[got..n]) {
                Ok(0) => break,
                Ok(k) => got += k,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
        Ok(got)
    }

    fn code(&mut self) -> io::Result<Option<u32>> {
        // Same widening rule as compress 4.x and gzip's unlzw (which, with -b9,
        // still widens once to 10 bits: the encoders do the same).
        let widen = self.free_ent > self.max_code;
        if self.clear_flag || self.bit_offset >= self.bit_size || widen {
            if widen {
                self.n_bits += 1;
                self.max_code = if self.n_bits == self.max_bits { self.max_max_code } else { (1 << self.n_bits) - 1 };
            }
            if self.clear_flag {
                self.n_bits = 9;
                self.max_code = 511;
                self.clear_flag = false;
            }
            let got = self.fill_group(self.n_bits as usize)?;
            if got == 0 {
                return Ok(None);
            }
            self.bit_offset = 0;
            // Only whole codes count.
            self.bit_size = (got * 8 + 1).saturating_sub(self.n_bits as usize);
            if self.bit_size == 0 {
                return Ok(None);
            }
        }
        let n = self.n_bits as usize;
        let mut code = 0u32;
        for i in 0..n {
            let bit = self.bit_offset + i;
            code |= (((self.group[bit / 8] >> (bit % 8)) & 1) as u32) << i;
        }
        self.bit_offset += n;
        Ok(Some(code))
    }

    /// Decodes codes until some output is ready (or the stream ends).
    fn step(&mut self) -> io::Result<()> {
        self.out.clear();
        self.out_pos = 0;
        while self.out.len() < 32 * 1024 {
            let Some(mut code) = self.code()? else {
                self.done = true;
                return Ok(());
            };
            let Some(old) = self.old_code else {
                if code > 255 {
                    return Err(bad("corrupt .Z data"));
                }
                self.old_code = Some(code);
                self.fin_char = code as u8;
                self.out.push(code as u8);
                continue;
            };
            if code == CLEAR && self.block_mode {
                self.clear_flag = true;
                self.free_ent = 256;
                match self.code()? {
                    Some(c) => code = c,
                    None => {
                        self.done = true;
                        return Ok(());
                    }
                }
            }
            let in_code = code;
            self.stack.clear();
            if code >= self.free_ent {
                if code > self.free_ent {
                    return Err(bad("corrupt .Z data"));
                }
                self.stack.push(self.fin_char);
                code = old;
            }
            while code >= 256 {
                self.stack.push(self.suffix[code as usize]);
                code = self.prefix[code as usize] as u32;
            }
            self.fin_char = self.suffix[code as usize];
            self.stack.push(self.fin_char);
            self.out.extend(self.stack.iter().rev());
            if self.free_ent < self.max_max_code {
                self.prefix[self.free_ent as usize] = old as u16;
                self.suffix[self.free_ent as usize] = self.fin_char;
                self.free_ent += 1;
            }
            self.old_code = Some(in_code);
        }
        Ok(())
    }
}

impl<R: Read> Read for Decoder<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.started {
            self.started = true;
            self.header()?;
        }
        while self.out_pos >= self.out.len() {
            if self.done {
                return Ok(0);
            }
            self.step()?;
        }
        let n = buf.len().min(self.out.len() - self.out_pos);
        buf[..n].copy_from_slice(&self.out[self.out_pos..self.out_pos + n]);
        self.out_pos += n;
        Ok(n)
    }
}

fn bad(m: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, m.to_string())
}
