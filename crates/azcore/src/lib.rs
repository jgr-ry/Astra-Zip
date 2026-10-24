//! Astra Zip's archive engine.
//!
//! Reading: ZIP, 7z, RAR, TAR (+ .gz/.xz/.bz2/.zst) and single .gz/.xz/.bz2/.zst
//! files, including split volumes (`.001`). Writing: our own parallel ZIP writer
//! (ZIP64, AES-256), 7z (LZMA2, AES-256, solid), TAR in every flavour.
//! Plus testing, repairing ZIPs, converting, editing and benchmarks.

pub mod entry;
pub mod error;
pub mod format;
pub mod fsx;
pub mod journal;
pub mod paths;
pub mod progress;
pub mod read;
pub mod resume;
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

/// Knobs for tests (not part of the API).
#[doc(hidden)]
pub mod testing {
    use std::sync::atomic::Ordering;

    /// Behave as on FAT32/exFAT: shorten archives instead of punching holes.
    pub fn force_truncate(on: bool) {
        crate::read::consume::FORCE_TRUNCATE.store(on, Ordering::Relaxed);
    }

    /// Journal extractions from this size on.
    pub fn journal_min(bytes: u64) {
        crate::read::job::JOURNAL_MIN.store(bytes, Ordering::Relaxed);
    }
}
