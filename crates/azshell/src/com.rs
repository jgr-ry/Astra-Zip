//! The COM objects Explorer loads: a class factory and the context menu
//! (IShellExtInit + IContextMenu). Explorer calls these on its own threads,
//! so nothing here may panic or block: every failure just means "no menu".

use std::{
    cell::RefCell,
    ffi::{c_void, OsString},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicIsize, AtomicU32, Ordering},
};

use windows::{
    core::{implement, IUnknown, Interface, Ref, Result, BOOL, GUID, HRESULT, PCWSTR, PSTR, PWSTR},
    Win32::{
        Foundation::{CloseHandle, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_INVALIDARG, E_NOTIMPL, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK},
        Graphics::Gdi::{CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HGDIOBJ},
        System::{
            Com::{IClassFactory, IClassFactory_Impl, IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            LibraryLoader::{DisableThreadLibraryCalls, GetModuleFileNameW},
            Ole::{ReleaseStgMedium, CF_HDROP},
            Registry::{RegGetValueW, HKEY, HKEY_CURRENT_USER, RRF_RT_REG_SZ},
            SystemServices::DLL_PROCESS_ATTACH,
            Threading::{CreateProcessW, PROCESS_CREATION_FLAGS, PROCESS_INFORMATION, STARTUPINFOW},
        },
        UI::{
            Shell::{
                Common::ITEMIDLIST, DragQueryFileW, IContextMenu, IContextMenu_Impl, IShellExtInit, IShellExtInit_Impl, CMF_DEFAULTONLY, CMINVOKECOMMANDINFO, GCS_VALIDATEW,
                GCS_VERBW, HDROP,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, DestroyMenu, GetSystemMetrics, InsertMenuItemW, HMENU, MENUITEMINFOW, MFT_STRING, MIIM_BITMAP, MIIM_FTYPE, MIIM_ID, MIIM_STRING, MIIM_SUBMENU,
                SM_CXSMICON,
            },
        },
    },
};

use crate::names::{self, Kind};

/// {5B0F2F6E-8A4C-4B8E-9A77-3A7F2D1C4E91}; the app registers the same one.
pub const CLSID_ASTRA_MENU: GUID = GUID::from_u128(0x5b0f2f6e_8a4c_4b8e_9a77_3a7f2d1c4e91);

static MODULE: AtomicIsize = AtomicIsize::new(0);
static OBJECTS: AtomicU32 = AtomicU32::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);

mod icons {
    include!(concat!(env!("OUT_DIR"), "/icons.rs"));
}

#[no_mangle]
pub extern "system" fn DllMain(module: HINSTANCE, reason: u32, _reserved: *mut c_void) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        MODULE.store(module.0 as isize, Ordering::Relaxed);
        unsafe {
            let _ = DisableThreadLibraryCalls(HMODULE(module.0));
        }
    }
    BOOL(1)
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::Acquire) == 0 && LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

/// # Safety
/// Called by COM with valid pointers (checked for null anyway).
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || iid.is_null() {
        return E_POINTER;
    }
    unsafe { *out = std::ptr::null_mut() };
    if clsid.is_null() || unsafe { *clsid } != CLSID_ASTRA_MENU {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = Factory.into();
    unsafe { factory.query(iid, out) }
}

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *out = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let menu: IUnknown = Menu::new().into();
        unsafe { menu.query(iid, out).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::AcqRel);
        } else {
            LOCKS.fetch_sub(1, Ordering::AcqRel);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Command {
    Open,
    ExtractFiles,
    ExtractFolder,
    ExtractHere,
    Add,
    AddTo,
}

impl Command {
    fn flag(self) -> &'static str {
        match self {
            Command::Open => "--open",
            Command::ExtractFiles => "--extract-to",
            Command::ExtractFolder => "--extract-folder",
            Command::ExtractHere => "--extract-here",
            Command::Add => "--compress",
            Command::AddTo => "--compress-to",
        }
    }

    /// Language-independent verb names (GCS_VERB), for scripts and accessibility tools.
    fn verb(self) -> &'static str {
        match self {
            Command::Open => "AstraZip.Open",
            Command::ExtractFiles => "AstraZip.ExtractFiles",
            Command::ExtractFolder => "AstraZip.ExtractFolder",
            Command::ExtractHere => "AstraZip.ExtractHere",
            Command::Add => "AstraZip.Add",
            Command::AddTo => "AstraZip.AddTo",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Picture {
    App,
    Extract,
    Add,
}

#[derive(Default)]
struct State {
    paths: Vec<PathBuf>,
    commands: Vec<Command>,
    /// Bitmaps given to the menu; they must live as long as the menu does.
    bitmaps: Vec<(Picture, HBITMAP)>,
}

#[implement(IShellExtInit, IContextMenu)]
struct Menu {
    state: RefCell<State>,
}

impl Menu {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::AcqRel);
        Menu { state: RefCell::new(State::default()) }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        for (_, b) in self.state.get_mut().bitmaps.drain(..) {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(b.0));
            }
        }
        OBJECTS.fetch_sub(1, Ordering::AcqRel);
    }
}

