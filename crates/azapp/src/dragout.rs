//! Dragging files out of an archive to the Explorer or the desktop, the way
//! 7-Zip does it: the Windows drag starts at once, offering files in a fresh
//! temp folder, and they are extracted only when the user drops (with the
//! progress HUD), just before Windows copies them. Extracting first and
//! dragging after fails whenever extraction outlasts the mouse press.
//!
//! A drop on Astra Zip's own window is cancelled: it would add the files back.

#![cfg_attr(not(windows), allow(dead_code))]

use std::path::PathBuf;

/// What the drop target receives: each entry is extracted into its folder,
/// and `files` (one per entry) are the paths Windows is told about.
pub struct Plan {
    /// (archive path, folder it is extracted into)
    pub items: Vec<(String, PathBuf)>,
    pub files: Vec<PathBuf>,
}

/// The temp folders and the paths Windows will be told about. Entries with
/// the same name (`a/readme.txt`, `b/readme.txt`) go in separate folders, so
/// both are offered and the target decides (Explorer asks to replace).
pub fn plan(paths: &[String]) -> Plan {
    plan_in(&crate::extras::temp_area("drag"), paths)
}

fn plan_in(root: &std::path::Path, paths: &[String]) -> Plan {
    let mut items = Vec::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for p in paths {
        let name = p.rsplit('/').next().unwrap_or(p);
        // Windows names ignore case: "readme.txt" and "README.TXT" collide.
        let taken = |f: &PathBuf| files.iter().any(|x| x.to_string_lossy().to_lowercase() == f.to_string_lossy().to_lowercase());
        let mut dir = root.to_path_buf();
        let mut n = 1;
        loop {
            match azcore::paths::safe_join(&dir, name) {
                Ok(Some(path)) if !taken(&path) => {
                    files.push(path);
                    items.push((p.clone(), dir));
                    break;
                }
                Ok(Some(_)) => {
                    n += 1;
                    dir = root.join(n.to_string());
                }
                _ => break,
            }
        }
    }
    Plan { items, files }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_names_get_their_own_folders() {
        let root = std::path::Path::new("/tmp/drag-x");
        let p = plan_in(root, &["a/readme.txt".into(), "b/README.TXT".into(), "c".into(), "d/".into(), "x/readme.txt".into()]);
        // "d/" has no name to offer: skipped.
        assert_eq!(p.files, vec![root.join("readme.txt"), root.join("2").join("README.TXT"), root.join("c"), root.join("3").join("readme.txt")]);
        assert_eq!(p.items[1], ("b/README.TXT".to_string(), root.join("2")));
    }
}

#[cfg(windows)]
pub use win::{run, Dropping};

#[cfg(windows)]
mod win {
    use std::{
        cell::Cell,
        ffi::c_void,
        os::windows::ffi::OsStrExt,
        sync::{
            atomic::{AtomicU8, Ordering},
            Arc,
        },
        time::Duration,
    };

