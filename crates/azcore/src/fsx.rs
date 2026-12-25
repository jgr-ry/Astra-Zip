//! File-system facts and tricks the space-saving and resumable jobs rely on:
//! free space, whether two paths share a disk, the kind of file system,
//! giving a byte range of a file back to the disk without moving any data
//! (a sparse "hole"), and writes and renames that survive a power cut.

use std::{
    fs::File,
    io,
    path::{Path, PathBuf},
};

use serde::Serialize;

/// The biggest file FAT32 can hold (4 GiB minus one byte).
pub const FAT32_MAX_FILE: u64 = (4 << 30) - 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FsKind {
    Fat32,
    ExFat,
    Ntfs,
    Other,
}

/// The nearest folder of `p` that exists (a destination may not exist yet).
pub fn existing_ancestor(p: &Path) -> PathBuf {
    let mut cur = if p.as_os_str().is_empty() { PathBuf::from(".") } else { p.to_path_buf() };
    loop {
        if cur.exists() {
            return cur;
        }
        if !cur.pop() || cur.as_os_str().is_empty() {
            return PathBuf::from(".");
        }
    }
}

/// Bytes this user can still write on the disk holding `path`.
pub fn free_space(path: &Path) -> Option<u64> {
    imp::free_space(&existing_ancestor(path))
}

/// Whether two paths are on the same disk (volume / file system).
pub fn same_volume(a: &Path, b: &Path) -> bool {
    imp::same_volume(&existing_ancestor(a), &existing_ancestor(b))
}

pub fn fs_kind(path: &Path) -> FsKind {
    imp::fs_kind(&existing_ancestor(path))
}

/// Makes `file` able to hold holes (Windows wants that asked first).
pub fn prepare_sparse(file: &File) -> io::Result<()> {
    imp::prepare_sparse(file)
}

/// Gives `len` bytes at `offset` back to the disk: they read as zeros
/// afterwards and the file keeps its length. `file` must be open for writing.
pub fn punch_hole(file: &File, offset: u64, len: u64) -> io::Result<()> {
    if len == 0 {
        return Ok(());
    }
    imp::punch_hole(file, offset, len)
}

/// Whether files in `dir` can have holes punched in them (NTFS, ReFS, ext4,
/// XFS, Btrfs, tmpfs… yes; FAT32 and exFAT no). Checked for real, with a
/// small scratch file.
pub fn can_punch(dir: &Path) -> bool {
    let Ok(f) = tempfile::tempfile_in(existing_ancestor(dir)) else { return false };
    let probe = || -> io::Result<bool> {
        use std::io::{Read, Seek, SeekFrom, Write};
        let mut f = &f;
        f.write_all(&vec![0xA5u8; 192 << 10])?;
        prepare_sparse(f)?;
        punch_hole(f, 64 << 10, 64 << 10)?;
        let mut back = vec![0u8; 64 << 10];
        f.seek(SeekFrom::Start(64 << 10))?;
        f.read_exact(&mut back)?;
        Ok(back.iter().all(|b| *b == 0))
    };
    probe().unwrap_or(false)
}

/// Bytes the disk really holds for a file (less than its length once it has holes).
pub fn allocated(path: &Path) -> Option<u64> {
    imp::allocated(path)
}

/// Makes a folder's entries (files created, renamed or removed in it)
/// durable. Windows makes them durable with the file itself.
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    imp::sync_dir(dir)
}

/// Renames `from` over `to`, and on Windows doesn't return before the
/// change is on the disk.
pub fn rename_durable(from: &Path, to: &Path) -> io::Result<()> {
    imp::rename_durable(from, to)
}

/// Which file this is on its disk (device and file number): tells a file
/// apart from another one put in its place under the same name.
pub fn file_id(path: &Path) -> Option<(u64, u64)> {
    imp::file_id(path)
}

/// How many names (hard links) the file has.
pub fn link_count(path: &Path) -> Option<u64> {
    imp::link_count(path)
}

/// "No space left on the device" (or over quota).
pub fn is_disk_full(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::StorageFull || e.kind() == io::ErrorKind::QuotaExceeded {
        return true;
    }
    match e.raw_os_error() {
        #[cfg(windows)]
        Some(code) => code == 112 || code == 39, // ERROR_DISK_FULL, ERROR_HANDLE_DISK_FULL
        #[cfg(unix)]
        Some(code) => code == libc::ENOSPC || code == libc::EDQUOT,
        #[cfg(not(any(windows, unix)))]
        Some(_) => false,
        None => e.to_string().to_ascii_lowercase().contains("no space left"),
    }
}

