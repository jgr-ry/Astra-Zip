//! The self-extractor's whole user interface, in plain Win32 so the stub
//! stays small and needs nothing installed: a question, an optional folder
//! picker, a progress window and a final message.

#![cfg(windows)]

use std::{
    ffi::OsStr,
    os::windows::ffi::OsStrExt,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::{GetStockObject, DEFAULT_GUI_FONT},
    System::{
        Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED},
        LibraryLoader::GetModuleHandleW,
    },
    UI::{
        Controls::{InitCommonControlsEx, ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX, PBM_SETPOS, PBM_SETRANGE32},
        Shell::{SHBrowseForFolderW, SHGetPathFromIDListW, ShellExecuteW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW},
        WindowsAndMessaging::*,
    },
};

pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub enum Choice {
    Here,
    Choose,
    Cancel,
}

pub fn ask(title: &str, text: &str) -> Choice {
    let (t, x) = (wide(title), wide(text));
    match unsafe { MessageBoxW(std::ptr::null_mut(), x.as_ptr(), t.as_ptr(), MB_YESNOCANCEL | MB_ICONQUESTION | MB_SETFOREGROUND) } {
        IDYES => Choice::Here,
        IDNO => Choice::Choose,
        _ => Choice::Cancel,
    }
}

pub fn info(title: &str, text: &str, error: bool) {
    let (t, x) = (wide(title), wide(text));
    let icon = if error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe { MessageBoxW(std::ptr::null_mut(), x.as_ptr(), t.as_ptr(), MB_OK | icon | MB_SETFOREGROUND) };
}

pub fn yes_no(title: &str, text: &str) -> bool {
    let (t, x) = (wide(title), wide(text));
    unsafe { MessageBoxW(std::ptr::null_mut(), x.as_ptr(), t.as_ptr(), MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND) == IDYES }
}

pub fn pick_folder(title: &str) -> Option<PathBuf> {
    unsafe {
        CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let t = wide(title);
        let mut bi: BROWSEINFOW = std::mem::zeroed();
        bi.lpszTitle = t.as_ptr();
        bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let ok = SHGetPathFromIDListW(pidl, buf.as_mut_ptr()) != 0;
        CoTaskMemFree(pidl as _);
        if !ok {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

pub fn open_folder(p: &std::path::Path) {
    let (op, path) = (wide("open"), wide(&p.to_string_lossy()));
    unsafe { ShellExecuteW(std::ptr::null_mut(), op.as_ptr(), path.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
}

/// What the progress window shows; written by the extraction thread.
pub struct Shared {
    pub permille: AtomicU32,
    pub done: AtomicBool,
    pub cancel: AtomicBool,
}

static mut SHARED: Option<Arc<Shared>> = None;
static mut BAR: HWND = std::ptr::null_mut();
const TIMER: usize = 1;
const ID_CANCEL: usize = 100;

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let shared = unsafe { (*std::ptr::addr_of!(SHARED)).clone() };
    match msg {
        WM_TIMER => {
            if let Some(s) = shared {
                unsafe { SendMessageW(BAR, PBM_SETPOS, s.permille.load(Ordering::Relaxed) as usize, 0) };
                if s.done.load(Ordering::Relaxed) {
                    unsafe { DestroyWindow(hwnd) };
                }
            }
            0
        }
        WM_COMMAND if (wp & 0xFFFF) == ID_CANCEL => {
            if let Some(s) = shared {
                s.cancel.store(true, Ordering::Relaxed);
            }
            0
        }
        WM_CLOSE => {
            if let Some(s) = shared {
                s.cancel.store(true, Ordering::Relaxed);
            }
            0
        }
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}

/// Shows the progress window until `shared.done` is set.
pub fn progress(title: &str, text: &str, cancel_label: &str, shared: Arc<Shared>) {
    unsafe {
        *std::ptr::addr_of_mut!(SHARED) = Some(shared);
        let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_PROGRESS_CLASS };
        InitCommonControlsEx(&icc);
        let hinst = GetModuleHandleW(std::ptr::null());
        let class = wide("AstraZipSfx");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.hbrBackground = (windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW + 1) as usize as _;
        wc.hIcon = LoadIconW(hinst, 1 as _);
        RegisterClassW(&wc);
        let (w, h) = (420, 150);
        let x = (GetSystemMetrics(SM_CXSCREEN) - w) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - h) / 2;
        let t = wide(title);
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            t.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE,
            x,
            y,
            w,
            h,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinst,
            std::ptr::null(),
        );
        let font = GetStockObject(DEFAULT_GUI_FONT);
        let label = wide(text);
        let st = wide("STATIC");
        let lbl = CreateWindowExW(0, st.as_ptr(), label.as_ptr(), WS_CHILD | WS_VISIBLE, 16, 14, w - 48, 20, hwnd, std::ptr::null_mut(), hinst, std::ptr::null());
        let pc = wide("msctls_progress32");
        BAR = CreateWindowExW(0, pc.as_ptr(), std::ptr::null(), WS_CHILD | WS_VISIBLE, 16, 40, w - 48, 18, hwnd, std::ptr::null_mut(), hinst, std::ptr::null());
        SendMessageW(BAR, PBM_SETRANGE32, 0, 1000);
        let bc = wide("BUTTON");
        let cancel = wide(cancel_label);
        let btn =
            CreateWindowExW(0, bc.as_ptr(), cancel.as_ptr(), WS_CHILD | WS_VISIBLE | BS_PUSHBUTTON as u32, w - 128, 70, 96, 26, hwnd, ID_CANCEL as _, hinst, std::ptr::null());
        for hw in [lbl, btn] {
            SendMessageW(hw, WM_SETFONT, font as usize, 1);
        }
        SetTimer(hwnd, TIMER, 100, None);
        SetForegroundWindow(hwnd);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
