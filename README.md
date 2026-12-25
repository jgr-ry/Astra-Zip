<div align="center">

<img src="docs/readme/hero-en.jpg" alt="Astra Zip — compress and extract, without the wait" width="100%">

<p><b>English</b> · <a href="README.es.md">Español</a></p>

<a href="https://github.com/jgr-ry/Astra-Zip/releases/latest"><img src="https://img.shields.io/github/v/release/jgr-ry/Astra-Zip?style=for-the-badge&label=release&color=5a4bf5" alt="Latest release"></a>
<a href="https://github.com/jgr-ry/Astra-Zip/releases"><img src="https://img.shields.io/github/downloads/jgr-ry/Astra-Zip/total?style=for-the-badge&label=downloads&color=b44dff" alt="downloads"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-free_to_use-34c759?style=for-the-badge" alt="license"></a>
<a href="https://github.com/jgr-ry/Astra-Zip/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/jgr-ry/Astra-Zip/ci.yml?branch=main&style=for-the-badge&label=CI" alt="CI"></a>
<br>
<img src="https://img.shields.io/badge/Windows-10_%7C_11-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows 10 | 11">
<img src="https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2">
<img src="https://img.shields.io/badge/Rust-1.85%2B-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 1.85+">
<img src="https://img.shields.io/badge/Svelte-5-FF3E00?style=flat-square&logo=svelte&logoColor=white" alt="Svelte 5">
<img src="https://img.shields.io/badge/languages-EN_%C2%B7_ES_%C2%B7_CA_%C2%B7_FR_%C2%B7_DE_%C2%B7_IT_%C2%B7_PT-8a7dff?style=flat-square" alt="languages EN · ES · CA · FR · DE · IT · PT">

<br><br>

<a href="https://github.com/jgr-ry/Astra-Zip/releases/latest"><img src="https://img.shields.io/badge/Download_for_Windows-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download for Windows" height="44"></a>

<p>
<a href="#highlights">Highlights</a> ·
<a href="#install">Install</a> ·
<a href="#features">Every feature</a> ·
<a href="#privacy">Privacy</a> ·
<a href="#build">Build from source</a> ·
<a href="#contributing">Contributing</a>
</p>

</div>

---

**Astra Zip** is an archive manager made to replace WinRAR. It opens RAR, ZIP, 7Z, ISO, CAB, TAR and many more, and creates ZIP, 7Z, TAR and self-extracting `.exe` files using **every core of your processor**, in a clean interface that feels at home on Windows 11.

