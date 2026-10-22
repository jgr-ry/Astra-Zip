use std::sync::OnceLock;

/// The local UTC offset, read once. (Reading it later from a multithreaded
/// process can fail on Unix; UTC is the fallback.)
pub fn local_offset() -> time::UtcOffset {
    static OFF: OnceLock<time::UtcOffset> = OnceLock::new();
    *OFF.get_or_init(|| time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC))
}

/// Call early (before threads start) so `local_offset` gets the real value.
pub fn init() {
    let _ = local_offset();
}

/// Unix seconds → MS-DOS (date, time) in local time, clamped to 1980..2107.
pub fn unix_to_dos(secs: i64) -> (u16, u16) {
    let dt = time::OffsetDateTime::from_unix_timestamp(secs).unwrap_or(time::OffsetDateTime::UNIX_EPOCH).to_offset(local_offset());
    let year = dt.year().clamp(1980, 2107) as u16;
    let date = ((year - 1980) << 9) | ((dt.month() as u16) << 5) | dt.day() as u16;
    let time = ((dt.hour() as u16) << 11) | ((dt.minute() as u16) << 5) | (dt.second() as u16 / 2);
    if dt.year() < 1980 {
        return ((1 << 5) | 1, 0);
    }
    (date, time)
}

/// MS-DOS (date, time) in local time → Unix seconds.
pub fn dos_to_unix(date: u16, time: u16) -> Option<i64> {
    let year = 1980 + (date >> 9) as i32;
    let month = time::Month::try_from(((date >> 5) & 0xF) as u8).ok()?;
    let day = (date & 0x1F) as u8;
    let d = time::Date::from_calendar_date(year, month, day).ok()?;
    let t = time::Time::from_hms((time >> 11) as u8, ((time >> 5) & 0x3F) as u8, ((time & 0x1F) * 2).min(59) as u8).ok()?;
    Some(time::PrimitiveDateTime::new(d, t).assume_offset(local_offset()).unix_timestamp())
}

pub fn mtime_secs(meta: &std::fs::Metadata) -> i64 {
    meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64)
}

/// Unix permission bits for a file on disk (synthesised on Windows).
pub fn unix_mode(meta: &std::fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode()
    }
    #[cfg(not(unix))]
    {
        let ro = meta.permissions().readonly();
        if meta.is_dir() {
            0o040755
        } else if ro {
            0o100444
        } else {
            0o100644
        }
    }
}

/// File extensions whose content is already compressed: trying again only
/// costs time. Astra Zip stores these as they are (WinRAR re-compresses them).
pub fn is_precompressed(name: &str) -> bool {
    const EXT: &[&str] = &[
        "zip", "7z", "rar", "gz", "tgz", "xz", "txz", "bz2", "zst", "lz4", "lzma", "cab", "jar", "apk", "aab", "ipa", "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif",
        "jxl", "mp3", "aac", "m4a", "ogg", "opus", "flac", "wma", "mp4", "m4v", "mkv", "mov", "avi", "webm", "wmv", "flv", "docx", "xlsx", "pptx", "odt", "ods", "odp", "epub",
        "woff", "woff2", "pdf", "msi", "dmg", "squashfs", "br",
    ];
    match name.rsplit_once('.') {
        Some((_, ext)) => EXT.iter().any(|e| ext.eq_ignore_ascii_case(e)),
        None => false,
    }
}

/// Temp files are created private (0600 on Unix); a finished archive gets the
/// usual permissions (0644 minus the umask's intent), like any saved file.
pub fn normal_permissions(_p: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(_p, std::fs::Permissions::from_mode(0o644));
    }
}