    use windows::{
        core::{implement, Ref, Result, BOOL, HRESULT},
        Win32::{
            Foundation::{
                DATA_S_SAMEFORMATETC, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC, E_NOTIMPL, OLE_E_ADVISENOTSUPPORTED, POINT, SIZE, S_OK,
            },
            Graphics::{
                Gdi::{CreateBitmap, HBITMAP},
                Imaging::{CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand},
            },
            System::{
                Com::{
                    CoCreateInstance, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, CLSCTX_INPROC_SERVER, DATADIR_GET, DVASPECT_CONTENT, FORMATETC,
                    STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
                },
                DataExchange::RegisterClipboardFormatW,
                Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT},
                Ole::{DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE},
                SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
                Threading::GetCurrentProcessId,
            },
            UI::{
                Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE},
                Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHCreateDataObject, SHCreateStdEnumFmtEtc, DROPFILES, SHDRAGIMAGE},
                WindowsAndMessaging::{
                    DispatchMessageW, GetCursorPos, GetWindowThreadProcessId, MsgWaitForMultipleObjects, PeekMessageW, TranslateMessage, WindowFromPoint, MSG, PM_REMOVE,
                    QS_ALLINPUT,
                },
            },
        },
    };

    use super::Plan;

    /// 0 = running, 1 = done, 2 = failed.
    pub type Outcome = Arc<AtomicU8>;

    /// An extraction started at the drop.
    pub struct Dropping {
        pub done: Outcome,
        /// Called while waiting: reports progress (events sent from other
        /// threads wait until the drag ends, so the UI thread sends them).
        pub tick: Box<dyn Fn()>,
        /// Esc pressed while extracting.
        pub cancel: Box<dyn Fn()>,
    }

    /// Runs the drag on the UI thread (it is modal, like every OLE drag).
    /// `extract` is called once, at the drop, and must start the extraction;
    /// the drop completes when its outcome is set.
    pub fn run(plan: Plan, extract: impl Fn() -> Dropping + 'static) -> std::result::Result<bool, String> {
        unsafe {
            let _ = OleInitialize(None);
        }
        let data: IDataObject = Files::new(&plan).map_err(|e| e.to_string())?.into();
        set_drag_image(&data);
        let source: IDropSource = Source { effect: Cell::new(DROPEFFECT_NONE), extract: Box::new(extract), dropped: Cell::new(false) }.into();
        let mut effect = DROPEFFECT::default();
        let r = unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) };
        Ok(r == DRAGDROP_S_DROP)
    }

    #[implement(IDropSource)]
    struct Source {
        /// What the target under the pointer last said it would do.
        effect: Cell<DROPEFFECT>,
        extract: Box<dyn Fn() -> Dropping>,
        dropped: Cell<bool>,
    }

    impl IDropSource_Impl for Source_Impl {
        fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
            if escape.as_bool() {
                return DRAGDROP_S_CANCEL;
            }
            if keys & MK_LBUTTON != MODIFIERKEYS_FLAGS(0) {
                return S_OK;
            }
            // Released: nowhere to drop, or on ourselves → cancel without extracting.
            if self.dropped.get() || self.effect.get() == DROPEFFECT_NONE || over_own_window() {
                return DRAGDROP_S_CANCEL;
            }
            self.dropped.set(true);
            let d = (self.extract)();
            // Keep the window (and its progress HUD) alive while extracting.
            // Esc cancels; the short sleep keeps a repaint storm from
            // spinning the CPU.
            let mut cancelled = false;
            while d.done.load(Ordering::Acquire) == 0 {
                (d.tick)();
                if !cancelled && unsafe { GetAsyncKeyState(VK_ESCAPE.0 as i32) } as u16 & 0x8000 != 0 {
                    (d.cancel)();
                    cancelled = true;
                }
                pump(Duration::from_millis(30));
                std::thread::sleep(Duration::from_millis(15));
            }
            (d.tick)();
            if d.done.load(Ordering::Acquire) == 1 {
                DRAGDROP_S_DROP
            } else {
                DRAGDROP_S_CANCEL
            }
        }

        fn GiveFeedback(&self, effect: DROPEFFECT) -> HRESULT {
            self.effect.set(effect);
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    fn over_own_window() -> bool {
        unsafe {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_err() {
                return false;
            }
            let hwnd = WindowFromPoint(pt);
            if hwnd.is_invalid() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == GetCurrentProcessId()
        }
    }

    fn pump(wait: Duration) {
        unsafe {
            let _ = MsgWaitForMultipleObjects(None, false, wait.as_millis() as u32, QS_ALLINPUT);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    /// CF_HDROP with the future files, "Preferred DropEffect" = copy, and a
    /// shell data object behind for whatever else targets ask (the drag image).
    #[implement(IDataObject)]
    struct Files {
        drop: Vec<u16>,
        effect_format: u16,
        inner: IDataObject,
    }

    impl Files {
        fn new(plan: &Plan) -> Result<Self> {
            let mut drop: Vec<u16> = Vec::new();
            for f in &plan.files {
                drop.extend(f.as_os_str().encode_wide());
                drop.push(0);
            }
            drop.push(0);
            let name: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(std::iter::once(0)).collect();
            let effect_format = unsafe { RegisterClipboardFormatW(windows::core::PCWSTR(name.as_ptr())) } as u16;
            let inner: IDataObject = unsafe { SHCreateDataObject(None, None, None)? };
            Ok(Files { drop, effect_format, inner })
        }

        fn is_hdrop(f: &FORMATETC) -> bool {
            f.cfFormat == CF_HDROP.0 && f.tymed & TYMED_HGLOBAL.0 as u32 != 0 && f.dwAspect == DVASPECT_CONTENT.0
        }

        fn is_effect(&self, f: &FORMATETC) -> bool {
            f.cfFormat == self.effect_format && f.tymed & TYMED_HGLOBAL.0 as u32 != 0
        }
    }

    fn hglobal(bytes: &[u8]) -> Result<STGMEDIUM> {
        unsafe {
            let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())?;
            let p = GlobalLock(h) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
            }
            let _ = GlobalUnlock(h);
            Ok(STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: h }, pUnkForRelease: std::mem::ManuallyDrop::new(None) })
        }
    }

    impl IDataObject_Impl for Files_Impl {
        fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
            let f = unsafe { format.as_ref() }.ok_or(DV_E_FORMATETC)?;
            if Files::is_hdrop(f) {
                let header = DROPFILES { pFiles: std::mem::size_of::<DROPFILES>() as u32, fWide: BOOL(1), ..Default::default() };
                let mut bytes = unsafe { std::slice::from_raw_parts(&header as *const DROPFILES as *const u8, std::mem::size_of::<DROPFILES>()) }.to_vec();
                bytes.extend(self.drop.iter().flat_map(|c| c.to_le_bytes()));
                return hglobal(&bytes);
            }
            if self.is_effect(f) {
                return hglobal(&DROPEFFECT_COPY.0.to_le_bytes());
            }
            unsafe { self.inner.GetData(format) }
        }

        fn GetDataHere(&self, _format: *const FORMATETC, _medium: *mut STGMEDIUM) -> Result<()> {
            Err(DV_E_FORMATETC.into())
        }

        fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
            match unsafe { format.as_ref() } {
                Some(f) if Files::is_hdrop(f) || self.is_effect(f) => S_OK,
                Some(_) => unsafe { self.inner.QueryGetData(format) },
                None => DV_E_FORMATETC,
            }
        }

        fn GetCanonicalFormatEtc(&self, _in: *const FORMATETC, out: *mut FORMATETC) -> HRESULT {
            if let Some(o) = unsafe { out.as_mut() } {
                o.ptd = std::ptr::null_mut();
            }
            DATA_S_SAMEFORMATETC
        }

        fn SetData(&self, format: *const FORMATETC, medium: *const STGMEDIUM, release: BOOL) -> Result<()> {
            // The drag image helper stores its bitmap here.
            unsafe { self.inner.SetData(format, medium, release.as_bool()) }
        }

        fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
            if direction != DATADIR_GET.0 as u32 {
                return Err(E_NOTIMPL.into());
            }
            let formats = [
                FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
                FORMATETC { cfFormat: self.effect_format, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 },
            ];
            unsafe { SHCreateStdEnumFmtEtc(&formats) }
        }

        fn DAdvise(&self, _f: *const FORMATETC, _advf: u32, _sink: Ref<IAdviseSink>) -> Result<u32> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn DUnadvise(&self, _connection: u32) -> Result<()> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
    }

    /// The app icon under the pointer while dragging.
    fn set_drag_image(data: &IDataObject) {
        let Some(bitmap) = icon_bitmap() else { return };
        let image = SHDRAGIMAGE { sizeDragImage: SIZE { cx: 128, cy: 128 }, ptOffset: POINT { x: 64, y: 100 }, hbmpDragImage: bitmap, ..Default::default() };
        unsafe {
            if let Ok(helper) = CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) {
                let _ = helper.InitializeFromBitmap(&image, data);
            }
        }
    }

    fn icon_bitmap() -> Option<HBITMAP> {
        const PNG: &[u8] = include_bytes!("../icons/128x128.png");
        unsafe {
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let stream = factory.CreateStream().ok()?;
            stream.InitializeFromMemory(PNG).ok()?;
            let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
            let frame = decoder.GetFrame(0).ok()?;
            let (mut w, mut h) = (0u32, 0u32);
            frame.GetSize(&mut w, &mut h).ok()?;
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            let source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame).ok()?;
            source.CopyPixels(std::ptr::null(), w * 4, &mut pixels).ok()?;
            let b = CreateBitmap(w as i32, h as i32, 1, 32, Some(pixels.as_ptr() as *const c_void));
            (!b.is_invalid()).then_some(b)
        }
    }
}