/// "File too large" for this file system (FAT32's 4 GiB).
pub fn is_file_too_large(e: &io::Error) -> bool {
    if e.kind() == io::ErrorKind::FileTooLarge {
        return true;
    }
    match e.raw_os_error() {
        #[cfg(windows)]
        Some(code) => code == 223, // ERROR_FILE_TOO_LARGE
        #[cfg(unix)]
        Some(code) => code == libc::EFBIG,
        _ => false,
    }
}

#[cfg(unix)]
mod imp {
    use std::{
        ffi::CString,
        fs::File,
        io,
        os::unix::{ffi::OsStrExt, fs::MetadataExt},
        path::Path,
    };

    use super::FsKind;

    fn cpath(p: &Path) -> Option<CString> {
        CString::new(p.as_os_str().as_bytes()).ok()
    }

    pub fn free_space(p: &Path) -> Option<u64> {
        let c = cpath(p)?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        Some(s.f_bavail as u64 * s.f_frsize as u64)
    }

    pub fn same_volume(a: &Path, b: &Path) -> bool {
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev(),
            _ => false,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn fs_kind(p: &Path) -> FsKind {
        let Some(c) = cpath(p) else { return FsKind::Other };
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
            return FsKind::Other;
        }
        match s.f_type as i64 {
            0x4d44 => FsKind::Fat32,
            0x2011_BAB0 => FsKind::ExFat,
            0x5346_544e | 0x6573_7546 => FsKind::Ntfs, // ntfs3 / ntfs-3g (fuse reports fuse; best effort)
            _ => FsKind::Other,
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pub fn fs_kind(p: &Path) -> FsKind {
        let Some(c) = cpath(p) else { return FsKind::Other };
        let mut s: libc::statfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
            return FsKind::Other;
        }
        let name: Vec<u8> = s.f_fstypename.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        match name.as_slice() {
            b"msdos" => FsKind::Fat32,
            b"exfat" => FsKind::ExFat,
            b"ntfs" => FsKind::Ntfs,
            _ => FsKind::Other,
        }
    }

    pub fn prepare_sparse(_f: &File) -> io::Result<()> {
        Ok(())
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    pub fn punch_hole(f: &File, offset: u64, len: u64) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let r = unsafe { libc::fallocate(f.as_raw_fd(), libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE, offset as libc::off_t, len as libc::off_t) };
        if r == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    pub fn punch_hole(_f: &File, _offset: u64, _len: u64) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "holes are not supported here"))
    }

    pub fn allocated(p: &Path) -> Option<u64> {
        std::fs::metadata(p).ok().map(|m| m.blocks() * 512)
    }

    pub fn file_id(p: &Path) -> Option<(u64, u64)> {
        let m = std::fs::metadata(p).ok()?;
        // The number of a deleted file is handed out again at once (ext4), so
        // the creation time, where the disk keeps it, is part of the identity.
        let born = m.created().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        Some((m.dev() ^ born, m.ino()))
    }

    pub fn link_count(p: &Path) -> Option<u64> {
        std::fs::metadata(p).ok().map(|m| m.nlink())
    }

    pub fn sync_dir(dir: &Path) -> io::Result<()> {
        File::open(dir)?.sync_all()
    }

    pub fn rename_durable(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)?;
        if let Some(parent) = to.parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = sync_dir(parent);
        }
        Ok(())
    }
}

#[cfg(windows)]
mod imp {
    use std::{
        fs::File,
        io,
        os::windows::{ffi::OsStrExt, io::AsRawHandle},
        path::Path,
    };

