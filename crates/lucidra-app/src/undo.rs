// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's ONE Undo stack for Move to Trash (docs/specs/selection.md AC-SEL-6, ADR 0023 §11):
//! the grids and the Viewer push every trashed file here, so a delete in the Viewer stays
//! undoable after it closes and a second Undo never appears. The toast is stacked ("7 moved to
//! Trash ˄ Undo all ✕", two lighter plates above it); ˄ opens the newest five as separate
//! toasts, each with its own Undo. The Viewer's renames and wallpapers keep the Viewer's own
//! Undo for now (they are not trashes).
//!
//! One part per file (ADR 0019): this file is the stack (pure, tested without a window),
//! `update` its messages and the restore job, `view` the toast.
use std::path::PathBuf;
use std::time::Instant;

use lucidra_library::ident::Id;

mod update;
pub mod view;

pub use self::update::Msg;
use crate::select::Target;

/// The files shown as separate toasts when the list is open.
pub const LIST: usize = 5;

/// One trashed file Undo can put back.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The batch it was trashed in (Ctrl/Cmd+Z puts back the last batch).
    pub batch: u32,
    pub path: PathBuf,
    /// Its asset (the toast shows its thumbnail while the picture is still in memory).
    pub asset: Option<Id>,
    pub name: String,
    /// The place it had in the Viewer's list.
    pub at: usize,
    /// When it was moved (unix ms): with the path, its row in Nyra's Trash.
    pub at_ms: i64,
    /// The OS trash handle once the one listing found it (Undo then restores with no listing).
    pub handle: Option<Vec<u8>>,
}

#[derive(Debug, Default)]
pub struct Stack {
    /// Oldest first.
    entries: Vec<Entry>,
    next: u32,
    /// The list of the newest [`LIST`] is open.
    pub open: bool,
    /// The pointer is over the toast: it stays.
    pub hovered: bool,
    /// When the last file was trashed.
    since: Option<Instant>,
}

impl Stack {
    /// `files` trashed together: one batch.
    pub fn push_batch(&mut self, files: Vec<Target>, now: Instant) {
        if files.is_empty() {
            return;
        }
        let batch = self.next;
        self.next += 1;
        self.entries.extend(files.into_iter().map(|t| Entry {
            batch,
            path: t.path,
            asset: t.asset,
            name: t.name,
            at: t.at,
            at_ms: t.at_ms,
            handle: None,
        }));
        self.since = Some(now);
    }

    /// The toast shows (something can be put back).
    pub fn live(&self) -> bool {
        !self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The newest `n` (at most), oldest first: the list's order, the newest next to the toast.
    pub fn newest(&self, n: usize) -> &[Entry] {
        &self.entries[self.entries.len().saturating_sub(n)..]
    }

    /// The toast goes 8 s after the last delete, but not while the list is open or the pointer is
    /// over it. `true` when it went.
    pub fn tick(&mut self, now: Instant) -> bool {
        let gone = !self.open
            && !self.hovered
            && self.since.is_some_and(|at| {
                now.saturating_duration_since(at) >= crate::viewer::files::UNDO_FOR
            });
        if gone {
            self.close();
        }
        gone
    }

    /// The toast's clock starts again (the pointer left it).
    pub fn touch(&mut self, now: Instant) {
        if self.live() {
            self.since = Some(now);
        }
    }

    /// ✕: the toast closes; the files stay in the OS trash.
    pub fn close(&mut self) {
        *self = Stack {
            next: self.next,
            ..Stack::default()
        };
    }

    /// Takes the entry for `path` off the stack (its own Undo). The list never stays open over
    /// nothing, and the toast's clock starts again.
    pub fn take_one(&mut self, path: &std::path::Path, now: Instant) -> Option<Entry> {
        let i = self.entries.iter().position(|e| e.path == path)?;
        let e = self.entries.remove(i);
        self.after(now);
        Some(e)
    }

    /// Takes the last batch (Ctrl/Cmd+Z), newest first.
    pub fn take_last_batch(&mut self, now: Instant) -> Vec<Entry> {
        let Some(batch) = self.entries.last().map(|e| e.batch) else {
            return vec![];
        };
        let from = self
            .entries
            .iter()
            .rposition(|e| e.batch != batch)
            .map_or(0, |i| i + 1);
        let mut out = self.entries.split_off(from);
        out.reverse();
        self.after(now);
        out
    }

    /// Handles found for entries (by path and time).
    pub fn set_handles(&mut self, found: &[((PathBuf, i64), Vec<u8>)]) {
        for e in &mut self.entries {
            if let Some((_, h)) = found.iter().find(|(k, _)| k.0 == e.path && k.1 == e.at_ms) {
                e.handle = Some(h.clone());
            }
        }
    }

    /// Drops the entries for these paths (restored from the Trash page).
    pub fn forget_paths<'a>(&mut self, paths: impl Iterator<Item = &'a std::path::Path>) {
        let gone: Vec<&std::path::Path> = paths.collect();
        self.entries.retain(|e| !gone.contains(&e.path.as_path()));
        if self.entries.is_empty() {
            self.close();
        }
    }

    /// Takes everything (Undo all), newest first.
    pub fn take_all(&mut self) -> Vec<Entry> {
        let mut out = std::mem::take(&mut self.entries);
        out.reverse();
        self.close();
        out
    }

    fn after(&mut self, now: Instant) {
        self.since = Some(now);
        if self.entries.len() <= 1 {
            self.open = false;
        }
        if self.entries.is_empty() {
            self.close();
        }
    }
}

#[cfg(test)]
#[path = "undo_tests.rs"]
mod tests;
