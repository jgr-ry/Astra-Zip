//! Astra Zip self-extractor. Astra Zip writes this program, then a ZIP right
//! after it, into one .exe. Run, it asks where to extract (next to itself by
//! default, in a folder named after it), extracts with the same safe engine
//! as the app, and offers to open the folder.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg_attr(not(windows), allow(dead_code))]
mod texts;
#[cfg(windows)]
mod ui;

#[cfg(windows)]
fn main() {
    use std::sync::{atomic::Ordering, Arc};

    use azcore::{read::Overwrite, Archive, ExtractOptions, Progress};

    let title = "Astra Zip";
    let t = texts::current();
    let exe = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return ui::info(title, &format!("{} {e}", t.no_exe), true),
    };
    let mut archive = match Archive::open_as(&exe, azcore::Format::Zip, None) {
        Ok(a) => a,
        Err(e) => return ui::info(title, &format!("{}\n\n{e}", t.damaged), true),
    };
    if archive.entries().iter().any(|e| e.encrypted) {
        return ui::info(title, t.password, true);
    }
    let name = azcore::paths::archive_stem(&exe);
    let info = archive.info();
    let parent = exe.parent().map(|p| p.to_path_buf()).unwrap_or_default();
    let default_dest = archive.smart_destination(&parent);
    let question = t
        .question
        .replace("{name}", &name)
        .replace("{files}", &info.files.to_string())
        .replace("{size}", &human(info.unpacked))
        .replace("{dest}", &default_dest.display().to_string());
    let dest = match ui::ask(title, &question) {
        ui::Choice::Here => default_dest,
        ui::Choice::Choose => match ui::pick_folder(t.pick) {
            Some(p) => archive.smart_destination(&p),
            None => return,
        },
        ui::Choice::Cancel => return,
    };

    let shared = Arc::new(ui::Shared { permille: Default::default(), done: Default::default(), cancel: Default::default() });
    let progress = Progress::new();
    let opts = ExtractOptions { dest: dest.clone(), overwrite: Overwrite::Rename, ..Default::default() };
    let worker = {
        let (shared, progress) = (Arc::clone(&shared), progress.clone());
        std::thread::spawn(move || {
            let ticker = {
                let (shared, progress) = (Arc::clone(&shared), progress.clone());
                std::thread::spawn(move || {
                    while !shared.done.load(Ordering::Relaxed) {
                        if shared.cancel.load(Ordering::Relaxed) {
                            progress.cancel();
                        }
                        let s = progress.snapshot();
                        let pm = (s.bytes_done * 1000).checked_div(s.bytes_total).unwrap_or(0) as u32;
                        shared.permille.store(pm.min(1000), Ordering::Relaxed);
                        std::thread::sleep(std::time::Duration::from_millis(80));
                    }
                })
            };
            let r = archive.extract(&opts, None, &progress);
            shared.permille.store(1000, Ordering::Relaxed);
            shared.done.store(true, Ordering::Relaxed);
            let _ = ticker.join();
            r
        })
    };
    ui::progress(title, &t.extracting.replace("{name}", &name), t.cancel, Arc::clone(&shared));
    match worker.join() {
        Ok(Ok(report)) => {
            let mut text = t.done.replace("{files}", &report.files.to_string()).replace("{dest}", &dest.display().to_string());
            if !report.warnings.is_empty() {
                text.push_str(&format!("\n\n{}\n{}", t.warnings, report.warnings.join("\n")));
            }
            if ui::yes_no(title, &format!("{text}\n\n{}", t.open_folder)) {
                ui::open_folder(&dest);
            }
        }
        Ok(Err(azcore::Error::Cancelled)) => {}
        Ok(Err(e)) => ui::info(title, &format!("{}\n\n{e}", t.failed), true),
        Err(_) => ui::info(title, t.failed, true),
    }
}

#[cfg(windows)]
fn human(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < 4 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", U[i])
    }
}

#[cfg(not(windows))]
fn main() {
    // Off Windows a self-extracting .exe is just a ZIP: any unzip opens it.
    eprintln!("This self-extractor runs on Windows. On other systems, open it with `unzip` or Astra Zip.");
    std::process::exit(1);
}
