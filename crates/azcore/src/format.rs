//! Archive formats and detection by content (magic bytes), with the file name
//! only as a tiebreaker. A renamed .zip still opens as a ZIP.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    Zip,
    SevenZ,
    Rar,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Gz,
    Xz,
    Bz2,
    Zst,
}

impl Format {
    pub const ALL: [Format; 12] =
        [Format::Zip, Format::SevenZ, Format::Rar, Format::Tar, Format::TarGz, Format::TarXz, Format::TarBz2, Format::TarZst, Format::Gz, Format::Xz, Format::Bz2, Format::Zst];

    pub fn extension(self) -> &'static str {
        match self {
            Format::Zip => "zip",
            Format::SevenZ => "7z",
            Format::Rar => "rar",
            Format::Tar => "tar",
            Format::TarGz => "tar.gz",
            Format::TarXz => "tar.xz",
            Format::TarBz2 => "tar.bz2",
            Format::TarZst => "tar.zst",
            Format::Gz => "gz",
            Format::Xz => "xz",
            Format::Bz2 => "bz2",
            Format::Zst => "zst",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Format::Zip => "ZIP",
            Format::SevenZ => "7Z",
            Format::Rar => "RAR",
            Format::Tar => "TAR",
            Format::TarGz => "TAR.GZ",
            Format::TarXz => "TAR.XZ",
            Format::TarBz2 => "TAR.BZ2",
            Format::TarZst => "TAR.ZST",
            Format::Gz => "GZ",
            Format::Xz => "XZ",
            Format::Bz2 => "BZ2",
            Format::Zst => "ZST",
        }
    }

    /// Formats Astra Zip can create. RAR is read-only (its licence forbids
    /// writing it with the official code, and we won't clone it).
    pub fn can_write(self) -> bool {
        self != Format::Rar
    }

    /// Formats whose entries can be edited in place (add/delete/rename).
    pub fn can_edit(self) -> bool {
        matches!(self, Format::Zip | Format::SevenZ | Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst)
    }

    /// A single compressed stream (one file, no directory).
    pub fn is_single_stream(self) -> bool {
        matches!(self, Format::Gz | Format::Xz | Format::Bz2 | Format::Zst)
    }

    pub fn is_tar(self) -> bool {
        matches!(self, Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst)
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Format::Zip | Format::SevenZ)
    }

    /// The format from a file name alone (for output names and tiebreaks).
    pub fn from_name(name: &str) -> Option<Format> {
        let n = name.to_ascii_lowercase();
        let n = strip_volume_suffix(&n);
        let ends = |s: &str| n.ends_with(s);
        Some(if ends(".tar.gz") || ends(".tgz") {
            Format::TarGz
        } else if ends(".tar.xz") || ends(".txz") {
            Format::TarXz
        } else if ends(".tar.bz2") || ends(".tbz2") || ends(".tbz") {
            Format::TarBz2
        } else if ends(".tar.zst") || ends(".tzst") {
            Format::TarZst
        } else if ends(".tar") {
            Format::Tar
        } else if ends(".zip") || ends(".jar") || ends(".apk") || ends(".docx") || ends(".xlsx") || ends(".pptx") || ends(".odt") || ends(".epub") || ends(".cbz") {
            Format::Zip
        } else if ends(".7z") {
            Format::SevenZ
        } else if ends(".rar") || ends(".cbr") || is_rar_volume_name(n) {
            Format::Rar
        } else if ends(".gz") {
            Format::Gz
        } else if ends(".xz") {
            Format::Xz
        } else if ends(".bz2") {
            Format::Bz2
        } else if ends(".zst") {
            Format::Zst
        } else {
            return None;
        })
    }
}

