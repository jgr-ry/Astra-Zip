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
    // Read-only formats, opened and extracted like WinRAR does.
    /// CD/DVD images: ISO 9660 (with Joliet and Rock Ridge names) and UDF.
    Iso,
    /// Microsoft Cabinet (MSZIP, LZX, stored).
    Cab,
    Arj,
    /// LHA / LZH.
    Lzh,
    /// Unix `compress` (.Z).
    Z,
    /// lzip (.lz).
    Lz,
    TarZ,
    TarLz,
    /// uuencoded files (.uue, .uu, .xxe).
    Uue,
}

impl Format {
    pub const ALL: [Format; 21] = [
        Format::Zip,
        Format::SevenZ,
        Format::Rar,
        Format::Tar,
        Format::TarGz,
        Format::TarXz,
        Format::TarBz2,
        Format::TarZst,
        Format::Gz,
        Format::Xz,
        Format::Bz2,
        Format::Zst,
        Format::Iso,
        Format::Cab,
        Format::Arj,
        Format::Lzh,
        Format::Z,
        Format::Lz,
        Format::TarZ,
        Format::TarLz,
        Format::Uue,
    ];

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
            Format::Iso => "iso",
            Format::Cab => "cab",
            Format::Arj => "arj",
            Format::Lzh => "lzh",
            Format::Z => "Z",
            Format::Lz => "lz",
            Format::TarZ => "tar.Z",
            Format::TarLz => "tar.lz",
            Format::Uue => "uue",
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
            Format::Iso => "ISO",
            Format::Cab => "CAB",
            Format::Arj => "ARJ",
            Format::Lzh => "LZH",
            Format::Z => "Z",
            Format::Lz => "LZ",
            Format::TarZ => "TAR.Z",
            Format::TarLz => "TAR.LZ",
            Format::Uue => "UUE",
        }
    }

    /// Formats Astra Zip can create. RAR is read-only (its licence forbids
    /// writing it with the official code, and we won't clone it); the legacy
    /// formats (ISO, CAB, ARJ, LZH, Z, LZ, UUE) are opened and extracted, as
    /// WinRAR does.
    pub fn can_write(self) -> bool {
        matches!(
            self,
            Format::Zip | Format::SevenZ | Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst | Format::Gz | Format::Xz | Format::Bz2 | Format::Zst
        )
    }

    /// Formats whose entries can be edited in place (add/delete/rename).
    pub fn can_edit(self) -> bool {
        matches!(self, Format::Zip | Format::SevenZ | Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst)
    }

    /// A single compressed stream (one file, no directory).
    pub fn is_single_stream(self) -> bool {
        matches!(self, Format::Gz | Format::Xz | Format::Bz2 | Format::Zst | Format::Z | Format::Lz)
    }

    pub fn is_tar(self) -> bool {
        matches!(self, Format::Tar | Format::TarGz | Format::TarXz | Format::TarBz2 | Format::TarZst | Format::TarZ | Format::TarLz)
    }

    pub fn supports_password(self) -> bool {
        matches!(self, Format::Zip | Format::SevenZ)
    }

    /// The format from a file name alone (for output names and tiebreaks).
    pub fn from_name(name: &str) -> Option<Format> {
        let lower = name.to_ascii_lowercase();
        let n = strip_volume_suffix(&lower);
        let ends = |s: &str| n.ends_with(s);
        // `.Z` is case-sensitive by tradition (`.z` was the old `pack`), but
        // Windows users rename freely; accept both.
        Some(if ends(".tar.gz") || ends(".tgz") || ends(".taz.gz") {
            Format::TarGz
        } else if ends(".tar.xz") || ends(".txz") {
            Format::TarXz
        } else if ends(".tar.bz2") || ends(".tbz2") || ends(".tbz") || ends(".tb2") || ends(".tar.bz") {
            Format::TarBz2
        } else if ends(".tar.zst") || ends(".tzst") || ends(".tar.zstd") {
            Format::TarZst
        } else if ends(".tar.z") || ends(".taz") || ends(".tz") {
            Format::TarZ
        } else if ends(".tar.lz") || ends(".tlz") {
            Format::TarLz
        } else if ends(".tar") {
            Format::Tar
        } else if ZIP_NAMES.iter().any(|e| ends(e)) {
            Format::Zip
        } else if ends(".7z") || ends(".cb7") {
            Format::SevenZ
        } else if ends(".rar") || ends(".cbr") || is_rar_volume_name(n) {
            Format::Rar
        } else if ends(".gz") || ends(".gzip") {
            Format::Gz
        } else if ends(".xz") {
            Format::Xz
        } else if ends(".bz2") || ends(".bz") || ends(".bzip2") {
            Format::Bz2
        } else if ends(".zst") || ends(".zstd") {
            Format::Zst
        } else if ends(".iso") || ends(".udf") || ends(".img") {
            Format::Iso
        } else if ends(".cab") {
            Format::Cab
        } else if ends(".arj") || is_arj_volume_name(n) {
            Format::Arj
        } else if ends(".lzh") || ends(".lha") {
            Format::Lzh
        } else if ends(".z") {
            Format::Z
        } else if ends(".lz") {
            Format::Lz
        } else if ends(".uue") || ends(".uu") || ends(".xxe") {
            Format::Uue
        } else {
            return None;
        })
    }

    /// Every extension Astra Zip opens, for "Open" dialogs and "Open with".
    pub fn open_extensions() -> &'static [&'static str] {
        OPEN_EXTENSIONS
    }
}

