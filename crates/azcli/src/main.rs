//! `az` — Astra Zip from the terminal (and from scripts).

use std::{
    io::{IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
    thread,
    time::Duration,
};

use azcore::{
    read::{ConflictAnswer, ConflictChoice},
    Archive, CreateOptions, Error, ExtractOptions, Format, Level, Overwrite, Progress, ZipMethod,
};
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(name = "az", version, about = "Astra Zip: compress, extract, test and repair archives", long_about = None)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
    /// Print results as JSON
    #[arg(long, global = true)]
    json: bool,
    /// Worker threads (0 = all cores)
    #[arg(short = 'j', long, global = true, default_value_t = 0)]
    threads: usize,
}

#[derive(Clone, Copy, ValueEnum)]
enum Fmt {
    Zip,
    #[value(name = "7z")]
    SevenZ,
    Tar,
    TarGz,
    TarXz,
    TarBz2,
    TarZst,
    Gz,
    Xz,
    Bz2,
    Zst,
}

impl From<Fmt> for Format {
    fn from(f: Fmt) -> Self {
        match f {
            Fmt::Zip => Format::Zip,
            Fmt::SevenZ => Format::SevenZ,
            Fmt::Tar => Format::Tar,
            Fmt::TarGz => Format::TarGz,
            Fmt::TarXz => Format::TarXz,
            Fmt::TarBz2 => Format::TarBz2,
            Fmt::TarZst => Format::TarZst,
            Fmt::Gz => Format::Gz,
            Fmt::Xz => Format::Xz,
            Fmt::Bz2 => Format::Bz2,
            Fmt::Zst => Format::Zst,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Lvl {
    Store,
    Fastest,
    Fast,
    Normal,
    Max,
    Ultra,
}

impl From<Lvl> for Level {
    fn from(l: Lvl) -> Self {
        match l {
            Lvl::Store => Level::Store,
            Lvl::Fastest => Level::Fastest,
            Lvl::Fast => Level::Fast,
            Lvl::Normal => Level::Normal,
            Lvl::Max => Level::Maximum,
            Lvl::Ultra => Level::Ultra,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Ow {
    Ask,
    Replace,
    Skip,
    Rename,
    Newer,
}

#[derive(Subcommand)]
enum Cmd {
    /// Create an archive: az a fotos.zip ~/Fotos
    #[command(alias = "add")]
    A {
        archive: PathBuf,
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Format (default: from the archive's extension)
        #[arg(short, long)]
        format: Option<Fmt>,
        #[arg(short, long, default_value = "normal")]
        level: Lvl,
        /// ZIP with Zstandard instead of Deflate (faster; needs 7-Zip or Astra Zip to open)
        #[arg(long)]
        zstd: bool,
        #[arg(short, long)]
        password: Option<String>,
        /// 7z: hide file names too
        #[arg(long)]
        encrypt_names: bool,
        /// 7z: one block per file
        #[arg(long)]
        no_solid: bool,
        /// Split into volumes: 100M, 700M, 4G…
        #[arg(short = 'v', long)]
        volume: Option<String>,
        /// Leave out matching files (repeatable): -x '*.tmp' -x node_modules
        #[arg(short = 'x', long)]
        exclude: Vec<String>,
        /// Compress photos/videos/archives again instead of storing them
        #[arg(long)]
        recompress_media: bool,
        #[arg(long)]
        comment: Option<String>,
        /// Make a self-extracting .exe (ZIP; needs azsfx.exe next to az.exe)
        #[arg(long)]
        sfx: bool,
        /// Overwrite the archive if it exists
        #[arg(short = 'y', long)]
        yes: bool,
        /// ZIP: move the files in (each original is deleted once it is safely
        /// in the archive; no room needed for both; continues after a crash)
        #[arg(long = "move")]
        move_files: bool,
    },
    /// Extract: az x fotos.zip -o ~/Destino
    #[command(alias = "extract")]
    X {
        archive: PathBuf,
        /// Only these paths inside the archive
        paths: Vec<String>,
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(short, long)]
        password: Option<String>,
        /// Put everything in a folder named after the archive unless it already has one
        #[arg(long)]
        smart: bool,
        #[arg(long, default_value = "ask")]
        overwrite: Ow,
        /// Ignore folders inside the archive
        #[arg(long)]
        flat: bool,
        /// Use the archive up while extracting (no room needed for both;
        /// the archive is deleted at the end; continues after a crash)
        #[arg(long)]
        save_space: bool,
    },
    /// List contents
    #[command(alias = "list")]
    L {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// Test integrity
    #[command(alias = "test")]
    T {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// Archive details
    Info {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// Rebuild a damaged ZIP
    Repair {
        zip: PathBuf,
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Keep entries that fail their checksum
        #[arg(long)]
        keep_damaged: bool,
    },
    /// Convert to another format: az convert viejo.rar nuevo.7z
    Convert {
        input: PathBuf,
        output: PathBuf,
        #[arg(short, long)]
        format: Option<Fmt>,
        #[arg(short, long, default_value = "normal")]
        level: Lvl,
        /// Password of the input
        #[arg(short, long)]
        password: Option<String>,
        /// Password for the output
        #[arg(long)]
        new_password: Option<String>,
    },
    /// CRC32 / SHA-256 / BLAKE3 of files
    Hash { files: Vec<PathBuf> },
    /// Split a file into pieces (.001, .002…)
    Split { file: PathBuf, size: String },
    /// Join pieces back: az join copia.7z.001
    Join { first: PathBuf },
    /// Measure compression speed on this machine
    Bench,
    /// Interrupted jobs (crash, power cut, full disk, paused)
    Jobs,
    /// Continue an interrupted job (the only one, or by id)
    Resume {
        id: Option<String>,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// Stop an interrupted job here without losing anything (a used-up
    /// archive becomes a normal one with what is left)
    Discard {
        id: String,
        #[arg(short, long)]
        password: Option<String>,
    },
}

fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim().to_ascii_uppercase();
    let s = s.trim_end_matches('B').trim_end_matches('I');
    let (num, mult) = match s.chars().last() {
        Some('K') => (&s[..s.len() - 1], 1u64 << 10),
        Some('M') => (&s[..s.len() - 1], 1 << 20),
        Some('G') => (&s[..s.len() - 1], 1 << 30),
        Some('T') => (&s[..s.len() - 1], 1 << 40),
        _ => (s, 1),
    };
    let n: f64 = num.trim().parse().map_err(|_| format!("bad size: {s}"))?;
    Ok((n * mult as f64) as u64)
}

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

/// Draws a progress line on stderr while `f` runs.
fn with_progress<T: Send>(json: bool, f: impl FnOnce(&Progress) -> T + Send) -> T {
    let p = Progress::new();
    let show = !json && std::io::stderr().is_terminal();
    let done = std::sync::atomic::AtomicBool::new(false);
    thread::scope(|s| {
        let painter = s.spawn(|| {
            while show && !done.load(std::sync::atomic::Ordering::Relaxed) {
                let sn = p.snapshot();
                let pct = if sn.bytes_total > 0 { sn.bytes_done as f64 * 100.0 / sn.bytes_total as f64 } else { 0.0 };
                let name: String = sn.current.chars().rev().take(40).collect::<Vec<_>>().into_iter().rev().collect();
                eprint!("\r\x1b[2K{pct:5.1}%  {}/s  {}/{}  {name}", human(sn.speed), sn.files_done, sn.files_total);
                let _ = std::io::stderr().flush();
                thread::sleep(Duration::from_millis(150));
            }
            if show {
                eprint!("\r\x1b[2K");
            }
        });
        let r = f(&p);
        done.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = painter.join();
        r
    })
}

fn ask_password(archive: &std::path::Path) -> Option<String> {
    if !std::io::stdin().is_terminal() {
        return None;
    }
    eprint!("Password for {}: ", archive.display());
    let _ = std::io::stderr().flush();
    let mut s = String::new();
    std::io::stdin().read_line(&mut s).ok()?;
    let s = s.trim_end_matches(['\r', '\n']).to_string();
    (!s.is_empty()).then_some(s)
}

fn open(path: &std::path::Path, password: Option<String>) -> Result<Archive, Error> {
    match Archive::open(path, password.as_deref()) {
        Err(Error::PasswordRequired) if password.is_none() => match ask_password(path) {
            Some(pw) => Archive::open(path, Some(&pw)).map(|mut a| {
                let _ = a.set_password(Some(&pw));
                a
            }),
            None => Err(Error::PasswordRequired),
        },
        other => other.map(|mut a| {
            if password.is_some() {
                let _ = a.set_password(password.as_deref());
            }
            a
        }),
    }
}

fn run(cli: Cli) -> Result<(), Error> {
    azcore::util::init();
    if let Some(d) = azcore::journal::default_dir() {
        azcore::journal::set_dir(d);
    }
    let json = cli.json;
    match cli.cmd {
        Cmd::A { archive, files, format, level, zstd, password, encrypt_names, no_solid, volume, exclude, recompress_media, comment, sfx, yes, move_files } => {
            let format = format.map(Format::from).or_else(|| Format::from_name(&archive.to_string_lossy())).unwrap_or(Format::Zip);
            let opts = CreateOptions {
                output: archive,
                format,
                sources: files,
                level: level.into(),
                zip_method: if zstd { ZipMethod::Zstd } else { ZipMethod::Deflate },
                password,
                encrypt_names,
                solid: !no_solid,
                threads: cli.threads,
                volume_size: volume.map(|v| parse_size(&v)).transpose().map_err(Error::Other)?,
                comment: comment.unwrap_or_default(),
                exclude,
                smart_store: !recompress_media,
                overwrite: yes,
                sfx,
                move_files,
                ..Default::default()
            };
            let r = with_progress(json, |p| azcore::create(&opts, p))?;
            for w in &r.warnings {
                eprintln!("warning: {w}");
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                let pct = if r.input_bytes > 0 { 100.0 - r.output_bytes as f64 * 100.0 / r.input_bytes as f64 } else { 0.0 };
                println!(
                    "{}  ·  {} files  ·  {} → {} ({pct:.0}% smaller)  ·  {:.2} s",
                    r.output.display(),
                    r.files,
                    human(r.input_bytes),
                    human(r.output_bytes),
                    r.elapsed_ms as f64 / 1000.0
                );
                if r.volumes.len() > 1 {
                    println!("{} volumes", r.volumes.len());
                }
            }
        }
        Cmd::X { archive, paths, output, password, smart, overwrite, flat, save_space } => {
            let mut a = open(&archive, password)?;
            let parent = archive.parent().filter(|p| !p.as_os_str().is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let dest = match (output, smart) {
                (Some(o), true) => a.smart_destination(&o),
                (Some(o), false) => o,
                (None, true) => a.smart_destination(&parent),
                (None, false) => PathBuf::from("."),
            };
            let opts = ExtractOptions {
                dest,
                selection: paths,
                flatten: flat,
                overwrite: match overwrite {
                    Ow::Ask => Overwrite::Ask,
                    Ow::Replace => Overwrite::Replace,
                    Ow::Skip => Overwrite::Skip,
                    Ow::Rename => Overwrite::Rename,
                    Ow::Newer => Overwrite::Newer,
                },
                threads: cli.threads,
                save_space,
                ..Default::default()
            };
            let interactive = std::io::stdin().is_terminal();
            let ask = |c: &azcore::read::Conflict| {
                if !interactive {
                    return ConflictAnswer { choice: ConflictChoice::Skip, apply_to_all: true };
                }
                eprint!("{} exists. [r]eplace, [s]kip, re[n]ame, [A]ll replace, [N]one, [c]ancel? ", c.path.display());
                let _ = std::io::stderr().flush();
                let mut s = String::new();
                let _ = std::io::stdin().read_line(&mut s);
                let (choice, all) = match s.trim() {
                    "r" => (ConflictChoice::Replace, false),
                    "A" => (ConflictChoice::Replace, true),
                    "n" => (ConflictChoice::Rename, false),
                    "N" => (ConflictChoice::Skip, true),
                    "c" => (ConflictChoice::Cancel, false),
                    _ => (ConflictChoice::Skip, false),
                };
                ConflictAnswer { choice, apply_to_all: all }
            };
            let r = with_progress(json, |p| a.extract(&opts, Some(&ask), p))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                println!("{} files, {} folders, {} → {}", r.files, r.dirs, human(r.bytes), r.dest.display());
                if r.archive_removed {
                    println!("the archive was used up and deleted ({} given back)", human(r.freed_bytes));
                }
                if r.skipped > 0 {
                    println!("{} skipped", r.skipped);
                }
                for w in &r.warnings {
                    eprintln!("warning: {w}");
                }
            }
        }
        Cmd::L { archive, password } => {
            let a = open(&archive, password)?;
            if json {
                println!("{}", serde_json::to_string_pretty(a.entries()).unwrap());
            } else {
                for e in a.entries() {
                    let packed = e.packed.map(human).unwrap_or_default();
                    println!(
                        "{:>10}  {:>10}  {}{}{}",
                        if e.is_dir { "<dir>".into() } else { human(e.size) },
                        packed,
                        e.path,
                        if e.is_dir { "/" } else { "" },
                        if e.encrypted { "  🔒" } else { "" }
                    );
                }
                let i = a.info();
                println!("{} files, {} folders, {} ({} packed)", i.files, i.dirs, human(i.unpacked), human(i.packed));
            }
        }
        Cmd::T { archive, password } => {
            let mut a = open(&archive, password)?;
            let r = with_progress(json, |p| a.test(p))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else if r.failed.is_empty() {
                println!("OK — {} files, {} checked", r.ok, human(r.bytes));
            } else {
                for f in &r.failed {
                    println!("BAD  {}  {}", f.path, f.error);
                }
                return Err(Error::Corrupt(format!("{} damaged file(s)", r.failed.len())));
            }
        }
        Cmd::Info { archive, password } => {
            let a = open(&archive, password)?;
            println!("{}", serde_json::to_string_pretty(&a.info()).unwrap());
        }
        Cmd::Repair { zip, output, keep_damaged } => {
            let out = output.unwrap_or_else(|| {
                let stem = azcore::paths::archive_stem(&zip);
                azcore::paths::unique_path(&zip.with_file_name(format!("{stem} (reparado).zip")))
            });
            let r = with_progress(json, |p| azcore::repair_zip(&zip, &out, keep_damaged, p))?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                println!("{} recovered, {} damaged → {}", r.recovered, r.damaged.len(), r.output);
                for d in &r.damaged {
                    println!("  damaged: {d}");
                }
            }
        }
        Cmd::Convert { input, output, format, level, password, new_password } => {
            let format = format.map(Format::from).or_else(|| Format::from_name(&output.to_string_lossy())).unwrap_or(Format::SevenZ);
            let opts = CreateOptions { output, format, level: level.into(), password: new_password, threads: cli.threads, ..Default::default() };
            let r = with_progress(json, |p| azcore::convert(&input, password.as_deref(), &opts, p))?;
            println!("{} ({})", r.output.display(), human(r.output_bytes));
        }
        Cmd::Hash { files } => {
            let r = with_progress(json, |p| azcore::hash_files(&files, p));
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                for h in r {
                    match h.error {
                        Some(e) => println!("{}: {e}", h.path),
                        None => println!("{}\n  CRC32   {}\n  SHA-256 {}\n  BLAKE3  {}", h.path, h.crc32, h.sha256, h.blake3),
                    }
                }
            }
        }
        Cmd::Split { file, size } => {
            let size = parse_size(&size).map_err(Error::Other)?;
            let parts = with_progress(json, |p| azcore::volumes::split(&file, size, p))?;
            println!("{} pieces", parts.len());
        }
        Cmd::Join { first } => {
            let out = with_progress(json, |p| azcore::volumes::join(&first, p))?;
            println!("{}", out.display());
        }
        Cmd::Jobs => {
            let list = azcore::journal::pending();
            if json {
                println!("{}", serde_json::to_string_pretty(&list).unwrap());
            } else if list.is_empty() {
                println!("no interrupted jobs");
            } else {
                for j in list {
                    let pct = if j.bytes_total > 0 { j.bytes_done as f64 * 100.0 / j.bytes_total as f64 } else { 0.0 };
                    println!("{}  {:<8} {:>5.1}%  {} → {}", j.id, j.kind, pct, j.archive.display(), j.target.display());
                }
            }
        }
        Cmd::Resume { id, password } => {
            let id = match id {
                Some(id) => id,
                None => match azcore::journal::pending().as_slice() {
                    [one] => one.id.clone(),
                    [] => return Err(Error::Other("no interrupted jobs".into())),
                    _ => return Err(Error::Other("several interrupted jobs: give the id (az jobs)".into())),
                },
            };
            let r = with_progress(json, |p| azcore::resume::resume(&id, password.as_deref(), p))?;
            println!("{}", serde_json::to_string_pretty(&r).unwrap());
        }
        Cmd::Discard { id, password } => azcore::resume::discard(&id, password.as_deref())?,
        Cmd::Bench => {
            let r = with_progress(json, azcore::benchmark)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r).unwrap());
            } else {
                println!("{} threads", r.threads);
                println!("{:<26} {:>5} {:>12} {:>12} {:>7}", "codec", "level", "compress", "decompress", "ratio");
                for row in r.rows {
                    println!("{:<26} {:>5} {:>9.0} MB/s {:>9.0} MB/s {:>6.1}%", row.codec, row.level, row.compress_mbs, row.decompress_mbs, row.ratio * 100.0);
                }
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if json {
                println!("{}", serde_json::to_string(&e).unwrap());
            } else {
                eprintln!("az: {e}");
                if matches!(e, Error::Paused) || e.is_disk_full() {
                    eprintln!("az: the job was kept; continue it with `az resume`");
                }
            }
            ExitCode::from(match e {
                Error::Cancelled => 130,
                Error::PasswordRequired | Error::WrongPassword => 3,
                Error::Corrupt(_) => 2,
                _ => 1,
            })
        }
    }
}
