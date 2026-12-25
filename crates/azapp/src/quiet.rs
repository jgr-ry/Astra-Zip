//! Whether now is a good moment for the app to update by itself: nobody is
//! using the PC, nothing is full screen, and no camera or microphone is in use
//! (a call, a recording). The same rule ASTRA follows.
//!
//! This file is the same in JG Reboots, Astra Zip and Astra Video Editor.

use std::time::Duration;

/// Nobody has touched the keyboard or the mouse for this long.
const QUIET_FOR: Duration = Duration::from_secs(5 * 60);

/// Whether the PC is quiet now. The cheap questions first.
pub fn now() -> bool {
    let away = imp::idle();
    is_quiet(away, false, false) && is_quiet(away, imp::fullscreen(), false) && is_quiet(away, false, imp::camera_or_mic())
}

/// The rule itself. Where the system does not say how long the PC has been
/// idle, never by itself.
fn is_quiet(away: Option<Duration>, fullscreen: bool, camera_or_mic: bool) -> bool {
    away.is_some_and(|a| a >= QUIET_FOR) && !fullscreen && !camera_or_mic
}

/// Whether what Windows notes for a program (`LastUsedTimeStart` and
/// `LastUsedTimeStop`) says it is using the device now.
fn using(start: Option<u64>, stop: Option<u64>) -> bool {
    start.is_some_and(|s| s > 0) && stop.unwrap_or(0) == 0
}

/// ASTRA listens for its wake word all day: that is not a call.
fn listens_all_day(program: &str) -> bool {
    program.rsplit(['#', '\\']).next().is_some_and(|file| file.eq_ignore_ascii_case("astra.exe"))
}

#[cfg(windows)]
mod imp {
    use std::{path::Path, time::Duration};

    use windows_sys::Win32::{
        System::SystemInformation::GetTickCount,
        UI::{
            Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
            Shell::{SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN},
        },
    };
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};

    const STORE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";

    pub fn idle() -> Option<Duration> {
        let mut info = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        // SAFETY: a plain query into a struct that says its own size.
        if unsafe { GetLastInputInfo(&mut info) } == 0 {
            return None;
        }
        // SAFETY: a plain query. Both counts wrap every 49.7 days together.
        let now = unsafe { GetTickCount() };
        Some(Duration::from_millis(u64::from(now.wrapping_sub(info.dwTime))))
    }

    /// A game, a film or a presentation. Not knowing counts as yes.
    pub fn fullscreen() -> bool {
        let mut state = 0;
        // SAFETY: a plain query into an integer of ours.
        let asked = unsafe { SHQueryUserNotificationState(&mut state) };
        asked != 0 || matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
    }

    /// From what Windows records for its own privacy indicator.
    pub fn camera_or_mic() -> bool {
        let Ok(store) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(STORE) else { return false };
        ["webcam", "microphone"].iter().any(|device| {
            let Ok(device) = store.open_subkey(device) else { return false };
            let desktop = device.open_subkey("NonPackaged");
            in_use(&device, |_| true) || desktop.is_ok_and(|d| in_use(&d, |name| !super::listens_all_day(name) && Path::new(&name.replace('#', "\\")).exists()))
        })
    }

    /// Any program under `key` that counts and is using the device now.
    fn in_use(key: &RegKey, counts: impl Fn(&str) -> bool) -> bool {
        key.enum_keys()
            .flatten()
            .any(|name| key.open_subkey(&name).is_ok_and(|k| super::using(k.get_value("LastUsedTimeStart").ok(), k.get_value("LastUsedTimeStop").ok())) && counts(&name))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn idle() -> Option<std::time::Duration> {
        None
    }
    pub fn fullscreen() -> bool {
        false
    }
    pub fn camera_or_mic() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_when_nobody_would_notice() {
        let away = Some(Duration::from_secs(6 * 60));
        assert!(is_quiet(away, false, false));
        assert!(!is_quiet(Some(Duration::from_secs(30)), false, false));
        assert!(!is_quiet(None, false, false));
        assert!(!is_quiet(away, true, false));
        assert!(!is_quiet(away, false, true));
    }

    #[test]
    fn who_is_using_the_camera_or_the_microphone() {
        assert!(using(Some(5), Some(0)));
        // The first time, Windows has not written the stop yet.
        assert!(using(Some(5), None));
        assert!(!using(Some(5), Some(9)));
        assert!(!using(None, Some(0)));
        assert!(!using(Some(0), Some(0)));
        assert!(listens_all_day(r"C:#Users#x#AppData#Local#ASTRA#astra.exe"));
        assert!(!listens_all_day(r"C:#Program Files#Zoom#zoom.exe"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_answers() {
        assert!(imp::idle().is_some());
        let _ = (imp::fullscreen(), imp::camera_or_mic());
    }
}
