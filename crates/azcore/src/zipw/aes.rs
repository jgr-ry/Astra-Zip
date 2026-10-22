//! WinZip AES-256 encryption (AE-2), the ZIP encryption Windows tools, 7-Zip,
//! WinRAR and macOS archivers all read. Layout of an encrypted entry:
//! salt (16) · password verifier (2) · AES-256-CTR data · HMAC-SHA1 (10).

use std::io::{self, Write};

use aes::Aes256;
use ctr::cipher::{KeyIvInit, StreamCipher};
use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use zeroize::Zeroizing;

pub const OVERHEAD: u64 = 16 + 2 + 10;
const ITERATIONS: u32 = 1000;

type Ctr = ctr::Ctr128LE<Aes256>;

/// The 0x9901 extra field: AE-2, "AE", strength 3 (256-bit), real method.
pub fn extra_field(actual_method: u16) -> Vec<u8> {
    let mut b = Vec::with_capacity(11);
    b.extend_from_slice(&0x9901u16.to_le_bytes());
    b.extend_from_slice(&7u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(b"AE");
    b.push(3);
    b.extend_from_slice(&actual_method.to_le_bytes());
    b
}

pub struct Encryptor {
    ctr: Ctr,
    mac: Hmac<Sha1>,
}

impl Encryptor {
    /// Derives keys from `password` with a fresh random salt; returns the
    /// encryptor and the 18-byte prefix (salt + verifier) to write first.
    pub fn new(password: &str) -> io::Result<(Self, [u8; 18])> {
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|e| io::Error::other(e.to_string()))?;
        let mut keys = Zeroizing::new([0u8; 66]);
        pbkdf2::pbkdf2_hmac::<Sha1>(password.as_bytes(), &salt, ITERATIONS, keys.as_mut());
        let mut iv = [0u8; 16];
        iv[0] = 1; // WinZip's counter is little-endian and starts at 1
        let ctr = Ctr::new_from_slices(&keys[..32], &iv).map_err(|_| io::Error::other("bad AES key"))?;
        let mac = <Hmac<Sha1> as KeyInit>::new_from_slice(&keys[32..64]).map_err(|_| io::Error::other("bad HMAC key"))?;
        let mut prefix = [0u8; 18];
        prefix[..16].copy_from_slice(&salt);
        prefix[16..].copy_from_slice(&keys[64..66]);
        Ok((Encryptor { ctr, mac }, prefix))
    }

    pub fn encrypt(&mut self, buf: &mut [u8]) {
        self.ctr.apply_keystream(buf);
        self.mac.update(buf);
    }

    pub fn finish(self) -> [u8; 10] {
        let tag = self.mac.finalize().into_bytes();
        let mut out = [0u8; 10];
        out.copy_from_slice(&tag[..10]);
        out
    }
}

/// Encrypts everything written through it into `inner`.
pub struct EncryptWriter<W: Write> {
    inner: W,
    enc: Option<Encryptor>,
    buf: Vec<u8>,
}

impl<W: Write> EncryptWriter<W> {
    pub fn new(mut inner: W, password: &str) -> io::Result<Self> {
        let (enc, prefix) = Encryptor::new(password)?;
        inner.write_all(&prefix)?;
        Ok(EncryptWriter { inner, enc: Some(enc), buf: Vec::with_capacity(256 * 1024) })
    }

    pub fn finish(mut self) -> io::Result<W> {
        let enc = self.enc.take().expect("finish once");
        self.inner.write_all(&enc.finish())?;
        Ok(self.inner)
    }
}

impl<W: Write> Write for EncryptWriter<W> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.buf.clear();
        self.buf.extend_from_slice(data);
        self.enc.as_mut().expect("not finished").encrypt(&mut self.buf);
        self.inner.write_all(&self.buf)?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
