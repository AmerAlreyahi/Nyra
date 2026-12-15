// SPDX-License-Identifier: GPL-3.0-or-later
//! How a file operation of the user's (rename, move to the trash, put back) can fail, in the
//! few cases the app tells apart (each has a friendly line, EN + AR). Shared by `rename`, `trash`
//! and `names` so every caller maps the OS's words once.
use crate::names::Refusal;

/// Why an operation changed nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The new name is not allowed ([`crate::names::check`]).
    Name(Refusal),
    /// The file is gone.
    Missing,
    /// Something is already there (the new name, or the place to put a file back).
    Exists,
    /// Not allowed: a read-only folder or file, no permission.
    Denied,
    /// Another program has the file open (Windows' sharing violation).
    InUse,
    /// This drive has no trash to move the file to.
    NoTrash,
    /// This OS gives no way to put a trashed file back from the app (macOS): open the Trash.
    NoRestore,
    /// This desktop has no way to do it from the app (a wallpaper on a Linux desktop Lucidra does not
    /// know).
    Unsupported,
    /// The picture's path has a character this desktop's tool cannot take (Sway's `'`, `$`, backtick).
    UnsafePath,
    /// Anything else; the OS's words, for the log only.
    Failed(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Failed(why) => f.write_str(why),
            other => write!(f, "{other:?}"),
        }
    }
}

impl Failure {
    /// An I/O error as a failure (Windows 32 / 33: the file is in use).
    pub fn of_io(e: &std::io::Error) -> Failure {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::NotFound => Failure::Missing,
            K::AlreadyExists => Failure::Exists,
            K::PermissionDenied | K::ReadOnlyFilesystem => Failure::Denied,
            _ if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) => Failure::InUse,
            _ => Failure::Failed(e.to_string()),
        }
    }
}
