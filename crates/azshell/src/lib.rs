//! Astra Zip's Explorer context menu, as WinRAR's: a cascading "Astra Zip"
//! menu with icons, "Extract to "Photos\"" showing the real folder name and
//! "Add to "Photos.zip"" the real archive name. A classic shell extension
//! (IContextMenu) registered per user by the app, so it needs no admin rights.
//!
//! Windows 11 shows it under "Show more options" (its compact menu only takes
//! packaged apps); the app also keeps its plain registry verbs as a fallback
//! when this DLL is missing.

pub mod names;

#[cfg(windows)]
mod com;

#[cfg(windows)]
pub use com::CLSID_ASTRA_MENU;

/// The menu's class id as the registry writes it.
pub const CLSID_STRING: &str = "{5B0F2F6E-8A4C-4B8E-9A77-3A7F2D1C4E91}";

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn clsid_string_matches() {
        assert_eq!(format!("{{{:?}}}", super::CLSID_ASTRA_MENU).to_uppercase(), super::CLSID_STRING);
    }
}
