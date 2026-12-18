// SPDX-License-Identifier: GPL-3.0-or-later
//! Nyra's own 30-day Trash (docs/specs/trash.md): one row per file Nyra moved to the OS trash. The
//! row is the key to restore it (the OS handle), to expire it, and to show it on the Trash page.
//! Writes go through the writer thread (`Cmd::Trash` and friends); nothing here touches a file.
use std::path::PathBuf;

use crate::ident::Id;
use crate::kind::Kind;

mod read;
pub use read::rows as list_rows;
mod write;

/// How long a row waits before its OS trash item is deleted for good (fixed, no setting).
pub const KEEP_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// The longest a reconcile waits when nothing else asks for one (a day, in unix ms).
pub const SWEEP_EVERY: i64 = KEEP_MS / 30;

pub const MIGRATION: &str = r#"
    CREATE TABLE trash(
        id INTEGER PRIMARY KEY,
        asset_id TEXT REFERENCES assets(id) ON DELETE CASCADE,
        path BLOB NOT NULL,
        size INT NOT NULL,
        trashed_at INT NOT NULL,
        handle BLOB,
        UNIQUE(path, trashed_at));
    CREATE INDEX trash_at ON trash(trashed_at);
"#;

/// A row's key everywhere in the app: the original path and the time of the move (unix ms).
pub type Key = (PathBuf, i64);

/// A file that was moved to the OS trash.
#[derive(Debug, Clone, PartialEq)]
pub struct New {
    pub path: PathBuf,
    /// The library item it was (`None`: not a library file).
    pub asset: Option<Id>,
    pub size: u64,
    pub at_ms: i64,
    /// The OS trash handle, when the move told it.
    pub handle: Option<Vec<u8>>,
}

/// What the page and the counts show of the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    pub count: u64,
    pub bytes: u64,
}

/// A row for the page, joined with what the catalog knows of the item.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub key: Key,
    pub asset: Option<Id>,
    pub size: u64,
    pub handle: Option<Vec<u8>>,
    pub kind: Option<Kind>,
    pub duration_ms: Option<u32>,
    pub content_id: Option<Id>,
}

/// Rows whose item must not be purged or forgotten: it is in Nyra's Trash. One predicate for
/// `identity::purge` and `forget_missing`.
pub const KEPT_BY_TRASH: &str = "id NOT IN (SELECT asset_id FROM trash WHERE asset_id IS NOT NULL)";

#[cfg(test)]
#[path = "../trash_tests.rs"]
mod tests;
