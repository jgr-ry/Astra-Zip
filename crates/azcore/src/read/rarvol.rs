//! Which files each part of a multi-part RAR holds, read from the block
//! headers themselves (RAR 1.5–4.x and RAR 5 layouts, as RARLAB documents
//! them). UnRAR follows the parts on its own and doesn't say where one ends;
//! a space-saving extraction needs to know, to delete each part once every
//! file in it is out. Only headers are read; data is skipped.

use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[derive(Debug, Default)]
pub(crate) struct VolScan {
    /// One per file header: (continues from the previous part, continues in the next).
    pub files: Vec<(bool, bool)>,
    /// Some(true) when the end block says another part follows.
    pub not_last: Option<bool>,
    pub encrypted_headers: bool,
}

const SIG5: &[u8] = b"Rar!\x1a\x07\x01\x00";
const SIG4: &[u8] = b"Rar!\x1a\x07\x00";

fn find_signature(f: &mut File) -> io::Result<Option<(u64, bool)>> {
    // A self-extracting first part has the program in front.
    let mut head = Vec::new();
    f.take(1 << 20).read_to_end(&mut head)?;
    for i in 0..head.len().saturating_sub(7) {
        if head[i..].starts_with(SIG5) {
            return Ok(Some((i as u64 + 8, true)));
        }
        if head[i..].starts_with(SIG4) {
            return Ok(Some((i as u64 + 7, false)));
        }
    }
    Ok(None)
}

fn read_vint(r: &mut impl Read) -> io::Result<(u64, usize)> {
    let mut v = 0u64;
    for i in 0..10 {
        let mut b = [0u8; 1];
        r.read_exact(&mut b)?;
        v |= ((b[0] & 0x7F) as u64) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Ok((v, i + 1));
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "bad number in a RAR header"))
}

fn vint_at(b: &[u8], pos: &mut usize) -> io::Result<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let byte = *b.get(*pos).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "short RAR header"))?;
        *pos += 1;
        v |= ((byte & 0x7F) as u64) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err(io::Error::new(io::ErrorKind::InvalidData, "bad number in a RAR header"))
}

pub(crate) fn scan(path: &Path) -> io::Result<VolScan> {
    let mut f = File::open(path)?;
    let len = f.metadata()?.len();
    let Some((start, v5)) = find_signature(&mut f)? else {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not a RAR part"));
    };
    let mut r = BufReader::with_capacity(64 << 10, f);
    let mut out = VolScan::default();
    let mut pos = start;
    while pos < len {
        r.seek(SeekFrom::Start(pos))?;
        if v5 {
            let mut crc = [0u8; 4];
            if r.read_exact(&mut crc).is_err() {
                break;
            }
            let (size, n) = read_vint(&mut r)?;
            if size == 0 || size > 2 << 20 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "bad RAR header size"));
            }
            let mut h = vec![0u8; size as usize];
            r.read_exact(&mut h)?;
            let mut p = 0;
            let kind = vint_at(&h, &mut p)?;
            let flags = vint_at(&h, &mut p)?;
            if flags & 1 != 0 {
                vint_at(&h, &mut p)?;
            }
            let data = if flags & 2 != 0 { vint_at(&h, &mut p)? } else { 0 };
            match kind {
                2 => out.files.push((flags & 0x08 != 0, flags & 0x10 != 0)),
                4 => {
                    out.encrypted_headers = true;
                    return Ok(out);
                }
                5 => {
                    out.not_last = Some(vint_at(&h, &mut p)? & 1 != 0);
                    break;
                }
                _ => {}
            }
            pos = advance(pos, (4 + n as u64).checked_add(size).and_then(|x| x.checked_add(data)), len)?;
        } else {
            let mut b = [0u8; 7];
            if r.read_exact(&mut b).is_err() {
                break;
            }
            let kind = b[2];
            let flags = u16::from_le_bytes([b[3], b[4]]);
            let size = u16::from_le_bytes([b[5], b[6]]) as u64;
            if size < 7 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "bad RAR header size"));
            }
            let mut rest = vec![0u8; size as usize - 7];
            r.read_exact(&mut rest)?;
            let u32_at = |i: usize| rest.get(i..i + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap()) as u64);
            let mut add = 0;
            match kind {
                0x74 | 0x7A => {
                    add = u32_at(0).unwrap_or(0);
                    if flags & 0x100 != 0 {
                        add |= u32_at(25).unwrap_or(0) << 32;
                    }
                    if kind == 0x74 {
                        out.files.push((flags & 0x01 != 0, flags & 0x02 != 0));
                    }
                }
                0x73 => {
                    if flags & 0x80 != 0 {
                        out.encrypted_headers = true;
                        return Ok(out);
                    }
                }
                0x7B => {
                    out.not_last = Some(flags & 0x01 != 0);
                    break;
                }
                _ => {
                    if flags & 0x8000 != 0 {
                        add = u32_at(0).unwrap_or(0);
                    }
                }
            }
            pos = advance(pos, size.checked_add(add), len)?;
        }
    }
    Ok(out)
}

