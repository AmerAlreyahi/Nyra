// SPDX-License-Identifier: GPL-3.0-or-later
//! The ONE place the app moves a user's files to the OS trash and puts them back (docs/specs/
//! selection.md AC-SEL-5, AC-SEL-6; `clippy.toml` forbids `lucidra_platform::trash::{trash,
//! restore}` anywhere else, so a third trash path cannot appear). Blocking: run on a worker
//! thread (`crate::jobs::blocking`), never on the UI thread. TRASH-1 adds Nyra's own 30-day
//! record here, in these two functions.
use std::path::PathBuf;

use lucidra_platform::fileop::Failure;

/// What the app must follow in the library after an update (the grid and the catalog).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A file left its folder (the OS trash has it).
    Removed(PathBuf),
    /// A file came back.
    Added(PathBuf),
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
}

impl Change {
    /// The path the change is about (where the library looks for its root).
    pub fn path(&self) -> &std::path::Path {
        match self {
            Change::Removed(p) | Change::Added(p) | Change::Renamed { from: p, .. } => p,
        }
    }
}

/// Each of `paths` to the OS trash, one answer per path, in order.
#[allow(clippy::disallowed_methods)]
pub fn trash_many(paths: Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)> {
    paths
        .into_iter()
        .map(|p| {
            let r = lucidra_platform::trash::trash(&p);
            (p, r)
        })
        .collect()
}

/// Each of `paths` put back from the OS trash (newest first is the caller's order), the OS trash
/// listed ONCE for all of them (`restore_many`).
#[allow(clippy::disallowed_methods)]
pub fn restore_many(paths: Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)> {
    let answers = lucidra_platform::trash::restore_many(&paths);
    paths.into_iter().zip(answers).collect()
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
