// SPDX-License-Identifier: GPL-3.0-or-later
//! Move to Trash for a file the Player has just closed (docs/specs/trash-rename.md AC-TR-6).
use std::path::PathBuf;

use lucidra_platform::fileop::Failure;

use super::trash_many;

/// How often a file that was just closed is tried again, and how long after each try.
const TRIES: u32 = 20;
const TRY_AGAIN: std::time::Duration = std::time::Duration::from_millis(150);

/// [`trash_many`] for files the Player has just let go of: the engine closes its file on a thread of
/// its own, and Windows refuses to move one that is still open, so that answer is asked again for a
/// few seconds before it is the user's to read.
pub fn trash_closed(paths: Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)> {
    again(paths, trash_many)
}

pub(super) fn again(
    paths: Vec<PathBuf>,
    mut trash: impl FnMut(Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)>,
) -> Vec<(PathBuf, Result<(), Failure>)> {
    let mut out = trash(paths);
    for _ in 0..TRIES {
        let held = |r: &Result<(), Failure>| matches!(r, Err(Failure::InUse));
        let open: Vec<PathBuf> = (out.iter().filter(|(_, r)| held(r)))
            .map(|(p, _)| p.clone())
            .collect();
        if open.is_empty() {
            break;
        }
        std::thread::sleep(TRY_AGAIN);
        for (p, r) in trash(open) {
            if let Some(slot) = out.iter_mut().find(|(o, old)| *o == p && held(old)) {
                slot.1 = r;
            }
        }
    }
    out
}
