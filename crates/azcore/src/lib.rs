//! Astra Zip's archive engine.
//!
//! Reading: ZIP, 7z, RAR, TAR (+ .gz/.xz/.bz2/.zst) and single .gz/.xz/.bz2/.zst
//! files, including split volumes (`.001`). Writing: our own parallel ZIP writer
//! (ZIP64, AES-256), 7z (LZMA2, AES-256, solid), TAR in every flavour.
//! Plus testing, repairing ZIPs, converting, editing and benchmarks.

pub mod entry;
pub mod error;
pub mod format;
pub mod paths;
pub mod progress;
pub mod read;
pub mod source;
pub mod util;

pub use entry::{ArchiveInfo, Entry};
pub use error::{Error, Result};
pub use format::Format;
pub use progress::{Progress, ProgressSnapshot};
pub use read::{Archive, ExtractOptions, ExtractReport, Overwrite, TestReport};
pub mod volumes;
pub mod write;
pub mod zipw;

pub use write::{create, CreateOptions, CreateReport, Level};
pub use zipw::build::ZipMethod;
pub mod edit;
pub mod tools;

pub use edit::{edit, EditOp, EditOptions};
pub use tools::{benchmark, convert, find_in_archives, hash_files, BenchResult, FindReport, HashResult};
pub use zipw::repair::{repair_zip, RepairReport};
