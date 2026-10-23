//! Showing a folder after extracting without piling up Explorer windows: if
//! one already shows it, that window comes to the front; if one shows the
//! folder it is in, that window selects it; only otherwise does a new window
//! open. (Opening a folder always opens a new window or tab.)

use std::path::Path;

#[cfg(windows)]
pub fn show(path: &Path) -> bool {
    win::show(path)
}

#[cfg(not(windows))]
pub fn show(_path: &Path) -> bool {
    false
}

#[cfg(windows)]
mod win {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Path, PathBuf},
    };

    use windows::{
        core::{Interface, PCWSTR},
        Win32::{
            Foundation::HWND,
            System::{
                Com::{CoCreateInstance, CoInitializeEx, CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED},
                Variant::VARIANT,
            },
            UI::{
                Shell::{ILCreateFromPathW, ILFree, IShellWindows, IWebBrowserApp, PathCreateFromUrlW, SHOpenFolderAndSelectItems, ShellWindows},
                WindowsAndMessaging::{IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE},
            },
        },
    };

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    fn same(a: &Path, b: &Path) -> bool {
        let n = |p: &Path| p.to_string_lossy().trim_end_matches(['\\', '/']).to_lowercase();
        n(a) == n(b)
    }

    /// The folders the open Explorer windows show, with their windows.
    fn open_windows() -> Vec<(PathBuf, HWND)> {
        let mut out = Vec::new();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let Ok(windows) = CoCreateInstance::<_, IShellWindows>(&ShellWindows, None, CLSCTX_LOCAL_SERVER) else { return out };
            let count = windows.Count().unwrap_or(0);
            for i in 0..count {
                let Ok(item) = windows.Item(&VARIANT::from(i)) else { continue };
                let Ok(browser) = item.cast::<IWebBrowserApp>() else { continue };
                let Ok(url) = browser.LocationURL() else { continue };
                if url.is_empty() {
                    continue;
                }
                // "file:///C:/Users/…" → "C:\Users\…"
                let url: Vec<u16> = url.to_string().encode_utf16().chain(std::iter::once(0)).collect();
                let mut buf = vec![0u16; 32_768];
                let mut len = buf.len() as u32;
                if PathCreateFromUrlW(PCWSTR(url.as_ptr()), windows::core::PWSTR(buf.as_mut_ptr()), &mut len, 0).is_err() {
                    continue;
                }
                let end = buf.iter().position(|c| *c == 0).unwrap_or(0);
                let folder = PathBuf::from(String::from_utf16_lossy(&buf[..end]));
                let hwnd = browser.HWND().map(|h| HWND(h.0 as *mut _)).unwrap_or_default();
                out.push((folder, hwnd));
            }
        }
        out
    }

    pub fn show(path: &Path) -> bool {
        // Windows paths as Explorer shows them (no \\?\ prefix).
        let path = PathBuf::from(path.to_string_lossy().trim_start_matches(r"\\?\").to_string());
        let windows = open_windows();
        if let Some((_, hwnd)) = windows.iter().find(|(f, _)| same(f, &path)) {
            unsafe {
                if IsIconic(*hwnd).as_bool() {
                    let _ = ShowWindow(*hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(*hwnd);
            }
            return true;
        }
        let parent_open = path.parent().is_some_and(|parent| windows.iter().any(|(f, _)| same(f, parent)));
        if parent_open {
            // Explorer reuses the window that shows the parent and selects the item.
            unsafe {
                let w = wide(&path);
                let pidl = ILCreateFromPathW(PCWSTR(w.as_ptr()));
                if !pidl.is_null() {
                    let ok = SHOpenFolderAndSelectItems(pidl, None, 0).is_ok();
                    ILFree(Some(pidl));
                    if ok {
                        if let Some((_, hwnd)) = windows.iter().find(|(f, _)| path.parent().is_some_and(|p| same(f, p))) {
                            let _ = SetForegroundWindow(*hwnd);
                        }
                        return true;
                    }
                }
            }
        }
        false
    }
}
