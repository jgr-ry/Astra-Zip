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
}

#[cfg_attr(not(windows), allow(dead_code))]
/// Extensions per format we register ("Open with" + our icon).
pub fn extensions(f: Format) -> &'static [&'static str] {
    match f {
        Format::Zip => &["zip"],
        Format::SevenZ => &["7z"],
        Format::Rar => &["rar"],
        Format::Tar => &["tar"],
        Format::TarGz | Format::Gz => &["gz", "tgz"],
        Format::TarXz | Format::Xz => &["xz", "txz"],
        Format::TarBz2 | Format::Bz2 => &["bz2", "tbz2"],
        Format::TarZst | Format::Zst => &["zst", "tzst"],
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
pub const REGISTERABLE: [Format; 8] = [Format::Zip, Format::SevenZ, Format::Rar, Format::Tar, Format::Gz, Format::Xz, Format::Bz2, Format::Zst];

#[cfg(not(windows))]
pub fn status() -> ShellStatus {
    ShellStatus { supported: false, context_menu: false, associations: Vec::new() }
}

#[cfg(not(windows))]
pub fn set(_context_menu: bool, _associations: &[Format], _lang: &str) -> Result<ShellStatus, String> {
    Ok(status())
}

#[cfg(not(windows))]
pub fn unregister_all() {}

#[cfg(windows)]
pub use win::{set, status, unregister_all};

#[cfg(windows)]
mod win {
    use std::path::PathBuf;

    use winreg::{enums::*, RegKey};

    use super::*;
    use crate::i18n::Catalog;

    const CLASSES: &str = r"Software\Classes";
    const MENU: &str = "AstraZip";

    fn exe() -> PathBuf {
        std::env::current_exe().unwrap_or_else(|_| PathBuf::from("astra-zip.exe"))
    }

    /// The document icon for an extension, installed next to the app
    /// (`fileicons\zip.ico`…); the app icon if it isn't there.
    fn icon_for(ext: &str) -> String {
        let name = match ext {
            "tgz" => "gz",
            "txz" => "xz",
            "tbz2" => "bz2",
            "tzst" => "zst",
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
            return ShellStatus { supported: true, context_menu: false, associations: Vec::new() };
        };
        let context_menu = c.open_subkey(format!(r"*\shell\{MENU}")).is_ok();
        let mut associations: Vec<Format> = REGISTERABLE.iter().copied().filter(|f| c.open_subkey(format!("AstraZip.{}", extensions(*f)[0])).is_ok()).collect();
        // .gz serves both "GZ" and "TAR.GZ" (and so on): report both.
        for (single, tar) in [(Format::Gz, Format::TarGz), (Format::Xz, Format::TarXz), (Format::Bz2, Format::TarBz2), (Format::Zst, Format::TarZst)] {
            if associations.contains(&single) {
                associations.push(tar);
            }
        }
        ShellStatus { supported: true, context_menu, associations }
    }

    pub fn set(context_menu: bool, associations: &[Format], lang: &str) -> Result<ShellStatus, String> {
        let cat = Catalog::new(crate::i18n::resolve(lang));
        // "TAR.GZ" and "GZ" share the .gz/.tgz extensions.
        let associations: Vec<Format> = associations
            .iter()
            .map(|f| match f {
                Format::TarGz => Format::Gz,
                Format::TarXz => Format::Xz,
                Format::TarBz2 => Format::Bz2,
                Format::TarZst => Format::Zst,
                other => *other,
            })
            .collect();
        let associations = associations.as_slice();
        let c = classes().map_err(|e| e.to_string())?;
        let exe = exe();
        let exe_s = exe.to_string_lossy().into_owned();

        // Context menu
        for parent in ["*", "Directory"] {
            let _ = c.delete_subkey_all(format!(r"{parent}\shell\{MENU}"));
        }
        for f in REGISTERABLE {
            for ext in extensions(f) {
                let _ = c.delete_subkey_all(format!(r"SystemFileAssociations\.{ext}\shell\{MENU}"));
            }
        }
        if context_menu {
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
        notify();
        Ok(status())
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
        let _ = set(false, &[], "system");
    }
}