/// The next block's position: strictly forward and inside the file (a
/// crafted header can't loop or run past the end).
fn advance(pos: u64, step: Option<u64>, len: u64) -> io::Result<u64> {
    match step.and_then(|s| pos.checked_add(s)) {
        Some(next) if next > pos && next <= len => Ok(next),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, "a RAR block runs past the end of its part")),
    }
}

/// "x.part01.rar" → "x.part02.rar"; "x.rar" → "x.r00" → "x.r01" … "x.r99" → "x.s00".
pub(crate) fn next_name(path: &Path) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    let lower = name.to_ascii_lowercase();
    if let Some(stem) = lower.strip_suffix(".rar") {
        if let Some(pos) = stem.rfind(".part") {
            let digits = &name[pos + 5..stem.len()];
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                let n: u64 = digits.parse().ok()?;
                let next = format!("{:0width$}", n + 1, width = digits.len());
                return Some(path.with_file_name(format!("{}{}{}", &name[..pos + 5], next, &name[stem.len()..])));
            }
        }
        let upper = name.ends_with(".RAR");
        return Some(path.with_file_name(format!("{}.{}00", &name[..name.len() - 4], if upper { 'R' } else { 'r' })));
    }
    let (head, ext) = name.rsplit_once('.')?;
    let e = ext.as_bytes();
    if e.len() == 3 && e[0].is_ascii_alphabetic() && e[1].is_ascii_digit() && e[2].is_ascii_digit() {
        let n = (e[1] - b'0') * 10 + (e[2] - b'0') + 1;
        let (letter, n) = if n == 100 { ((e[0] + 1) as char, 0) } else { (e[0] as char, n) };
        return Some(path.with_file_name(format!("{head}.{letter}{n:02}")));
    }
    None
}

/// Every part from `first` on, with what each holds. None when the set
/// can't be followed (headers encrypted, a part missing or unreadable).
pub(crate) fn volume_set(first: &Path) -> Option<Vec<(PathBuf, VolScan)>> {
    let mut out = Vec::new();
    let mut cur = first.to_path_buf();
    for _ in 0..10_000 {
        let scan = scan(&cur).ok()?;
        if scan.encrypted_headers {
            return None;
        }
        let more = scan.not_last;
        out.push((cur.clone(), scan));
        let next = next_name(&cur)?;
        match more {
            Some(true) => {
                if !next.exists() {
                    return None;
                }
            }
            Some(false) => break,
            None if next.exists() => {}
            None => break,
        }
        cur = next;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_names() {
        let n = |s: &str| next_name(Path::new(s)).unwrap().to_string_lossy().into_owned();
        assert_eq!(n("Juego.part1.rar"), "Juego.part2.rar");
        assert_eq!(n("Juego.part09.rar"), "Juego.part10.rar");
        assert_eq!(n("Juego.part99.rar"), "Juego.part100.rar");
        assert_eq!(n("x.rar"), "x.r00");
        assert_eq!(n("x.r00"), "x.r01");
        assert_eq!(n("x.r99"), "x.s00");
        assert_eq!(n("X.RAR"), "X.R00");
    }
}