impl IShellExtInit_Impl for Menu_Impl {
    fn Initialize(&self, _folder: *const ITEMIDLIST, data: Ref<IDataObject>, _key: HKEY) -> Result<()> {
        // No data object: the folder background menu, which we don't extend.
        let data = data.ok()?;
        let format = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut medium = unsafe { data.GetData(&format)? };
        let drop = HDROP(unsafe { medium.u.hGlobal.0 });
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        let mut paths = Vec::with_capacity(count.min(4096) as usize);
        for i in 0..count {
            let len = unsafe { DragQueryFileW(drop, i, None) } as usize;
            let mut buf = vec![0u16; len + 1];
            let got = unsafe { DragQueryFileW(drop, i, Some(&mut buf)) } as usize;
            if got > 0 {
                paths.push(PathBuf::from(OsString::from_wide(&buf[..got.min(len)])));
            }
        }
        unsafe { ReleaseStgMedium(&mut medium) };
        self.state.borrow_mut().paths = paths;
        Ok(())
    }
}

impl IContextMenu_Impl for Menu_Impl {
    fn QueryContextMenu(&self, menu: HMENU, index: u32, first: u32, last: u32, flags: u32) -> HRESULT {
        // A double click only asks for the default verb: not ours.
        if flags & CMF_DEFAULTONLY != 0 {
            return HRESULT(0);
        }
        let Ok(mut st) = self.state.try_borrow_mut() else { return HRESULT(0) };
        st.commands.clear();
        if st.paths.is_empty() {
            return HRESULT(0);
        }
        let texts = Texts::load();
        let items = items(&st.paths, &texts);
        // Ids first..first+n for the items and one for the submenu itself.
        if items.is_empty() || first as u64 + items.len() as u64 > last as u64 {
            return HRESULT(0);
        }
        let size = icon_size();
        let Ok(sub) = (unsafe { CreatePopupMenu() }) else { return HRESULT(0) };
        for (i, (cmd, text, picture)) in items.iter().enumerate() {
            let bitmap = st.bitmap(*picture, size);
            let mut w = wide(text);
            let mii = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_STRING | MIIM_ID | MIIM_FTYPE | MIIM_BITMAP,
                fType: MFT_STRING,
                wID: first + i as u32,
                dwTypeData: PWSTR(w.as_mut_ptr()),
                hbmpItem: bitmap,
                ..Default::default()
            };
            if unsafe { InsertMenuItemW(sub, i as u32, true, &mii) }.is_err() {
                unsafe {
                    let _ = DestroyMenu(sub);
                }
                return HRESULT(0);
            }
            st.commands.push(*cmd);
        }
        let mut title = wide(&texts.menu);
        let parent = MENUITEMINFOW {
            cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
            fMask: MIIM_SUBMENU | MIIM_STRING | MIIM_ID | MIIM_FTYPE | MIIM_BITMAP,
            fType: MFT_STRING,
            wID: first + items.len() as u32,
            hSubMenu: sub,
            dwTypeData: PWSTR(title.as_mut_ptr()),
            hbmpItem: st.bitmap(Picture::App, size),
            ..Default::default()
        };
        if unsafe { InsertMenuItemW(menu, index, true, &parent) }.is_err() {
            unsafe {
                let _ = DestroyMenu(sub);
            }
            st.commands.clear();
            return HRESULT(0);
        }
        // MAKE_HRESULT(SEVERITY_SUCCESS, 0, ids used).
        HRESULT(items.len() as i32 + 1)
    }

    fn InvokeCommand(&self, info: *const CMINVOKECOMMANDINFO) -> Result<()> {
        let info = unsafe { info.as_ref() }.ok_or(E_INVALIDARG)?;
        let verb = info.lpVerb.0 as usize;
        // A string verb (HIWORD set) isn't one of our ids.
        if verb >> 16 != 0 {
            return Err(E_INVALIDARG.into());
        }
        let st = self.state.try_borrow().map_err(|_| E_FAIL)?;
        let cmd = *st.commands.get(verb).ok_or(E_INVALIDARG)?;
        launch(cmd, &st.paths)
    }

    fn GetCommandString(&self, id: usize, kind: u32, _reserved: *const u32, name: PSTR, max: u32) -> Result<()> {
        let st = self.state.try_borrow().map_err(|_| E_FAIL)?;
        let cmd = *st.commands.get(id).ok_or(E_INVALIDARG)?;
        match kind {
            GCS_VERBW => {
                if name.0.is_null() || max == 0 {
                    return Err(E_INVALIDARG.into());
                }
                let w: Vec<u16> = cmd.verb().encode_utf16().take(max as usize - 1).chain(std::iter::once(0)).collect();
                unsafe { std::ptr::copy_nonoverlapping(w.as_ptr(), name.0 as *mut u16, w.len()) };
                Ok(())
            }
            GCS_VALIDATEW => Ok(()),
            _ => Err(E_NOTIMPL.into()),
        }
    }
}