    use windows_sys::Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetCompressedFileSizeW, GetDiskFreeSpaceExW, GetFileInformationByHandle, GetVolumeInformationW, GetVolumePathNameW, MoveFileExW, BY_HANDLE_FILE_INFORMATION,
            INVALID_FILE_SIZE, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        },
        System::{
            Ioctl::{FILE_ZERO_DATA_INFORMATION, FSCTL_SET_SPARSE, FSCTL_SET_ZERO_DATA},
            IO::DeviceIoControl,
        },
    };

    use super::FsKind;

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn volume_root(p: &Path) -> Option<Vec<u16>> {
        let w = wide(p);
        let mut buf = vec![0u16; 1024];
        let ok = unsafe { GetVolumePathNameW(w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        if ok == 0 {
            return None;
        }
        let end = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        buf.truncate(end);
        buf.push(0);
        Some(buf)
    }

    pub fn free_space(p: &Path) -> Option<u64> {
        let w = wide(p);
        let mut avail = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(avail)
    }

    pub fn same_volume(a: &Path, b: &Path) -> bool {
        match (volume_root(a), volume_root(b)) {
            (Some(x), Some(y)) => String::from_utf16_lossy(&x).to_lowercase() == String::from_utf16_lossy(&y).to_lowercase(),
            _ => false,
        }
    }

    pub fn fs_kind(p: &Path) -> FsKind {
        let Some(root) = volume_root(p) else { return FsKind::Other };
        let mut name = [0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(root.as_ptr(), std::ptr::null_mut(), 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), name.as_mut_ptr(), name.len() as u32)
        };
        if ok == 0 {
            return FsKind::Other;
        }
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        match String::from_utf16_lossy(&name[..end]).to_ascii_uppercase().as_str() {
            "FAT32" | "FAT" | "FAT16" => FsKind::Fat32,
            "EXFAT" => FsKind::ExFat,
            "NTFS" => FsKind::Ntfs,
            _ => FsKind::Other,
        }
    }

    fn ioctl(f: &File, code: u32, input: *const core::ffi::c_void, len: u32) -> io::Result<()> {
        let mut returned = 0u32;
        let ok = unsafe { DeviceIoControl(f.as_raw_handle() as HANDLE, code, input, len, std::ptr::null_mut(), 0, &mut returned, std::ptr::null_mut()) };
        if ok == 0 {
            Err(io::Error::last_os_error())
        } else {
            Ok(())
        }
    }

    pub fn prepare_sparse(f: &File) -> io::Result<()> {
        ioctl(f, FSCTL_SET_SPARSE, std::ptr::null(), 0)
    }

    pub fn punch_hole(f: &File, offset: u64, len: u64) -> io::Result<()> {
        let info = FILE_ZERO_DATA_INFORMATION { FileOffset: offset as i64, BeyondFinalZero: (offset + len) as i64 };
        ioctl(f, FSCTL_SET_ZERO_DATA, &info as *const _ as *const core::ffi::c_void, std::mem::size_of::<FILE_ZERO_DATA_INFORMATION>() as u32)
    }

    pub fn allocated(p: &Path) -> Option<u64> {
        let w = wide(p);
        let mut high = 0u32;
        let low = unsafe { GetCompressedFileSizeW(w.as_ptr(), &mut high) };
        if low == INVALID_FILE_SIZE && io::Error::last_os_error().raw_os_error() != Some(0) {
            return None;
        }
        Some(((high as u64) << 32) | low as u64)
    }

    pub fn sync_dir(_dir: &Path) -> io::Result<()> {
        Ok(())
    }

    fn info(p: &Path) -> Option<BY_HANDLE_FILE_INFORMATION> {
        let f = File::open(p).ok()?;
        let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        (unsafe { GetFileInformationByHandle(f.as_raw_handle() as HANDLE, &mut i) } != 0).then_some(i)
    }

    pub fn file_id(p: &Path) -> Option<(u64, u64)> {
        info(p).map(|i| (i.dwVolumeSerialNumber as u64, ((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64))
    }

    pub fn link_count(p: &Path) -> Option<u64> {
        info(p).map(|i| i.nNumberOfLinks as u64)
    }

    pub fn rename_durable(from: &Path, to: &Path) -> io::Result<()> {
        let (a, b) = (wide(from), wide(to));
        if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH) } == 0 {
            let first = io::Error::last_os_error();
            // Over a file still open somewhere (with sharing allowed), the
            // standard rename can still replace it (POSIX semantics).
            std::fs::rename(from, to).map_err(|_| first)?;
            if let Ok(f) = std::fs::OpenOptions::new().write(true).open(to) {
                let _ = f.sync_all();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_about_the_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_space(dir.path()).unwrap_or(0) > 0);
        assert!(free_space(&dir.path().join("not/yet/there")).is_some());
        assert!(same_volume(dir.path(), &dir.path().join("new-folder")));
    }

    #[test]
    fn holes_read_as_zeros() {
        let dir = tempfile::tempdir().unwrap();
        if !can_punch(dir.path()) {
            return; // this file system can't (FAT, some CI disks)
        }
        let p = dir.path().join("f");
        std::fs::write(&p, vec![7u8; 4 << 20]).unwrap();
        let f = std::fs::OpenOptions::new().read(true).write(true).open(&p).unwrap();
        prepare_sparse(&f).unwrap();
        punch_hole(&f, 1 << 20, 2 << 20).unwrap();
        drop(f);
        let back = std::fs::read(&p).unwrap();
        assert_eq!(back.len(), 4 << 20);
        assert!(back[..1 << 20].iter().all(|b| *b == 7));
        assert!(back[1 << 20..3 << 20].iter().all(|b| *b == 0));
        assert!(back[3 << 20..].iter().all(|b| *b == 7));
        assert!(allocated(&p).unwrap() < 4 << 20);
    }
}
