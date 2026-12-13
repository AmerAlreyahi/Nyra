// SPDX-License-Identifier: GPL-3.0-or-later
//! Move a file to the OS trash (Recycle Bin, Trash, the freedesktop trash) and put it back
//! (AGENTS rule 6: a user's file is never deleted, only moved to the trash, only on the user's
//! own action). Blocking: call from a worker thread.
//!
//! Nothing here removes a file (a test greps this folder for it): the `trash` crate moves, and
//! putting back is a move out of the trash.
use std::path::Path;

use crate::fileop::Failure;

/// Moves `path` to the OS trash.
pub fn trash(path: &Path) -> Result<(), Failure> {
    std::fs::symlink_metadata(path).map_err(|e| Failure::of_io(&e))?;
    delete(path).map_err(|e| failure(&e))
}

/// The OS trash call. macOS: `NSFileManager.trashItemAtURL`, not the default Finder script (no
/// Automation permission, no Finder sound, paths need not be UTF-8).
#[cfg(target_os = "macos")]
fn delete(path: &Path) -> Result<(), ::trash::Error> {
    use ::trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut ctx = ::trash::TrashContext::default();
    ctx.set_delete_method(DeleteMethod::NsFileManager);
    ctx.delete(path)
}

#[cfg(not(target_os = "macos"))]
fn delete(path: &Path) -> Result<(), ::trash::Error> {
    ::trash::delete(path)
}

/// Puts the newest trashed file that came from `path` back at `path`. `Exists` when something
/// has taken the place since (nothing is replaced), `Missing` when the trash no longer holds it
/// (emptied, or restored from there by hand).
pub fn restore(path: &Path) -> Result<(), Failure> {
    imp::restore(path)
}

fn failure(e: &::trash::Error) -> Failure {
    use ::trash::Error as E;
    match e {
        E::RestoreCollision { .. } | E::RestoreTwins { .. } => Failure::Exists,
        #[cfg(all(unix, not(target_os = "macos")))]
        E::FileSystem { source, .. } => Failure::of_io(source),
        E::Os { code, description } => match (cfg!(windows), *code) {
            // ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
            (true, 32 | 33) => Failure::InUse,
            _ => Failure::Failed(description.clone()),
        },
        // freedesktop: no trash directory could be made on the file's drive
        E::Unknown { description } if description.contains("rash") => Failure::NoTrash,
        other => Failure::Failed(other.to_string()),
    }
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod imp {
    use super::{Failure, Path, failure};
    use ::trash::os_limited::{list, restore_all};

    pub fn restore(path: &Path) -> Result<(), Failure> {
        if std::fs::symlink_metadata(path).is_ok() {
            return Err(Failure::Exists);
        }
        // the crate files an item under its canonical folder: ask by that, as the user's path may
        // run through a link
        let want = path
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .zip(path.file_name())
            .map(|(p, n)| p.join(n))
            .unwrap_or_else(|| path.to_path_buf());
        // ponytail: look, then restore: on Windows the crate's restore is a shell move
        // (MoveItem with FOF_NOCONFIRMATION) that could replace a file another program made at
        // `path` after the check above; the crate offers no no-replace flag. Close it with our own
        // IFileOperation call without the replace flag when a real case shows up.
        let all = list().map_err(|e| failure(&e))?;
        // (the same path may be in the trash twice: the newest; without a deletion time — the
        // freedesktop backend gives none — the .trashinfo file's own time says which)
        let item = all
            .into_iter()
            .filter(|i| i.original_path() == want)
            .max_by_key(|i| {
                let made = std::fs::metadata(&i.id).and_then(|m| m.modified()).ok();
                (i.time_deleted, made)
            })
            .ok_or(Failure::Missing)?;
        restore_all([item]).map_err(|e| failure(&e))
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::{Failure, Path};

    // ponytail: the `trash` crate cannot list or restore on macOS, and it drops the URL
    // `trashItemAtURL:resultingItemURL:` returns, so the exact item is unknown. Guessing a file
    // in ~/.Trash by name or time could put back the wrong one, so Undo says "open the Trash"
    // instead (`Failure::NoRestore`). Upgrade: call NSFileManager through objc2-foundation
    // (already in the tree), keep the resulting URL with the Undo entry, and move exactly that
    // item back (refusing when `path` is taken); needs a Mac to prove.
    pub fn restore(_path: &Path) -> Result<(), Failure> {
        Err(Failure::NoRestore)
    }
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod tests;