/// ZIP under other names: Java, Android, Office, OpenDocument, e-books, comics, WinZip's ZIPX…
const ZIP_NAMES: &[&str] = &[
    ".zip",
    ".zipx",
    ".jar",
    ".war",
    ".ear",
    ".apk",
    ".aab",
    ".xapk",
    ".ipa",
    ".appx",
    ".appxbundle",
    ".msix",
    ".msixbundle",
    ".vsix",
    ".nupkg",
    ".xpi",
    ".crx",
    ".docx",
    ".xlsx",
    ".pptx",
    ".docm",
    ".xlsm",
    ".pptm",
    ".odt",
    ".ods",
    ".odp",
    ".odg",
    ".epub",
    ".cbz",
    ".kmz",
    ".whl",
    ".sketch",
];

const OPEN_EXTENSIONS: &[&str] = &[
    "zip", "zipx", "7z", "rar", "tar", "gz", "tgz", "xz", "txz", "bz2", "bz", "tbz", "tbz2", "zst", "tzst", "iso", "img", "udf", "cab", "arj", "lzh", "lha", "z", "taz", "lz",
    "tlz", "uue", "uu", "xxe", "jar", "apk", "cbz", "cbr", "cb7", "epub", "001",
];

fn strip_volume_suffix(n: &str) -> &str {
    // "backup.7z.001" → "backup.7z"
    if let Some((head, tail)) = n.rsplit_once('.') {
        if tail.len() == 3 && tail.bytes().all(|b| b.is_ascii_digit()) {
            return head;
        }
    }
    n
}

fn is_arj_volume_name(n: &str) -> bool {
    // ARJ volumes: .a01, .a02…
    n.rsplit_once('.').is_some_and(|(_, ext)| ext.len() == 3 && ext.starts_with('a') && ext[1..].bytes().all(|b| b.is_ascii_digit()))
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
    // Disc images keep their signature at 32 KiB (sector 16).
    if is_disc_image(&mut f)? {
        return Ok(Format::Iso);
    }
    // Self-extracting RAR (.exe): the archive starts after the program.
    if has_rar_inside(&mut f)? {
        return Ok(Format::Rar);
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
    if starts(&[0x1F, 0x9D]) {
        return Some(if tarish || inner_is_tar(head, Format::Z) { Format::TarZ } else { Format::Z });
    }
    if starts(b"LZIP") && head.len() > 4 && head[4] <= 1 {
        return Some(if tarish || inner_is_tar(head, Format::Lz) { Format::TarLz } else { Format::Lz });
    }
    if head.len() >= 262 && &head[257..262] == b"ustar" {
        return Some(Format::Tar);
    }
    if starts(b"MSCF\0\0\0\0") {
        return Some(Format::Cab);
    }
    if is_arj_header(head) {
        return Some(Format::Arj);
    }
    if head.len() > 21 && head[2] == b'-' && head[6] == b'-' && matches!(&head[3..5], b"lh" | b"lz" | b"pm") {
        return Some(Format::Lzh);
    }
    // Old tar archives (v7, no "ustar") only by name, after a header checksum check.
    if by_name == Some(Format::Tar) && head.len() >= 512 && tar_checksum_ok(&head[..512]) {
        return Some(Format::Tar);
    }
    if (by_name == Some(Format::Uue) || by_name.is_none()) && crate::read::uue::find_begin(head).is_some() {
        return Some(Format::Uue);
    }
    None
}

/// ARJ main header: 0x60 0xEA, a size of 1..=2600, and the "main header" file type 2.
fn is_arj_header(head: &[u8]) -> bool {
    if head.len() < 12 || head[0] != 0x60 || head[1] != 0xEA {
        return false;
    }
    let size = u16::from_le_bytes([head[2], head[3]]) as usize;
    (1..=2600).contains(&size) && head[4] >= 0x1E && head.get(10) == Some(&2)
}

fn tar_checksum_ok(h: &[u8]) -> bool {
    let field = std::str::from_utf8(&h[148..156]).unwrap_or("").trim_matches(|c: char| c == '\0' || c == ' ');
    let Ok(want) = u32::from_str_radix(field, 8) else { return false };
    let sum: u32 = h.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { b' ' as u32 } else { *b as u32 }).sum();
    sum == want && h[0] != 0
}

/// ISO 9660 ("CD001") or UDF ("BEA01"/"NSR0x") volume descriptors at sector 16.
fn is_disc_image(f: &mut File) -> Result<bool> {
    let len = f.seek(SeekFrom::End(0))?;
    for sector in 16..20u64 {
        let at = sector * 2048;
        if at + 6 > len {
            return Ok(false);
        }
        f.seek(SeekFrom::Start(at))?;
        let mut b = [0u8; 6];
        f.read_exact(&mut b)?;
        if matches!(&b[1..6], b"CD001" | b"BEA01" | b"NSR02" | b"NSR03") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A RAR signature inside the first 4 MiB of an .exe (WinRAR's SFX modules are smaller).
fn has_rar_inside(f: &mut File) -> Result<bool> {
    f.seek(SeekFrom::Start(0))?;
    let mut mz = [0u8; 2];
    if f.read_exact(&mut mz).is_err() || &mz != b"MZ" {
        return Ok(false);
    }
    f.seek(SeekFrom::Start(0))?;
    let mut buf = Vec::new();
    f.take(4 << 20).read_to_end(&mut buf)?;
    Ok(buf.windows(7).any(|w| w == b"Rar!\x1A\x07\x00" || w == b"Rar!\x1A\x07\x01"))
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
        Format::Z => read_up_to(&mut crate::read::lzw::Decoder::new(head), &mut out),
        Format::Lz => match liblzma::stream::Stream::new_lzip_decoder(u64::MAX, 0) {
            Ok(st) => read_up_to(&mut liblzma::read::XzDecoder::new_stream(head, st), &mut out),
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