It is **free**, made by [JoseGR](https://github.com/jgr-ry) with its own engine in Rust, for **Windows 10 and 11**, in seven languages. No ads, no licence reminders, no account, no telemetry.

> *Your archive is never touched unless you ask for it.*

<a id="highlights"></a>

## ✨ Highlights

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/browser-en.jpg" alt="Archives like folders">
<h3>🗂️ Archives like folders</h3>
Browse, search, add, rename and delete inside an archive, open one inside another, and <b>drag files straight out</b> to the desktop.
</td>
<td width="50%" valign="top">
<img src="docs/readme/compress-en.jpg" alt="Every core at work">
<h3>⚡ Every core at work</h3>
ZIP, 7Z, TAR or a self-extracting <code>.exe</code>, with AES-256 and volumes. Big files are <b>split and compressed in parallel</b>; photos and videos are stored as they are.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/space-en.jpg" alt="No room? No problem">
<h3>💽 No room? No problem</h3>
If it won’t fit, Astra Zip offers to <b>save space</b>: the archive shrinks as its files come out. Off by default, and always with a clear warning.
</td>
<td width="50%" valign="top">
<img src="docs/readme/resume-en.jpg" alt="Survives a power cut">
<h3>🔌 Survives a power cut</h3>
Long jobs keep a journal on disk. After a power cut, a crash or a full disk, just press <b>Continue</b>.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/quicklook-en.jpg" alt="Quick Look">
<h3>👀 Quick Look</h3>
Press the space bar to see text, code, images or raw bytes <b>without extracting anything</b>.
</td>
<td width="50%" valign="top">
<img src="docs/readme/checksums-en.jpg" alt="Checksums and repair">
<h3>🔏 Checksums and repair</h3>
CRC32, SHA-256 and BLAKE3 with comparison, tests on every core, and <b>repair of damaged ZIPs</b>, even cut-off downloads.
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/readme/windows-en.jpg" alt="Part of Windows">
<h3>🪟 Part of Windows</h3>
An Explorer menu with real names (<i>Extract to “Photos\”</i>), an icon for each format, and a <b>Make default</b> button.
</td>
<td width="50%" valign="top">
<img src="docs/readme/formats-en.jpg" alt="Everything about a file">
<h3>🔎 Everything about a file</h3>
Real size, savings, encryption and method at a glance, with a <b>Microsoft Defender</b> scan one click away.
</td>
</tr>
</table>

<a id="install"></a>

## 📥 Install

1. Download **`Astra.Zip_<version>_x64-setup.exe`** from the [latest release](https://github.com/jgr-ry/Astra-Zip/releases/latest).
2. Open it. It installs for your user only (no administrator) and adds WebView2 if your PC lacks it.
3. A short setup lets you choose language, look, Windows integration and updates.

> [!NOTE]
> The installer is not code-signed yet, so Windows SmartScreen may warn the first time: choose **More info → Run anyway**.

**Updates:** they install themselves, like in Astra. It looks for new versions at start and every 6 hours, downloads them in the background and installs them when you’re not using the PC, never with a task running or an archive open. You can turn that off in *Settings › Updates* or press *Install now*. It only accepts files from this repository’s releases and checks their size and SHA-256.

**Make it the default:** *Settings › Windows integration › Make default*. If Windows wants you to confirm, Astra Zip opens the right Settings page. On Windows 11 the Explorer menu is under *Show more options*.

<a id="features"></a>

## 🧭 Every feature

<p align="center"><img src="docs/file-icons.png" alt="An icon for every format" width="900"></p>

<details open>
<summary><b>What it opens, creates and does</b></summary>

| What | What it does |
|---|---|
| **Open** | ZIP and ZIPX, 7Z, RAR 4 and 5 (encrypted, solid, multi-volume, self-extracting), ISO (ISO 9660, Joliet, Rock Ridge, UDF up to 2.60), CAB, ARJ, LZH, TAR and its variants, GZ, XZ, BZ2, ZST, Z, LZ, UUE/XXE and `.001` volumes. Recognised by content, not by name. |
| **Create** | ZIP, 7Z, TAR (+GZ/XZ/BZ2/ZST), single-file GZ/XZ/BZ2/ZST and self-extracting `.exe`; six levels, AES-256, hidden names (7Z), solid archives, volumes, exclusions and comments. |
| **Extract** | Everything or a selection, a smart *Extract here*, several archives at once; replace, skip, rename, keep the newest or ask. |
| **Edit** | Add, delete, rename, create folders and edit the comment. A ZIP’s other files are not recompressed. |
| **Test · Repair · Convert** | Checks every file, rebuilds damaged ZIPs, and converts between formats (RAR → 7Z, ZIP → `.exe`…). |
| **Find** | Names (`*.pdf`, `invoice`…) inside every archive in a folder. |
| **Tools** | Checksums, split and join, export the list as TXT, CSV or HTML, and a benchmark. |
| **Passwords** | Kept in Windows Credential Manager and tried automatically. |
| **Terminal** | `az a`, `az x`, `az l`, `az t`, `az repair`, `az convert`, `az hash`, `az split`, `az join`, `az bench`, `az jobs`, `az resume`; `--json` for scripts. |

</details>

<details>
<summary><b>Astra Zip and WinRAR, side by side</b></summary>

|  | WinRAR | Astra Zip |
|---|---|---|
| Open RAR, ZIP, 7Z, ISO, CAB, ARJ, LZH, TAR, GZ, BZ2, XZ, Z, UUE | ✓ | ✓ plus ZST, LZ, XXE, ZIPX with PPMd and Windows UDF ISOs |
| Create ZIP | ✓ | ✓ in parallel, splitting big files too |
| Create 7Z / TAR | – | ✓ |
| Create RAR | ✓ | – (closed format: it opens them, it can’t write them) |
| AES-256 and hidden names | ✓ | ✓ (hidden names in 7Z) |
| Volumes, self-extracting `.exe`, comments | ✓ | ✓ |
| Repair | ✓ RAR and ZIP | ✓ ZIP, even cut-off downloads |
| Change a ZIP without recompressing the rest | ✓ | ✓ |
| Preview without extracting | ✓ text | ✓ text, code, images and hex |
| Checksums | partial | ✓ CRC32, SHA-256, BLAKE3, with comparison |
| Price | 40-day trial | free |

Creating RAR is the one big thing it lacks: the format’s licence doesn’t allow it.

</details>

<details>
<summary><b>How fast is it?</b></summary>

Measured on a small server with only **2 cores**, with 236 MB in 10,717 source files:

|  | Classic tool | Astra Zip |
|---|---|---|
| Create ZIP | `zip -6`: 4.18 s, 33.9 MB | **2.10 s**, 33.5 MB |
| Extract ZIP | `unzip`: 1.51 s | **0.54 s** |
| Create TAR.GZ | `tar czf`: 4.73 s, 28.4 MB | **1.65 s**, 28.0 MB |

Each file goes to a different core; big ones are split into 1 MB pieces that join into one valid stream. Huge files are streamed, never loaded whole into memory.

</details>

<details>
<summary><b>Saving space, step by step</b></summary>

- **A normal extraction never touches your archive.**
- **Save space** works with ZIP, 7z, TAR and multi-part RAR. The archive is used up as files come out, and is gone when everything went well.
- **Check first** (optional) reads the whole archive before releasing the first byte.
- **Stop here** leaves a valid archive with whatever was left. Skipped or damaged files are never lost.
- **Move into the archive** (ZIP) deletes each original only once its copy is written, read back and journaled.
- **Nothing is released before its copy is safely on disk.**
- **When it can’t:** single-stream formats such as `.tar.gz`, solid 7z or RAR with one block, and single-volume RAR. The app explains it.

</details>

<a id="privacy"></a>

## 🔒 Privacy

- **No server, no account, no telemetry.** It goes online only to look for updates in this repository.
- **Nothing escapes the destination folder:** `../`, absolute paths, drive letters and links pointing outside are blocked.
- **The mark of the web is kept**, so SmartScreen and Office’s Protected View still warn about downloaded files.
- **Real encryption:** AES-256 in ZIP (WinZip AE-2, which 7-Zip and WinRAR read; Windows Explorer doesn’t) and in 7Z.
- **Safe writing:** a new archive replaces the old one only when it is complete.

The engine’s tests check formats byte by byte against files made by the original tools, and the readers of old formats are fed thousands of deliberately damaged files.

<a id="build"></a>

## 🛠️ Build from source

You need: [Rust](https://rustup.rs) 1.85+, [Node.js](https://nodejs.org) 20+ and, on Windows, *Visual Studio Build Tools* with “Desktop development with C++”.

```sh
npm ci
npx tauri dev                  # the app, in development mode
npx tauri build                # Windows installer (target/release/bundle/nsis)
cargo test -p azcore           # engine tests
cargo build --release -p az    # the command-line tool
npm run dev                    # just the interface, in the browser, with sample data
```

<details>
<summary><b>Project layout</b></summary>

```
crates/azcore   the engine: formats, parallel ZIP writer, repair, edit, convert, find…
crates/azcli    az, the command-line tool
crates/azsfx    the self-extractor inside each .exe
crates/azshell  the Explorer menu
crates/azapp    the desktop app (Tauri 2)
ui/             the interface (Svelte 5 + TypeScript), in 7 languages
locales/        texts for the Explorer menu, notices and news
tools/release/  publishing a version
docs/API.md     the contract between interface and engine
```

</details>

<a id="contributing"></a>

## 🤝 Contributing

Bug reports and ideas are very welcome: open an [issue](https://github.com/jgr-ry/Astra-Zip/issues) and say which version you use, what you did and what you expected. The source is here to be read, but it is not open source, so please open an issue before writing any code.

If Astra Zip is useful to you, a ⭐ on the repository helps others find it.

## 📄 License

© 2026 JoseGR. All rights reserved. Astra Zip is **free to install and use**, for personal or professional work; its source code may not be copied or redistributed. See [LICENSE](LICENSE). RAR extraction uses RARLAB’s UnRAR code under its own licence: it only extracts. Third-party licences are in [THIRD-PARTY.md](THIRD-PARTY.md).

<div align="center">
<br>
<img src="ui/public/icon.svg" width="56" alt="">
<br>
<sub>Made with care by <a href="https://github.com/jgr-ry">JoseGR</a> · Part of the family of <a href="https://github.com/jgr-ry/Astra">Astra</a>. WinRAR, 7-Zip and Windows belong to their owners; Astra Zip is not affiliated with them.</sub>
</div>
