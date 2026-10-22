# Componentes de terceros / Third-party components

Astra Zip's own code (the parallel ZIP writer, ZIP64/AES writing, repair,
editing, the extraction planner, volumes, the UI) is original work. It builds
on these open-source libraries, each under its own licence:

| Component | Use | Licence |
|---|---|---|
| [zip](https://crates.io/crates/zip) | Reading ZIP (all methods, AES, ZipCrypto) | MIT |
| [sevenz-rust2](https://crates.io/crates/sevenz-rust2) | Reading and writing 7z | Apache-2.0 |
| [UnRAR](https://www.rarlab.com/rar_add.htm) via [unrar](https://crates.io/crates/unrar) | Extracting RAR (never creating) | UnRAR licence (licenses/UnRAR.txt) · MIT/Apache-2.0 |
| [tar](https://crates.io/crates/tar) | TAR | MIT/Apache-2.0 |
| [delharc](https://crates.io/crates/delharc) | Reading LZH/LHA | MIT/Apache-2.0 |
| [lzxd](https://crates.io/crates/lzxd) | LZX in CAB files | MIT/Apache-2.0 |
| [flate2](https://crates.io/crates/flate2) + [zlib-rs](https://crates.io/crates/zlib-rs) | Deflate / gzip | MIT/Apache-2.0 · Zlib |
| [liblzma](https://crates.io/crates/liblzma) (xz-utils) | LZMA2 / XZ | MIT/Apache-2.0 · 0BSD |
| [bzip2](https://crates.io/crates/bzip2) | BZip2 | MIT/Apache-2.0 · bzip2 |
| [zstd](https://crates.io/crates/zstd) | Zstandard | MIT/Apache-2.0 · BSD |
| [rayon](https://crates.io/crates/rayon) | Parallelism | MIT/Apache-2.0 |
| RustCrypto ([aes](https://crates.io/crates/aes), [ctr](https://crates.io/crates/ctr), [hmac](https://crates.io/crates/hmac), [sha1](https://crates.io/crates/sha1), [sha2](https://crates.io/crates/sha2), [pbkdf2](https://crates.io/crates/pbkdf2)) | AES-256 encryption | MIT/Apache-2.0 |
| [blake3](https://crates.io/crates/blake3), [crc32fast](https://crates.io/crates/crc32fast) | Checksums | CC0/Apache-2.0 · MIT/Apache-2.0 |
| [windows](https://crates.io/crates/windows) | The Explorer menu extension (COM) | MIT/Apache-2.0 |
| [png](https://crates.io/crates/png) | Menu icons, at build time | MIT/Apache-2.0 |
| [Tauri](https://tauri.app) | Desktop shell | MIT/Apache-2.0 |
| [Svelte](https://svelte.dev) | UI | MIT |
| [Inter](https://rsms.me/inter/) | Typeface | OFL-1.1 |
