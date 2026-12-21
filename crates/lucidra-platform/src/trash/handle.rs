// SPDX-License-Identifier: GPL-3.0-or-later
//! The OS trash handle of a file Nyra trashed (docs/specs/trash.md): learned from one listing,
//! used to restore exactly that item without listing again, and to ask whether it is still there.
use std::path::PathBuf;

use crate::fileop::Failure;

/// What a restore or a purge acts on: the handle, where the file was, when it was trashed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub handle: Vec<u8>,
    pub path: PathBuf,
    pub at_ms: i64,
}

/// Whether a handle's item is still in the OS trash.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    InTrash,
    Gone,
    /// The trash lives on a drive that is not there now: keep the row, never drop it.
    Unreachable,
    /// The OS refused to say (privacy protection): keep the row, never drop it.
    Denied,
}

/// The handle of each `(original path, time)` in the OS trash, from ONE listing for the batch
/// (the newest item of that path at or after the time). `None`: not found (or macOS: no listing).
pub fn handles(paths: &[(PathBuf, i64)]) -> Vec<Option<Vec<u8>>> {
    listing(paths).unwrap_or_else(|| paths.iter().map(|_| None).collect())
}

/// [`handles`], but `None` when the OS trash could not be listed (an error, or macOS, which
/// cannot): then a path "not found" means nothing, and no row may be dropped for it. In a `Some`,
/// a `None` entry is an item the listing positively does not have.
pub fn listing(paths: &[(PathBuf, i64)]) -> Option<Vec<Option<Vec<u8>>>> {
    imp::handles(paths)
}

/// Puts each entry back by its handle: no listing. Never replaces (`Exists`), makes a missing
/// folder.
pub fn restore_exact(entries: &[Entry]) -> Vec<Result<(), Failure>> {
    entries.iter().map(imp::restore_one).collect()
}

/// Whether `handle` is still in the OS trash.
pub fn state(handle: &[u8]) -> Where {
    imp::state(handle)
}

#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn to_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    s.as_bytes().to_vec()
}
#[cfg(all(unix, not(target_os = "macos")))]
pub(super) fn from_bytes(b: &[u8]) -> std::ffi::OsString {
    use std::os::unix::ffi::OsStringExt;
    std::ffi::OsString::from_vec(b.to_vec())
}
// ponytail: a Windows handle is a UTF-8 string (the parsing name); a lossy one would not match.
#[cfg(windows)]
pub(super) fn to_bytes(s: &std::ffi::OsStr) -> Vec<u8> {
    s.to_string_lossy().into_owned().into_bytes()
}
#[cfg(windows)]
pub(super) fn from_bytes(b: &[u8]) -> std::ffi::OsString {
    String::from_utf8_lossy(b).into_owned().into()
}

/// `path` as the trash crate files it (folder resolved) compared per platform.
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod imp {
    use ::trash::TrashItem;
    use ::trash::os_limited::{list, restore_all};

    use std::path::Path;

    use super::{Entry, Failure, PathBuf, Where, from_bytes, to_bytes};
    use crate::trash::failure;
    use crate::trash::imp::canonical_spelling;

    pub fn handles(paths: &[(PathBuf, i64)]) -> Option<Vec<Option<Vec<u8>>>> {
        let all: Vec<_> = list()
            .ok()?
            .into_iter()
            .map(|i| (canonical_spelling(&i.original_path()), i))
            .collect();
        // (an item answers one row: two rows of one path never get the same handle)
        let mut taken = std::collections::HashSet::new();
        Some(
            paths
                .iter()
                .map(|(p, at)| {
                    // (the spelling the OS filed it under, not the user's: links, short names, case)
                    let want = canonical_spelling(p);
                    let best = all
                        .iter()
                        .filter(|(o, i)| *o == want && !taken.contains(&i.id))
                        .map(|(_, i)| i)
                        // (the same path trashed twice: the one deleted in that second, else the nearest; the OS says whole seconds)
                        .min_by_key(|i| (i.time_deleted - at / 1000).abs())?;
                    taken.insert(best.id.clone());
                    Some(to_bytes(&best.id))
                })
                .collect(),
        )
    }

    fn item(e: &Entry) -> TrashItem {
        TrashItem {
            id: from_bytes(&e.handle),
            name: e.path.file_name().unwrap_or_default().to_os_string(),
            original_parent: e.path.parent().map(Path::to_path_buf).unwrap_or_default(),
            time_deleted: e.at_ms / 1000,
        }
    }

    pub fn restore_one(e: &Entry) -> Result<(), Failure> {
        if std::fs::symlink_metadata(&e.path).is_ok() {
            return Err(Failure::Exists);
        }
        if let Some(parent) = e.path.parent() {
            std::fs::create_dir_all(parent).map_err(|er| Failure::of_io(&er))?;
        }
        restore_all([item(e)]).map_err(|er| failure(&er))
    }

    /// The item's data: Linux `Trash/info/<n>.trashinfo` → `Trash/files/<n>`; Windows the handle.
    fn data(handle: &Path) -> PathBuf {
        #[cfg(windows)]
        {
            handle.to_path_buf()
        }
        #[cfg(not(windows))]
        {
            let name = handle.file_stem().unwrap_or_default();
            handle
                .parent()
                .and_then(Path::parent)
                .map(|t| t.join("files").join(name))
                .unwrap_or_default()
        }
    }

    pub fn state(handle: &[u8]) -> Where {
        let h = PathBuf::from(from_bytes(handle));
        let d = data(&h);
        match std::fs::symlink_metadata(&d) {
            Ok(_) => Where::InTrash,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Where::Denied,
            Err(_) => {
                // (the trash folder itself missing: an unplugged drive)
                let root = d.parent().and_then(Path::parent);
                match root.is_some_and(|r| !r.exists()) {
                    true => Where::Unreachable,
                    false => Where::Gone,
                }
            }
        }
    }

    pub fn item_of(e: &Entry) -> TrashItem {
        item(e)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::Path;

    use super::{Entry, Failure, PathBuf, Where};

    // macOS: the handle is the path `trashItemAtURL:resultingItemURL:` returned (`~/.Trash/<name>`,
    // `/Volumes/X/.Trashes/<uid>/<name>`). The crate cannot list, so a row without one stays
    // without; restore moves the item back (never replacing). Since 10.15 `~/.Trash` is privacy
    // protected: a refusal is `Denied`, and the page then shows the item in Finder.
    pub fn handles(_: &[(PathBuf, i64)]) -> Option<Vec<Option<Vec<u8>>>> {
        None
    }

    pub fn restore_one(e: &Entry) -> Result<(), Failure> {
        let handle = PathBuf::from(String::from_utf8_lossy(&e.handle).into_owned());
        if std::fs::symlink_metadata(&e.path).is_ok() {
            return Err(Failure::Exists);
        }
        if let Some(parent) = e.path.parent() {
            std::fs::create_dir_all(parent).map_err(|er| Failure::of_io(&er))?;
        }
        crate::rename::rename_back(&handle, &e.path).map(|_| ())
    }

    pub fn state(handle: &[u8]) -> Where {
        let h = Path::new(std::str::from_utf8(handle).unwrap_or(""));
        match std::fs::symlink_metadata(h) {
            Ok(_) => Where::InTrash,
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Where::Denied,
            Err(_) => Where::Gone,
        }
    }
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
pub(super) use imp::item_of;
