// SPDX-License-Identifier: GPL-3.0-or-later
//! The blocking work of Del, Undo and F2: plain functions that touch the disk and answer with
//! the `Done` the Viewer reads. They run on a thread of their own (`Viewer::spawn`), never on the
//! UI thread; tests call them directly on real files.
use std::path::PathBuf;

use lucidra_platform::{rename, trash};

use super::Done;

/// `path` to the OS trash.
pub fn trash(path: PathBuf) -> Done {
    let result = trash::trash(&path);
    Done::Trashed { path, result }
}

/// Each `(path, place)` put back from the OS trash, in the order given (newest trash first).
pub fn restore(each: Vec<(PathBuf, usize)>) -> Done {
    Done::Restored(
        each.into_iter()
            .map(|(path, at)| {
                let result = trash::restore(&path);
                (path, at, result)
            })
            .collect(),
    )
}

/// `from` named `name` in its folder.
pub fn rename(from: PathBuf, name: String, undo: bool) -> Done {
    let result = rename::rename(&from, &name);
    Done::Renamed { from, result, undo }
}

/// An Undo of a rename: `current` gets the exact old path back (not UTF-8 safe names too).
pub fn rename_back(current: PathBuf, old: PathBuf) -> Done {
    let result = rename::rename_back(&current, &old);
    Done::Renamed {
        from: current,
        result,
        undo: true,
    }
}
