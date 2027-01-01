// SPDX-License-Identifier: GPL-3.0-or-later
//! Move a file to the OS trash (Recycle Bin, Trash, the freedesktop trash) and put it back
//! (AGENTS rule 6: a user's file is never deleted, only moved to the trash, only on the user's
//! own action). Blocking: call from a worker thread.
//!
//! Nothing here removes a file (a test greps this folder for it): the `trash` crate moves, and
//! putting back is a move out of the trash.
use std::path::Path;

use crate::fileop::Failure;

mod handle;
mod purge;

pub use self::handle::{Entry, Where, handles, listing, restore_exact, state};
pub use self::purge::purge_exact;

/// A file that went to the OS trash: when (unix ms, right after the move), how big it was, and the
/// OS handle when the move told it (Windows and Linux learn it from one `handles` listing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    pub at_ms: i64,
    pub size: u64,
    pub handle: Option<Vec<u8>>,
}

/// Moves `path` to the OS trash.
pub fn trash(path: &Path) -> Result<Moved, Failure> {
    let size = std::fs::symlink_metadata(path)
        .map_err(|e| Failure::of_io(&e))?
        .len();
    let handle = delete(path)?;
    let at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    Ok(Moved {
        at_ms,
        size,
        handle,
    })
}

/// The OS trash call: the handle of the item when the OS says (macOS: the URL
/// `trashItemAtURL:resultingItemURL:error:` returns), else `None`.
#[cfg(target_os = "macos")]
fn delete(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    use ::trash::macos::{DeleteMethod, TrashContextExtMacos};
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let Some(utf8) = path.to_str() else {
        // (a name that is not UTF-8 cannot make an NSURL: the crate's call, no handle)
        let mut ctx = ::trash::TrashContext::default();
        ctx.set_delete_method(DeleteMethod::NsFileManager);
        ctx.delete(path).map_err(|e| failure(&e))?;
        return Ok(None);
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(utf8));
    let mut out = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut out))
        .map_err(|e| Failure::Failed(e.localizedDescription().to_string()))?;
    Ok(out
        .and_then(|u| u.path())
        .map(|p| p.to_string().into_bytes()))
}

#[cfg(not(target_os = "macos"))]
fn delete(path: &Path) -> Result<Option<Vec<u8>>, Failure> {
    ::trash::delete(path).map_err(|e| failure(&e))?;
    Ok(None)
}

/// Puts the newest trashed file that came from `path` back at `path`. `Exists` when something
/// has taken the place since (nothing is replaced), `Missing` when the trash no longer holds it
/// (emptied, or restored from there by hand).
#[allow(clippy::disallowed_methods)]
pub fn restore(path: &Path) -> Result<(), Failure> {
    restore_many(&[path.to_path_buf()]).remove(0)
}

/// Puts each of `paths` back (as [`restore`]), listing the OS trash ONCE for all of them: N
/// restores are one listing plus N moves, not N listings (a listing walks the whole trash).
/// One answer per path, in order.
pub fn restore_many(paths: &[std::path::PathBuf]) -> Vec<Result<(), Failure>> {
    imp::restore_many(paths)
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
            // COPYENGINE_E_SHARING_VIOLATION_SRC: what the shell says of a file that is open
            (true, c) if c as u32 == 0x8027_0027 => Failure::InUse,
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

    /// `path` with its folder resolved (links, 8.3 short names, case) and without the `\\?\` prefix
    /// Windows' `canonicalize` adds: the crate files an item under the folder's canonical name, and
    /// the user's path may run through a link or a short name. Compared as lower case on Windows.
    pub(super) fn canonical_spelling(path: &Path) -> std::path::PathBuf {
        let p = path
            .parent()
            .and_then(|p| p.canonicalize().ok())
            .zip(path.file_name())
            .map(|(p, n)| p.join(n))
            .unwrap_or_else(|| path.to_path_buf());
        verbatim_free(p)
    }

    #[cfg(windows)]
    fn verbatim_free(p: std::path::PathBuf) -> std::path::PathBuf {
        let s = p.to_string_lossy();
        match s.strip_prefix(r"\\?\UNC\") {
            Some(r) => format!(r"\\{r}").to_lowercase(),
            None => s.strip_prefix(r"\\?\").unwrap_or(&s).to_lowercase(),
        }
        .into()
    }

    #[cfg(not(windows))]
    fn verbatim_free(p: std::path::PathBuf) -> std::path::PathBuf {
        p
    }

    pub fn restore_many(paths: &[std::path::PathBuf]) -> Vec<Result<(), Failure>> {
        // ponytail: look, then restore: on Windows the crate's restore is a shell move
        // (MoveItem with FOF_NOCONFIRMATION) that could replace a file another program made at
        // `path` after the check below; the crate offers no no-replace flag. Close it with our own
        // IFileOperation call without the replace flag when a real case shows up.
        // (the listing is made once, and only when a path needs it)
        let mut all: Option<Result<Vec<::trash::TrashItem>, Failure>> = None;
        paths
            .iter()
            .map(|path| {
                if std::fs::symlink_metadata(path).is_ok() {
                    return Err(Failure::Exists);
                }
                let want = canonical_spelling(path);
                let held = all
                    .get_or_insert_with(|| list().map_err(|e| failure(&e)))
                    .as_ref()
                    .map_err(Clone::clone)?;
                // (the same path may be in the trash twice: the newest; without a deletion time
                // — the freedesktop backend gives none — the .trashinfo file's own time says which)
                let item = held
                    .iter()
                    .filter(|i| i.original_path().file_name() == path.file_name())
                    .filter(|i| canonical_spelling(&i.original_path()) == want)
                    .max_by_key(|i| {
                        let made = std::fs::metadata(&i.id).and_then(|m| m.modified()).ok();
                        (i.time_deleted, made)
                    })
                    .cloned()
                    .ok_or(Failure::Missing)?;
                restore_all([item]).map_err(|e| failure(&e))
            })
            .collect()
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Failure;

    // ponytail: the `trash` crate cannot list or restore on macOS, and it drops the URL
    // `trashItemAtURL:resultingItemURL:` returns, so the exact item is unknown. Guessing a file
    // in ~/.Trash by name or time could put back the wrong one, so Undo says "open the Trash"
    // instead (`Failure::NoRestore`). Upgrade: call NSFileManager through objc2-foundation
    // (already in the tree), keep the resulting URL with the Undo entry, and move exactly that
    // item back (refusing when `path` is taken); needs a Mac to prove.
    pub fn restore_many(paths: &[std::path::PathBuf]) -> Vec<Result<(), Failure>> {
        paths.iter().map(|_| Err(Failure::NoRestore)).collect()
    }
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod tests;