fn strip_volume_suffix(n: &str) -> &str {
    // "backup.7z.001" → "backup.7z"
    if let Some((head, tail)) = n.rsplit_once('.') {
        if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    n
}

fn is_rar_volume_name(n: &str) -> bool {
    // old-style volumes: .r00, .r01…
    n.rsplit_once('.').is_some_and(|(_, ext)| ext.len() == 3 && ext.starts_with('r') && ext[1..].bytes().all(|b| b.is_ascii_digit()))
}

/// Magic-byte detection. Reads at most a few KiB.
pub fn detect(path: &Path) -> Result<Format> {
    let mut f = File::open(path).map_err(|e| Error::at(path, e))?;
    let mut head = vec![0u8; 4096];
    let n = read_up_to(&mut f, &mut head)?;
    head.truncate(n);
    let by_name = path.file_name().and_then(|s| s.to_str()).and_then(Format::from_name);

    if let Some(f) = detect_bytes(&head, by_name) {
        return Ok(f);
    }
    // A ZIP with something in front (self-extracting .exe, a stub): look for
    // the end-of-central-directory record at the end.
    if has_zip_eocd(&mut f)? {
        return Ok(Format::Zip);
    }
    // Split 7-Zip-style volumes "x.zip.001": the first part starts with the
    // real header, handled above; otherwise trust the name.
    by_name.filter(|f| *f == Format::Rar).ok_or(Error::NotAnArchive)
}

pub fn detect_bytes(head: &[u8], by_name: Option<Format>) -> Option<Format> {
    let starts = |m: &[u8]| head.starts_with(m);
    if starts(b"PK\x03\x04") || starts(b"PK\x05\x06") || starts(b"PK\x07\x08") || starts(b"PK00PK\x03\x04") {
        return Some(Format::Zip);
    }
    if starts(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(Format::SevenZ);
    }
    if starts(b"Rar!\x1A\x07") {
        return Some(Format::Rar);
    }
    let tarish = matches!(by_name, Some(f) if f.is_tar());
    if starts(&[0x1F, 0x8B]) {
        return Some(if tarish || inner_is_tar(head, Format::Gz) { Format::TarGz } else { Format::Gz });
    }
    if starts(&[0xFD, b'7', b'z', b'X', b'Z', 0x00]) {
        return Some(if tarish || inner_is_tar(head, Format::Xz) { Format::TarXz } else { Format::Xz });
    }
    if starts(b"BZh") && head.len() > 3 && (b'1'..=b'9').contains(&head[3]) {
        return Some(if tarish || inner_is_tar(head, Format::Bz2) { Format::TarBz2 } else { Format::Bz2 });
    }
    if starts(&[0x28, 0xB5, 0x2F, 0xFD]) {
        return Some(if tarish || inner_is_tar(head, Format::Zst) { Format::TarZst } else { Format::Zst });
    }
    if head.len() >= 262 && &head[257..262] == b"ustar" {
        return Some(Format::Tar);
    }
    None
}

/// Peeks into a compressed stream's first bytes to see a tar header.
fn inner_is_tar(head: &[u8], fmt: Format) -> bool {
    let mut out = vec![0u8; 512];
    let n = match fmt {
        Format::Gz => read_up_to(&mut flate2::read::MultiGzDecoder::new(head), &mut out),
        Format::Xz => read_up_to(&mut liblzma::read::XzDecoder::new(head), &mut out),
        Format::Bz2 => read_up_to(&mut bzip2::read::BzDecoder::new(head), &mut out),
        Format::Zst => match zstd::stream::read::Decoder::new(head) {
            Ok(mut d) => read_up_to(&mut d, &mut out),
            Err(_) => return false,
        },
        _ => return false,
    };
    // A truncated stream errors out; whatever was decoded before still counts.
    let n = n.unwrap_or(0);
    n >= 262 && &out[257..262] == b"ustar"
}

fn read_up_to(r: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) if n > 0 => {
                let _ = e;
                break;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

fn has_zip_eocd(f: &mut File) -> Result<bool> {
    let len = f.seek(SeekFrom::End(0))?;
    let tail = len.min(65_557);
    f.seek(SeekFrom::Start(len - tail))?;
    let mut buf = vec![0u8; tail as usize];
    f.read_exact(&mut buf)?;
    Ok(buf.windows(4).any(|w| w == b"PK\x05\x06"))
}