impl State {
    fn bitmap(&mut self, picture: Picture, size: u32) -> HBITMAP {
        if let Some((_, b)) = self.bitmaps.iter().find(|(p, _)| *p == picture) {
            return *b;
        }
        let b = make_bitmap(pixels(picture, size), size).unwrap_or_default();
        if !b.is_invalid() {
            self.bitmaps.push((picture, b));
        }
        b
    }
}

/// What the menu holds for this selection, WinRAR's way: open and extract
/// for archives, add for anything else.
fn items(paths: &[PathBuf], t: &Texts) -> Vec<(Command, String, Picture)> {
    let refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let is_dir = |p: &Path| p.is_dir();
    match names::kind(&refs, is_dir) {
        Kind::Archives => {
            let mut v = Vec::new();
            if refs.len() == 1 {
                v.push((Command::Open, t.open.clone(), Picture::App));
            }
            let folder = match refs.as_slice() {
                [one] => names::archive_stem(&one.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                _ => "*".into(),
            };
            v.push((Command::ExtractFiles, t.extract_files.clone(), Picture::Extract));
            v.push((Command::ExtractFolder, t.extract_into.replace("{name}", &folder), Picture::Extract));
            v.push((Command::ExtractHere, t.extract_here.clone(), Picture::Extract));
            v
        }
        Kind::Files => {
            let name = names::add_name(&refs, is_dir, &t.ext);
            vec![(Command::Add, t.add_archive.clone(), Picture::Add), (Command::AddTo, t.add_to.replace("{name}", &name), Picture::Add)]
        }
    }
}

/// Starts Astra Zip with the selection. Very long selections are split over
/// several launches; the running app merges them into one job.
fn launch(cmd: Command, paths: &[PathBuf]) -> Result<()> {
    let exe = module_dir().ok_or(E_FAIL)?.join("astra-zip.exe");
    if !exe.is_file() {
        return Err(E_FAIL.into());
    }
    let head = format!("\"{}\" {}", exe.display(), cmd.flag());
    let mut line = head.clone();
    let mut pending = 0;
    for p in paths {
        let arg = format!(" \"{}\"", p.display());
        if pending > 0 && line.len() + arg.len() > 30_000 {
            spawn(&line)?;
            line = head.clone();
            pending = 0;
        }
        line.push_str(&arg);
        pending += 1;
    }
    if pending > 0 {
        spawn(&line)?;
    }
    Ok(())
}

fn spawn(command_line: &str) -> Result<()> {
    let mut line = wide(command_line);
    let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut pi = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(PCWSTR::null(), Some(PWSTR(line.as_mut_ptr())), None, None, false, PROCESS_CREATION_FLAGS(0), None, PCWSTR::null(), &si, &mut pi)?;
        let _ = CloseHandle(pi.hThread);
        let _ = CloseHandle(pi.hProcess);
    }
    Ok(())
}

