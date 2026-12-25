// SPDX-License-Identifier: GPL-3.0-or-later
//! One error for the whole updater. [`Error::check`] names the check that refused, which the
//! self-test prints and AC-UPD-2 matches on.
use std::fmt;

#[derive(Debug)]
pub enum Error {
    /// No route / connection refused / timeout: the device is offline.
    Offline(String),
    /// The server answered with a status we do not accept.
    Http(u16),
    /// A file operation failed.
    Io(std::io::Error),
    /// A verification check refused; the string names the check (see [`Error::check`]).
    Refused(&'static str),
    /// The manifest is not valid JSON of the expected shape.
    Manifest(String),
    /// The download ended early (kept as a `.part` for the next try).
    Truncated,
    /// The user paused the download (the `.part` is kept).
    Cancelled,
    /// The install folder or file cannot be written: notify only.
    NotWritable,
    /// This channel cannot be applied on this OS (or at all: Store, unmanaged).
    Unsupported(&'static str),
    /// An installer ran and failed (Setup's exit code, a swap step that was rolled back).
    ApplyFailed(String),
}

impl Error {
    /// The name of the check that refused, for logs and the self-test.
    pub fn check(&self) -> &'static str {
        match self {
            Error::Refused(c) => c,
            Error::Manifest(_) => "manifest",
            Error::Offline(_) => "offline",
            Error::Http(_) => "http",
            Error::Truncated => "truncated",
            Error::Cancelled => "cancelled",
            Error::NotWritable => "not-writable",
            Error::Unsupported(_) => "unsupported",
            Error::ApplyFailed(_) => "apply",
            Error::Io(_) => "io",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Offline(e) => write!(f, "offline: {e}"),
            Error::Http(s) => write!(f, "the server answered {s}"),
            Error::Io(e) => write!(f, "{e}"),
            Error::Refused(c) => write!(f, "refused by the check '{c}'"),
            Error::Manifest(e) => write!(f, "the manifest is not valid: {e}"),
            Error::Truncated => write!(f, "the download ended early"),
            Error::Cancelled => write!(f, "the download was paused"),
            Error::NotWritable => write!(f, "the install location is not writable"),
            Error::Unsupported(w) => write!(f, "not supported here: {w}"),
            Error::ApplyFailed(e) => write!(f, "the update did not install: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        Error::Io(e)
    }
}
