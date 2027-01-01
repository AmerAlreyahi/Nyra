// SPDX-License-Identifier: GPL-3.0-or-later
//! The ONE place the app moves a user's files to the OS trash and puts them back (docs/specs/
//! selection.md AC-SEL-5, AC-SEL-6; `clippy.toml` forbids `lucidra_platform::trash::{trash,
//! restore}` anywhere else, so a third trash path cannot appear). Blocking: run on a worker
//! thread (`crate::jobs::blocking`), never on the UI thread. TRASH-1 adds Nyra's own 30-day
//! record here, in these two functions.
use std::path::PathBuf;

use lucidra_platform::fileop::Failure;

mod closed;

pub use self::closed::trash_closed;

/// What the app must follow in the library after an update (the grid and the catalog).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A file left its folder (the OS trash has it).
    Removed(PathBuf),
    /// A file has new contents in its place (a photo turned).
    Edited(PathBuf),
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
            Change::Removed(p)
            | Change::Added(p)
            | Change::Edited(p)
            | Change::Renamed { from: p, .. } => p,
        }
    }
}

/// Each of `paths` to the OS trash, one answer per path, in order.
#[allow(clippy::disallowed_methods)]
pub fn trash_many(paths: Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)> {
    paths
        .into_iter()
        .map(|p| {
            let r = lucidra_platform::trash::trash(&p).map(|m| note_moved(&p, m.handle));
            (p, r)
        })
        .collect()
}

/// The handles the OS gave at the move itself (macOS: `trashItemAtURL`'s result; it cannot list),
/// by original path, until [`find_handles`] takes them for the row `record_trashed` makes.
static MOVED: std::sync::Mutex<Vec<(PathBuf, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());

fn note_moved(path: &std::path::Path, handle: Option<Vec<u8>>) {
    if let Some(h) = handle {
        MOVED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((path.to_path_buf(), h));
    }
}

/// Each of `paths` put back from the OS trash (newest first is the caller's order), the OS trash
/// listed ONCE for all of them (`restore_many`).
#[allow(clippy::disallowed_methods)]
pub fn restore_many(paths: Vec<PathBuf>) -> Vec<(PathBuf, Result<(), Failure>)> {
    let answers = lucidra_platform::trash::restore_many(&paths);
    paths.into_iter().zip(answers).collect()
}

/// A row of Nyra's Trash as the workers need it: its key and the OS handle, when known.
pub type Slot = (lucidra_library::trash::Key, Option<Vec<u8>>);

/// The OS handle of each key, from ONE listing for the batch (rows not found are left out).
#[allow(clippy::disallowed_methods)]
pub fn find_handles(
    keys: Vec<lucidra_library::trash::Key>,
) -> Vec<(lucidra_library::trash::Key, Vec<u8>)> {
    // (the move's own answer first, oldest first: two moves of one path are two rows)
    let mut moved = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let (mut out, mut rest) = (Vec::new(), Vec::new());
    for k in keys {
        match moved.iter().position(|(p, _)| *p == k.0) {
            Some(i) => out.push((k, moved.remove(i).1)),
            None => rest.push(k),
        }
    }
    drop(moved);
    out.extend(listed_handles(rest).unwrap_or_default());
    out
}

/// [`find_handles`], but `None` when the OS trash could not be listed: a key missing from a
/// `Some` is then positively not in the OS trash, and from a `None` it proves nothing.
#[allow(clippy::disallowed_methods)]
fn listed_handles(
    keys: Vec<lucidra_library::trash::Key>,
) -> Option<Vec<(lucidra_library::trash::Key, Vec<u8>)>> {
    let asked: Vec<(PathBuf, i64)> = keys.to_vec();
    let found = lucidra_platform::trash::listing(&asked)?;
    Some(
        keys.into_iter()
            .zip(found)
            .filter_map(|(k, h)| h.map(|h| (k, h)))
            .collect(),
    )
}

fn entry(k: &lucidra_library::trash::Key, h: &[u8]) -> lucidra_platform::trash::Entry {
    lucidra_platform::trash::Entry {
        handle: h.to_vec(),
        path: k.0.clone(),
        at_ms: k.1,
    }
}

