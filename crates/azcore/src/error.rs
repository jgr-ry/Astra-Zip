use std::{io, path::PathBuf};

use serde::Serialize;

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Everything the engine can fail with. The UI shows `kind` to pick a message
/// and an action (ask for a password, offer a repair…), `message` as detail.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{path}: {source}")]
    IoAt { path: PathBuf, source: io::Error },
    #[error("this archive is protected with a password")]
    PasswordRequired,
    #[error("the password is not correct")]
    WrongPassword,
    #[error("the archive is damaged: {0}")]
    Corrupt(String),
    #[error("not supported: {0}")]
    Unsupported(String),
    #[error("this file is not an archive Astra Zip can open")]
    NotAnArchive,
    #[error("cancelled")]
    Cancelled,
    #[error("unsafe path in archive: {0}")]
    UnsafePath(String),
    /// Another task is using the archive right now (the app's quick commands
    /// give up instead of freezing until it ends).
    #[error("another task is still using this archive")]
    Busy,
    /// The job stopped but kept its place: it can be continued later.
    #[error("paused; it can be continued later")]
    Paused,
    /// Checked before starting: the disk doesn't have room for the job.
    #[error("not enough free space on {path}: {needed} bytes needed, {free} free")]
    NoSpace { path: PathBuf, needed: u64, free: u64 },
    /// A file is bigger than the destination's file system allows (FAT32: 4 GB).
    #[error("{0} is larger than the destination disk allows for one file (FAT32: 4 GB)")]
    FileTooLarge(String),
    #[error("{0}")]
    Other(String),
}

impl Error {
    pub fn at(path: impl Into<PathBuf>, source: io::Error) -> Self {
        if is_cancel(&source) {
            return Error::Cancelled;
        }
        Error::IoAt { path: path.into(), source }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Error::Io(e) | Error::IoAt { source: e, .. } if crate::fsx::is_disk_full(e) => "diskFull",
            Error::Io(e) | Error::IoAt { source: e, .. } if crate::fsx::is_file_too_large(e) => "fileTooLarge",
            Error::Io(_) | Error::IoAt { .. } => "io",
            Error::PasswordRequired => "passwordRequired",
            Error::WrongPassword => "wrongPassword",
            Error::Corrupt(_) => "corrupt",
            Error::Unsupported(_) => "unsupported",
            Error::NotAnArchive => "notAnArchive",
            Error::Cancelled => "cancelled",
            Error::UnsafePath(_) => "unsafePath",
            Error::Busy => "busy",
            Error::Paused => "paused",
            Error::NoSpace { .. } => "noSpace",
            Error::FileTooLarge(_) => "fileTooLarge",
            Error::Other(_) => "other",
        }
    }

    /// The disk filled up while writing (the job can go on once there is room).
    pub fn is_disk_full(&self) -> bool {
        self.kind() == "diskFull"
    }

    /// Normalises an io::Error that may carry our cancel marker.
    pub fn from_io(e: io::Error) -> Self {
        if is_cancel(&e) {
            Error::Cancelled
        } else {
            Error::Io(e)
        }
    }
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut st = s.serialize_struct("Error", 4)?;
        st.serialize_field("kind", self.kind())?;
        st.serialize_field("message", &self.to_string())?;
        if let Error::NoSpace { needed, free, .. } = self {
            st.serialize_field("needed", needed)?;
            st.serialize_field("free", free)?;
        }
        st.end()
    }
}

/// Marker carried inside an `io::Error` when the user cancels mid-stream.
/// `ErrorKind::Interrupted` would be retried forever by `io::copy`, so this
/// travels as `Other` and is recognised by type.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

pub fn cancel_io() -> io::Error {
    io::Error::other(Cancelled)
}

pub fn is_cancel(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<Cancelled>())
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        use zip::result::ZipError as Z;
        match e {
            Z::Io(io) => Error::from_io(io),
            Z::InvalidPassword => Error::WrongPassword,
            Z::UnsupportedArchive(msg) if msg == Z::PASSWORD_REQUIRED => Error::PasswordRequired,
            Z::UnsupportedArchive(msg) => Error::Unsupported(msg.to_string()),
            Z::InvalidArchive(msg) => Error::Corrupt(msg.into_owned()),
            Z::CompressionMethodNotSupported(m) => Error::Unsupported(format!("ZIP compression method {m}")),
            Z::FileNotFound => Error::Other("file not found in archive".into()),
            other => Error::Other(other.to_string()),
        }
    }
}

impl From<sevenz_rust2::Error> for Error {
    fn from(e: sevenz_rust2::Error) -> Self {
        use sevenz_rust2::Error as S;
        match e {
            S::PasswordRequired => Error::PasswordRequired,
            S::MaybeBadPassword(_) => Error::WrongPassword,
            S::Io(io, _) | S::FileOpen(io, _) => Error::from_io(io),
            S::ChecksumVerificationFailed => Error::Corrupt("CRC mismatch".into()),
            S::BadSignature(_) => Error::NotAnArchive,
            S::UnsupportedCompressionMethod(m) => Error::Unsupported(m),
            S::Unsupported(m) => Error::Unsupported(m.into_owned()),
            other => Error::Corrupt(other.to_string()),
        }
    }
}
