//! Explorer integration on Windows: the right-click menu ("Astra Zip ▸
//! Comprimir…, Extraer aquí…") and "Open with" registrations. Everything
//! lives under HKEY_CURRENT_USER, so no administrator rights are needed and
//! uninstalling removes it all.

use azcore::Format;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellStatus {
    pub supported: bool,
    pub context_menu: bool,
    pub associations: Vec<Format>,
    /// Formats Windows really opens with Astra Zip on double click (a choice
    /// made in Windows' "Open with → Always" wins over our registration).
    pub defaults: Vec<Format>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MakeDefault {
    pub status: ShellStatus,
    /// Windows' Settings page was opened to confirm the formats it keeps for itself.
    pub opened_settings: bool,
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Extensions per format we register ("Open with" + our icon).
pub fn extensions(f: Format) -> &'static [&'static str] {
    match f {
        Format::Zip => &["zip", "zipx"],
        Format::SevenZ => &["7z"],
        Format::Rar => &["rar"],
        Format::Tar => &["tar"],
        Format::TarGz | Format::Gz => &["gz", "tgz"],
        Format::TarXz | Format::Xz => &["xz", "txz"],
        Format::TarBz2 | Format::Bz2 => &["bz2", "tbz2", "tbz", "bz"],
        Format::TarZst | Format::Zst => &["zst", "tzst"],
        Format::Iso => &["iso"],
        Format::Cab => &["cab"],
        Format::Arj => &["arj"],
        Format::Lzh => &["lzh", "lha"],
        Format::TarZ | Format::Z => &["z", "taz"],
        Format::TarLz | Format::Lz => &["lz", "tlz"],
        Format::Uue => &["uue", "uu", "xxe"],
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Split pieces get our icon and "Open with" whenever any format is associated.
pub fn extra_extensions(any_association: bool) -> &'static [&'static str] {
    if any_association {
        &["001"]
    } else {
        &[]
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
pub const REGISTERABLE: [Format; 15] = [
    Format::Zip,
    Format::SevenZ,
    Format::Rar,
    Format::Tar,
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
    Format::Uue,
];

#[cfg_attr(not(windows), allow(dead_code))]
/// What "Make default" takes over: every archive format except disc images,
/// which Windows mounts on double click (they can still be ticked one by one).
pub const DEFAULT_SET: [Format; 14] = [
    Format::Zip,
    Format::SevenZ,
    Format::Rar,
    Format::Tar,
    Format::Gz,
    Format::Xz,
    Format::Bz2,
    Format::Zst,
    Format::Cab,
    Format::Arj,
    Format::Lzh,
    Format::Z,
    Format::Lz,
    Format::Uue,
];

/// "TAR.GZ" and "GZ" share their extensions (and so on): one registration for both.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn registered_as(f: Format) -> Format {
    match f {
        Format::TarGz => Format::Gz,
        Format::TarXz => Format::Xz,
        Format::TarBz2 => Format::Bz2,
        Format::TarZst => Format::Zst,
        Format::TarZ => Format::Z,
        Format::TarLz => Format::Lz,
        other => other,
    }
}

/// The other way round: the formats the UI shows for one registration.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn shown_as(f: Format) -> &'static [Format] {
    match f {
        Format::Gz => &[Format::Gz, Format::TarGz],
        Format::Xz => &[Format::Xz, Format::TarXz],
        Format::Bz2 => &[Format::Bz2, Format::TarBz2],
        Format::Zst => &[Format::Zst, Format::TarZst],
        Format::Z => &[Format::Z, Format::TarZ],
        Format::Lz => &[Format::Lz, Format::TarLz],
        Format::Zip => &[Format::Zip],
        Format::SevenZ => &[Format::SevenZ],
        Format::Rar => &[Format::Rar],
        Format::Tar => &[Format::Tar],
        Format::Iso => &[Format::Iso],
        Format::Cab => &[Format::Cab],
        Format::Arj => &[Format::Arj],
        Format::Lzh => &[Format::Lzh],
        Format::Uue => &[Format::Uue],
        _ => &[],
    }
}

#[cfg(not(windows))]
pub fn status() -> ShellStatus {
    ShellStatus { supported: false, context_menu: false, associations: Vec::new(), defaults: Vec::new() }
}

#[cfg(not(windows))]
pub fn make_default(_prefs: &crate::settings::Settings) -> Result<MakeDefault, String> {
    Ok(MakeDefault { status: status(), opened_settings: false })
}

#[cfg(not(windows))]
pub fn set(_context_menu: bool, _associations: &[Format], _prefs: &crate::settings::Settings) -> Result<ShellStatus, String> {
    Ok(status())
}

#[cfg(not(windows))]
pub fn unregister_all() {}

#[cfg(not(windows))]
pub fn migrate_installer_associations() {}

#[cfg(windows)]
pub use win::{make_default, migrate_installer_associations, set, status, unregister_all};

#[cfg(windows)]
mod win {
    use std::path::PathBuf;

    use winreg::{enums::*, RegKey};

    use super::*;
    use crate::{i18n::Catalog, settings::Settings};

    const CLASSES: &str = r"Software\Classes";
    const MENU: &str = "AstraZip";
    /// Our "registered application" (Settings › Apps › Default apps › Astra Zip).
    const APP_NAME: &str = "Astra Zip";
    const CAPABILITIES: &str = r"Software\AstraZip\Capabilities";
    const REGISTERED_APPS: &str = r"Software\RegisteredApplications";
    const FILE_EXTS: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";
    /// azshell.dll's class id (crates/azshell/src/lib.rs, CLSID_STRING).
    const MENU_CLSID: &str = "{5B0F2F6E-8A4C-4B8E-9A77-3A7F2D1C4E91}";

    fn exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("astra-zip.exe"))
    }

    /// The document icon for an extension, installed next to the app
    /// (`fileicons\zip.ico`…); the app icon if it isn't there.
    fn icon_for(ext: &str) -> String {
        let name = match ext {
            "tgz" => "gz",
            "txz" => "xz",
            "tbz2" | "tbz" | "bz" => "bz2",
            "tzst" => "zst",
            "zipx" => "zip",
            "lha" => "lzh",
            "taz" => "z",
            "tlz" => "lz",
            "uu" | "xxe" => "uue",
            e => e,
        };
        let exe = exe();
        let icon = exe.parent().map(|d| d.join("fileicons").join(format!("{name}.ico")));
        match icon {
            Some(p) if p.exists() => format!("\"{}\"", p.display()),
            _ => format!("\"{}\",0", exe.display()),
        }
    }

    fn classes() -> std::io::Result<RegKey> {
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(CLASSES, KEY_ALL_ACCESS)
    }

    fn notify() {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null()) };
    }

    /// A cascading menu: parent key with MUIVerb + SubCommands, verbs under `shell`.
    fn write_menu(root: &RegKey, parent: &str, verbs: &[(&str, String, &str)]) -> std::io::Result<()> {
        let exe = exe();
        let exe_s = exe.to_string_lossy();
        let (menu, _) = root.create_subkey(format!(r"{parent}\shell\{MENU}"))?;
        menu.set_value("MUIVerb", &"Astra Zip")?;
        menu.set_value("Icon", &format!("\"{exe_s}\",0"))?;
        menu.set_value("SubCommands", &"")?;
        menu.set_value("MultiSelectModel", &"Player")?;
        for (i, (key, label, flag)) in verbs.iter().enumerate() {
            let (v, _) = menu.create_subkey(format!(r"shell\{:02}{key}", i + 1))?;
            v.set_value("MUIVerb", &label.as_str())?;
            v.set_value("MultiSelectModel", &"Player")?;
            let (cmd, _) = v.create_subkey("command")?;
            cmd.set_value("", &format!("\"{exe_s}\" {flag} \"%1\""))?;
        }
        Ok(())
    }

    fn compress_verbs(c: &Catalog) -> Vec<(&'static str, String, &'static str)> {
        vec![("compress", c.t("shell.compress", &[]), "--compress"), ("quickzip", c.t("shell.quickZip", &[]), "--compress-to")]
    }

    fn archive_verbs(c: &Catalog) -> Vec<(&'static str, String, &'static str)> {
        vec![
            ("open", c.t("shell.open", &[]), "--open"),
            ("smart", c.t("shell.extractSmart", &[]), "--extract-smart"),
            ("here", c.t("shell.extractHere", &[]), "--extract-here"),
            ("to", c.t("shell.extractTo", &[]), "--extract-to"),
        ]
    }

    pub fn status() -> ShellStatus {
        let Ok(c) = classes() else {
            return ShellStatus { supported: true, context_menu: false, associations: Vec::new(), defaults: Vec::new() };
        };
        let context_menu = c.open_subkey(format!(r"*\shell\{MENU}")).is_ok() || c.open_subkey(format!(r"*\shellex\ContextMenuHandlers\{MENU}")).is_ok();
        let registered: Vec<Format> = REGISTERABLE.iter().copied().filter(|f| c.open_subkey(format!("AstraZip.{}", extensions(*f)[0])).is_ok()).collect();
        let defaults: Vec<Format> = registered.iter().copied().filter(|f| is_default(extensions(*f)[0])).flat_map(|f| shown_as(f).iter().copied()).collect();
        let associations = registered.iter().flat_map(|f| shown_as(*f).iter().copied()).collect();
        ShellStatus { supported: true, context_menu, associations, defaults }
    }

    /// Whether a double click on `.ext` opens Astra Zip: the user's own choice
    /// (UserChoice) if there is one, otherwise the merged class registration.
    fn is_default(ext: &str) -> bool {
        let ours = format!("AstraZip.{ext}");
        let user = RegKey::predef(HKEY_CURRENT_USER);
        if let Ok(choice) = user.open_subkey(format!(r"{FILE_EXTS}\.{ext}\UserChoice")) {
            let progid: String = choice.get_value("ProgId").unwrap_or_default();
            return progid.eq_ignore_ascii_case(&ours) || progid.eq_ignore_ascii_case(r"Applications\astra-zip.exe");
        }
        let root = RegKey::predef(HKEY_CLASSES_ROOT);
        root.open_subkey(format!(".{ext}")).and_then(|k| k.get_value::<String, _>("")).is_ok_and(|p| p.eq_ignore_ascii_case(&ours))
    }

    /// Ticks every archive format, registers Astra Zip as a "registered
    /// application" and, for the formats Windows still keeps (a choice made
    /// with "Always use this app" can only be changed by the user), opens
    /// Settings › Default apps › Astra Zip, where one click confirms them.
    pub fn make_default(prefs: &Settings) -> Result<MakeDefault, String> {
        let now = status();
        let mut wanted: Vec<Format> = now.associations.clone();
        wanted.extend(DEFAULT_SET);
        let status = set(now.context_menu, &wanted, prefs)?;
        let missing = DEFAULT_SET.iter().any(|f| !status.defaults.contains(f));
        let opened_settings = missing && open_default_apps();
        Ok(MakeDefault { status, opened_settings })
    }

    fn open_default_apps() -> bool {
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
        // Windows 11 opens Astra Zip's own page; Windows 10 ignores the parameter
        // and shows the default apps list.
        let uri = wide("ms-settings:defaultapps?registeredAppUser=Astra%20Zip");
        let verb = wide("open");
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), uri.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
        r as isize > 32
    }

    /// Settings › Default apps lists programs found under RegisteredApplications,
    /// with the extensions their Capabilities say they open.
    fn register_capabilities(exts: &[&str], exe_s: &str, cat: &Catalog) -> std::io::Result<()> {
        let user = RegKey::predef(HKEY_CURRENT_USER);
        if exts.is_empty() {
            if let Ok(r) = user.open_subkey_with_flags(REGISTERED_APPS, KEY_ALL_ACCESS) {
                let _ = r.delete_value(APP_NAME);
            }
            let _ = user.delete_subkey_all(r"Software\AstraZip\Capabilities");
            let _ = user.delete_subkey_all(format!(r"{CLASSES}\Applications\astra-zip.exe"));
            return Ok(());
        }
        let _ = user.delete_subkey_all(CAPABILITIES);
        let (cap, _) = user.create_subkey(CAPABILITIES)?;
        cap.set_value("ApplicationName", &APP_NAME)?;
        cap.set_value("ApplicationDescription", &cat.t("shell.appDescription", &[]))?;
        cap.set_value("ApplicationIcon", &format!("\"{exe_s}\",0"))?;
        let (fa, _) = cap.create_subkey("FileAssociations")?;
        for ext in exts {
            fa.set_value(format!(".{ext}"), &format!("AstraZip.{ext}"))?;
        }
        let (apps, _) = user.create_subkey(REGISTERED_APPS)?;
        apps.set_value(APP_NAME, &CAPABILITIES)?;
        // "Open with" lists the app with its name and the types it handles.
        let (app, _) = user.create_subkey(format!(r"{CLASSES}\Applications\astra-zip.exe"))?;
        app.set_value("FriendlyAppName", &APP_NAME)?;
        let _ = app.delete_subkey_all("SupportedTypes");
        let (types, _) = app.create_subkey("SupportedTypes")?;
        for ext in exts {
            types.set_value(format!(".{ext}"), &"")?;
        }
        let (cmd, _) = app.create_subkey(r"shell\open\command")?;
        cmd.set_value("", &format!("\"{exe_s}\" \"%1\""))?;
        Ok(())
    }

    pub fn set(context_menu: bool, associations: &[Format], prefs: &Settings) -> Result<ShellStatus, String> {
        let cat = Catalog::new(crate::i18n::resolve(&prefs.language));
        let associations: Vec<Format> = associations.iter().map(|f| registered_as(*f)).collect();
        let associations = associations.as_slice();
        let c = classes().map_err(|e| e.to_string())?;
        let exe = exe();
        let exe_s = exe.to_string_lossy().into_owned();

        // Context menu: the WinRAR-style menu (azshell.dll, with the real names and
        // icons) when it is installed next to the app, plain verbs otherwise.
        for parent in ["*", "Directory"] {
            let _ = c.delete_subkey_all(format!(r"{parent}\shell\{MENU}"));
            let _ = c.delete_subkey_all(format!(r"{parent}\shellex\ContextMenuHandlers\{MENU}"));
        }
        let _ = c.delete_subkey_all(format!(r"CLSID\{}", MENU_CLSID));
        for f in REGISTERABLE {
            for ext in extensions(f) {
                let _ = c.delete_subkey_all(format!(r"SystemFileAssociations\.{ext}\shell\{MENU}"));
            }
        }
        write_menu_texts(&cat, prefs.default_format.extension()).map_err(|e| e.to_string())?;
        let dll = exe.parent().map(|d| d.join("azshell.dll")).filter(|d| d.is_file());
        if let (true, Some(dll)) = (context_menu, &dll) {
            register_menu_dll(&c, dll).map_err(|e| e.to_string())?;
        } else if context_menu {
            write_menu(&c, "*", &compress_verbs(&cat)).map_err(|e| e.to_string())?;
            write_menu(&c, "Directory", &compress_verbs(&cat)).map_err(|e| e.to_string())?;
            for f in REGISTERABLE {
                for ext in extensions(f) {
                    let mut verbs = archive_verbs(&cat);
                    verbs.extend(compress_verbs(&cat).into_iter().take(1));
                    write_menu(&c, &format!(r"SystemFileAssociations\.{ext}"), &verbs).map_err(|e| e.to_string())?;
                }
            }
        }

        // "Open with", icons and the default program
        let any = !associations.is_empty();
        for f in REGISTERABLE {
            for ext in extensions(f) {
                associate(&c, ext, associations.contains(&f), &exe_s, &cat).map_err(|e| e.to_string())?;
            }
        }
        for ext in extra_extensions(true) {
            associate(&c, ext, any, &exe_s, &cat).map_err(|e| e.to_string())?;
        }
        let mut exts: Vec<&str> = REGISTERABLE.iter().filter(|f| associations.contains(f)).flat_map(|f| extensions(*f).iter().copied()).collect();
        exts.extend(extra_extensions(any));
        register_capabilities(&exts, &exe_s, &cat).map_err(|e| e.to_string())?;
        notify();
        Ok(status())
    }

    /// The texts azshell.dll shows, in the app's language, and the extension
    /// of "Add to "name.zip"" (the default format).
    fn write_menu_texts(cat: &Catalog, ext: &str) -> std::io::Result<()> {
        let (k, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\AstraZip\Menu")?;
        for (name, key) in [
            ("menu", "shell.menu"),
            ("open", "shell.open"),
            ("extractFiles", "shell.extractFiles"),
            ("extractInto", "shell.extractInto"),
            ("extractHere", "shell.extractHere"),
            ("addArchive", "shell.addArchive"),
            ("addTo", "shell.addTo"),
        ] {
            k.set_value(name, &cat.t(key, &[]))?;
        }
        k.set_value("ext", &ext)?;
        Ok(())
    }

    /// A per-user COM server: Explorer loads it for files ("*") and folders.
    fn register_menu_dll(c: &RegKey, dll: &std::path::Path) -> std::io::Result<()> {
        let clsid = MENU_CLSID;
        let (k, _) = c.create_subkey(format!(r"CLSID\{clsid}"))?;
        k.set_value("", &"Astra Zip menu")?;
        let (server, _) = k.create_subkey("InprocServer32")?;
        server.set_value("", &dll.to_string_lossy().as_ref())?;
        server.set_value("ThreadingModel", &"Apartment")?;
        for parent in ["*", "Directory"] {
            let (h, _) = c.create_subkey(format!(r"{parent}\shellex\ContextMenuHandlers\{MENU}"))?;
            h.set_value("", &clsid)?;
        }
        // Some policies only load approved extensions; HKCU approval is enough for ours.
        let (approved, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved")?;
        approved.set_value(clsid, &"Astra Zip")?;
        Ok(())
    }

    /// Registers (or removes) our ProgID for one extension. When turned on,
    /// Astra Zip becomes the program that opens it, like WinRAR does when you
    /// tick a format; the previous owner is remembered and given back when
    /// it is turned off. (A choice the user made in Windows' own "Open with
    /// → Always" still wins, as Windows intends.)
    fn associate(c: &RegKey, ext: &str, on: bool, exe_s: &str, cat: &Catalog) -> std::io::Result<()> {
        let progid = format!("AstraZip.{ext}");
        if on {
            let (p, _) = c.create_subkey(&progid)?;
            let type_name = if ext == "001" { cat.t("shell.volume", &[]) } else { cat.t("shell.fileType", &[("ext", &ext.to_uppercase())]) };
            p.set_value("", &type_name)?;
            let (icon, _) = p.create_subkey("DefaultIcon")?;
            icon.set_value("", &icon_for(ext))?;
            let (cmd, _) = p.create_subkey(r"shell\open\command")?;
            cmd.set_value("", &format!("\"{exe_s}\" \"%1\""))?;
            let (owp, _) = c.create_subkey(format!(r".{ext}\OpenWithProgids"))?;
            owp.set_value(&progid, &"")?;
            let (e, _) = c.create_subkey(format!(".{ext}"))?;
            let current: String = e.get_value("").unwrap_or_default();
            if current != progid {
                e.set_value("AstraZip.Previous", &current)?;
                e.set_value("", &progid)?;
            }
        } else {
            let _ = c.delete_subkey_all(&progid);
            if let Ok(owp) = c.open_subkey_with_flags(format!(r".{ext}\OpenWithProgids"), KEY_ALL_ACCESS) {
                let _ = owp.delete_value(&progid);
            }
            if let Ok(e) = c.open_subkey_with_flags(format!(".{ext}"), KEY_ALL_ACCESS) {
                let current: String = e.get_value("").unwrap_or_default();
                if current == progid {
                    let previous: String = e.get_value("AstraZip.Previous").unwrap_or_default();
                    let _ = if previous.is_empty() { e.delete_value("") } else { e.set_value("", &previous) };
                }
                let _ = e.delete_value("AstraZip.Previous");
            }
        }
        Ok(())
    }

    pub fn unregister_all() {
        let _ = set(false, &[], &Settings::default());
        let user = RegKey::predef(HKEY_CURRENT_USER);
        let _ = user.delete_subkey_all(r"Software\AstraZip");
        if let Ok(a) = user.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved", KEY_ALL_ACCESS) {
            let _ = a.delete_value(MENU_CLSID);
        }
        // Leave no empty "Open with" lists behind.
        if let Ok(c) = classes() {
            for f in REGISTERABLE {
                for ext in extensions(f).iter().chain(extra_extensions(true)) {
                    let key = format!(r".{ext}\OpenWithProgids");
                    let empty = c.open_subkey(&key).is_ok_and(|k| k.enum_values().next().is_none() && k.enum_keys().next().is_none());
                    if empty {
                        let _ = c.delete_subkey(&key);
                    }
                }
            }
        }
    }

    /// Versions up to 0.2.0 also let the installer associate the formats
    /// (classes such as "Archivo ZIP", with "<class>_backup" values). The two
    /// registrations fought: unticked formats came back on every update, and
    /// uninstalling could leave .zip pointing at a class that no longer
    /// existed. Undo the installer's part; the app's own registration stays.
    pub fn migrate_installer_associations() {
        const OLD: [(&str, &str); 13] = [
            ("zip", "Archivo ZIP"),
            ("7z", "Archivo 7-Zip"),
            ("rar", "Archivo RAR"),
            ("tar", "Archivo TAR"),
            ("gz", "Archivo GZip"),
            ("tgz", "Archivo GZip"),
            ("xz", "Archivo XZ"),
            ("txz", "Archivo XZ"),
            ("bz2", "Archivo BZip2"),
            ("tbz2", "Archivo BZip2"),
            ("zst", "Archivo Zstandard"),
            ("tzst", "Archivo Zstandard"),
            ("001", "Volumen de archivo dividido"),
        ];
        let Ok(c) = classes() else { return };
        let mut touched = false;
        for (ext, class) in OLD {
            let Ok(e) = c.open_subkey_with_flags(format!(".{ext}"), KEY_ALL_ACCESS) else { continue };
            let backup_name = format!("{class}_backup");
            let backup: Option<String> = e.get_value(&backup_name).ok();
            // What .ext meant before any Astra Zip install (never one of ours).
            let original = backup.filter(|b| !b.is_empty() && !b.starts_with("AstraZip.") && !b.starts_with("Archivo ") && !b.starts_with("Volumen de"));
            let current: String = e.get_value("").unwrap_or_default();
            if current == class {
                touched = true;
                let _ = match &original {
                    Some(o) => e.set_value("", o),
                    None => e.delete_value(""),
                };
            }
            let previous: String = e.get_value("AstraZip.Previous").unwrap_or_default();
            if previous == class {
                let _ = match &original {
                    Some(o) => e.set_value("AstraZip.Previous", o),
                    None => e.set_value("AstraZip.Previous", &""),
                };
            }
            if e.delete_value(&backup_name).is_ok() {
                touched = true;
            }
        }
        for (_, class) in OLD {
            if c.delete_subkey_all(class).is_ok() {
                touched = true;
            }
        }
        if touched {
            notify();
        }
    }
}
