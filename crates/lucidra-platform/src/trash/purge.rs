// SPDX-License-Identifier: GPL-3.0-or-later
//! The ONE place a trashed file is deleted for good (docs/specs/trash.md AC-TRASH-5): expiry and
//! Empty Trash both end here. It acts only on a handle that is inside an OS trash folder, so it
//! can never reach a user's file.
use super::handle::Entry;
use crate::fileop::Failure;

/// Whether `handle` names an item inside an OS trash folder.
pub fn inside_a_trash(handle: &[u8]) -> bool {
    let s = String::from_utf8_lossy(handle)
        .to_lowercase()
        .replace('\\', "/");
    s.contains("/$recycle.bin/")
        || (s.contains("/trash/info/") && s.ends_with(".trashinfo"))
        || (s.contains(".trash-") && s.contains("/info/") && s.ends_with(".trashinfo"))
        // macOS: `~/.Trash/<name>` and `/Volumes/X/.Trashes/<uid>/<name>`
        || s.contains("/.trash/")
        || s.contains("/.trashes/")
}

/// Deletes each entry's OS trash item for good. A handle outside a trash is refused. An item
/// that is already gone is `Ok` (the row just goes). What could not be deleted (macOS privacy
/// protection, an unreachable trash) is an `Err`: the caller keeps the row and says so.
pub fn purge_exact(entries: &[Entry]) -> Vec<Result<(), Failure>> {
    entries.iter().map(one).collect()
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
fn one(e: &Entry) -> Result<(), Failure> {
    if !inside_a_trash(&e.handle) {
        return Err(Failure::UnsafePath);
    }
    if super::handle::state(&e.handle) == super::handle::Where::Gone {
        return Ok(());
    }
    ::trash::os_limited::purge_all([super::handle::item_of(e)]).map_err(|er| super::failure(&er))
}

#[cfg(target_os = "macos")]
fn one(e: &Entry) -> Result<(), Failure> {
    use super::handle::{Where, state};
    if !inside_a_trash(&e.handle) {
        return Err(Failure::UnsafePath);
    }
    match state(&e.handle) {
        Where::Gone => Ok(()),
        // (privacy protection / no drive: the item stays, so the row stays too)
        Where::Denied => Err(Failure::Denied),
        Where::Unreachable => Err(Failure::NoTrash),
        Where::InTrash => {
            let p = std::path::PathBuf::from(String::from_utf8_lossy(&e.handle).into_owned());
            match std::fs::remove_file(&p) {
                r => r.map_err(|er| Failure::of_io(&er)),
            }
        }
    }
}