fn module_dir() -> Option<PathBuf> {
    let module = HMODULE(MODULE.load(Ordering::Relaxed) as *mut c_void);
    let mut buf = vec![0u16; 32_768];
    let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    PathBuf::from(OsString::from_wide(&buf[..n])).parent().map(Path::to_path_buf)
}

/// Menu texts in the app's language, written by the app to
/// HKCU\Software\AstraZip\Menu whenever the menu or the language changes.
struct Texts {
    menu: String,
    open: String,
    extract_files: String,
    extract_into: String,
    extract_here: String,
    add_archive: String,
    add_to: String,
    ext: String,
}

impl Texts {
    fn load() -> Texts {
        let get = |name: &str, fallback: &str| read_menu_value(name).filter(|s| !s.is_empty()).unwrap_or_else(|| fallback.to_string());
        Texts {
            menu: get("menu", "Astra Zip"),
            open: get("open", "Open with Astra Zip"),
            extract_files: get("extractFiles", "Extract files…"),
            extract_into: get("extractInto", "Extract to \"{name}\\\""),
            extract_here: get("extractHere", "Extract here"),
            add_archive: get("addArchive", "Add to archive…"),
            add_to: get("addTo", "Add to \"{name}\""),
            ext: get("ext", "zip"),
        }
    }
}

fn read_menu_value(name: &str) -> Option<String> {
    let key = wide(r"Software\AstraZip\Menu");
    let value = wide(name);
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr()), PCWSTR(value.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut c_void), Some(&mut bytes)) };
    if r.is_err() {
        return None;
    }
    let len = (bytes as usize / 2).min(buf.len());
    let s = &buf[..len];
    let end = s.iter().position(|c| *c == 0).unwrap_or(s.len());
    Some(String::from_utf16_lossy(&s[..end]))
}

/// Small-icon size for the current scaling (16 at 100 %, 20 at 125 %, 24 at 150 %, 32 at 200 %).
fn icon_size() -> u32 {
    let m = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as u32;
    [32, 24, 20, 16].into_iter().find(|s| *s <= m).unwrap_or(16)
}

fn pixels(picture: Picture, size: u32) -> &'static [u8] {
    use icons::*;
    match (picture, size) {
        (Picture::App, 32) => APP_32,
        (Picture::App, 24) => APP_24,
        (Picture::App, 20) => APP_20,
        (Picture::App, _) => APP_16,
        (Picture::Extract, 32) => EXTRACT_32,
        (Picture::Extract, 24) => EXTRACT_24,
        (Picture::Extract, 20) => EXTRACT_20,
        (Picture::Extract, _) => EXTRACT_16,
        (Picture::Add, 32) => ADD_32,
        (Picture::Add, 24) => ADD_24,
        (Picture::Add, 20) => ADD_20,
        (Picture::Add, _) => ADD_16,
    }
}

/// A 32-bit top-down DIB with premultiplied alpha: what menus draw with transparency.
fn make_bitmap(bgra: &[u8], size: u32) -> Option<HBITMAP> {
    let bytes = (size * size * 4) as usize;
    if bgra.len() != bytes {
        return None;
    }
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size as i32,
            biHeight: -(size as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut c_void = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) }.ok()?;
    if bits.is_null() {
        unsafe {
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
        }
        return None;
    }
    unsafe { std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, bytes) };
    Some(bitmap)
}

fn wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}