/// Puts each row back, one answer per row. A row with a handle is restored by it (no listing); the
/// rest go through `restore_many` (one listing for all of them).
#[allow(clippy::disallowed_methods)]
pub fn restore_rows(rows: Vec<Slot>) -> Vec<(lucidra_library::trash::Key, Result<(), Failure>)> {
    let mut out = Vec::with_capacity(rows.len());
    let mut loose = Vec::new();
    for (k, h) in rows {
        match h {
            Some(h) => {
                let r = lucidra_platform::trash::restore_exact(&[entry(&k, &h)]).remove(0);
                out.push((k, r));
            }
            None => loose.push(k),
        }
    }
    let paths: Vec<PathBuf> = loose.iter().map(|k| k.0.clone()).collect();
    for (k, (_, r)) in loose.into_iter().zip(restore_many(paths)) {
        out.push((k, r));
    }
    out
}

/// THE purge: expiry and Empty Trash delete the OS trash items for good here, and nowhere else.
/// A row with no handle cannot be deleted here, so it is an error and the row stays (never
/// "emptied" while its item may still sit in the OS trash).
#[allow(clippy::disallowed_methods)]
pub fn purge(rows: Vec<Slot>) -> Vec<(lucidra_library::trash::Key, Result<(), Failure>)> {
    rows.into_iter()
        .map(|(k, h)| {
            let r = match h {
                Some(h) => lucidra_platform::trash::purge_exact(&[entry(&k, &h)]).remove(0),
                None => Err(Failure::Failed("no OS trash handle".into())),
            };
            (k, r)
        })
        .collect()
}

/// What one reconcile found (docs/specs/trash.md "Reconcile and expiry").
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Sweep {
    /// Rows to forget: restored or emptied outside Nyra, or purged now.
    pub drop: Vec<lucidra_library::trash::Key>,
    /// Handles learned for rows that had none.
    pub handles: Vec<(lucidra_library::trash::Key, Vec<u8>)>,
    /// How many items were deleted for good (expired).
    pub purged: usize,
    /// Rows kept because their trash is out of reach (an unplugged drive, a denial).
    pub offline: Vec<lucidra_library::trash::Key>,
}

/// Reconciles `rows` with the OS trash and deletes what is older than 30 days: on a worker, one
/// pass, never on a timer. What it could not see is kept, never dropped.
#[allow(clippy::disallowed_methods)]
pub fn sweep(rows: Vec<lucidra_library::trash::Row>, now_ms: i64) -> Sweep {
    use lucidra_platform::trash::{Where, state};
    let mut out = Sweep::default();
    let mut unknown = Vec::new();
    for r in rows {
        let expired = now_ms >= r.key.1 + lucidra_library::trash::KEEP_MS;
        match &r.handle {
            Some(h) => match state(h) {
                Where::InTrash if expired => {
                    if purge(vec![(r.key.clone(), Some(h.clone()))])[0].1.is_ok() {
                        out.purged += 1;
                        out.drop.push(r.key);
                    }
                }
                Where::InTrash => {}
                Where::Gone => out.drop.push(r.key),
                Where::Unreachable | Where::Denied => out.offline.push(r.key),
            },
            // (it is back where it was; asked only here: a look at the disk for every row is slow on Windows)
            None if std::fs::symlink_metadata(&r.key.0).is_ok() => out.drop.push(r.key),
            None => unknown.push(r.key),
        }
    }
    if !unknown.is_empty() {
        // A row is dropped only when the OS trash was listed and the item is positively not in
        // it: no listing (an error, macOS) or a folder that is not there (an unplugged drive)
        // proves nothing, and the row stays.
        if let Some(found) = listed_handles(unknown.clone()) {
            for k in unknown {
                match found.iter().find(|(f, _)| *f == k) {
                    Some((_, h)) => out.handles.push((k, h.clone())),
                    None if k.0.parent().is_some_and(std::path::Path::exists) => out.drop.push(k),
                    None => out.offline.push(k),
                }
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
