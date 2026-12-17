// SPDX-License-Identifier: GPL-3.0-or-later
//! Nyra's own Trash (docs/specs/trash.md): the record of every file Nyra moved to the OS trash,
//! the Trash page, restore (one, a selection, all), expiry after 30 days and Empty Trash. The
//! record lives in the library database (`lucidra_library::trash`); this is what the app does with
//! it. No timer and no watcher: the OS trash is reconciled when the library goes idle after a
//! scan, when the page opens and at most once a day.
//! ponytail: expiry rides on Idle / page open; a long-idle session purges late, never early.
//!
//! One part per file (ADR 0019): this file is the state and `record_trashed`, `update` the
//! messages and the jobs, `view` the page and its cards.
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use lucidra_library::trash::{self, Key as RowKey, Row, Summary};

use crate::app::{Message, State};
use crate::select::{Key, Selection, Target};

mod update;
pub mod view;

pub use self::update::Msg;

/// The selection marker of this page's one [`Selection`] (the same model as every grid's).
pub(crate) const GRID: crate::library::Which = crate::library::Which::Timeline;

#[derive(Default)]
pub struct Trash {
    pub summary: Summary,
    /// The sidebar's count, grouped, made when the summary changes.
    pub count_label: String,
    /// The rows last listed (newest first); dropped when the page closes.
    pub rows: Arc<[Row]>,
    /// The selection key of each row, by position.
    pub keys: Vec<Key>,
    pub sel: Selection,
    /// The page is on screen (rows are listed and kept).
    pub open: bool,
    generation: u64,
    /// A reconcile waits for the next list of rows.
    sweep_wanted: bool,
    seen_idles: u64,
    last_sweep: Option<Instant>,
    /// A restore or an empty runs (the buttons are off, a second press is ignored).
    pub busy: bool,
    /// Rows kept because their trash is out of reach.
    pub offline: HashSet<RowKey>,
    /// The scroll offset, the viewport height and width of the grid.
    pub scroll: (f32, f32, f32),
    /// The grid laid out for (width, rows), cached: a frame lays out nothing.
    pub(crate) grid: std::cell::RefCell<Option<GridCache>>,
    /// A line for a few seconds: what was restored or deleted.
    pub note: Option<(Instant, String)>,
}

impl Trash {
    /// The selection key of a row: the path hashed into an id, the time of the move.
    pub fn key_of(row: &Row) -> Key {
        use std::hash::{Hash, Hasher};
        let mut asset = [0u8; 32];
        for (i, chunk) in asset.chunks_mut(8).enumerate() {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (i, &row.key.0).hash(&mut h);
            chunk.copy_from_slice(&h.finish().to_le_bytes());
        }
        Key {
            asset,
            file: row.key.1 as u64,
        }
    }

    /// The rows now selected, in the page's order.
    pub fn selected(&self) -> Vec<&Row> {
        self.rows
            .iter()
            .zip(&self.keys)
            .filter(|(_, k)| self.sel.has(k))
            .map(|(r, _)| r)
            .collect()
    }

    /// Days left of a row at `now_ms`: 30 days after the move, rounded up, 0..=30.
    pub fn days_left(at_ms: i64, now_ms: i64) -> u32 {
        let left = at_ms + trash::KEEP_MS - now_ms;
        (left.max(0) + DAY - 1).div_euclid(DAY).min(30) as u32
    }

    /// Whole days since the move (a clock set back is 0).
    pub fn days_ago(at_ms: i64, now_ms: i64) -> u32 {
        (now_ms - at_ms).max(0).div_euclid(DAY) as u32
    }
}

/// The grid laid out for (width, rows).
pub(crate) type GridCache = ((u32, usize), std::rc::Rc<crate::grid::Grid>);

const DAY: i64 = 24 * 60 * 60 * 1000;

/// Now, in unix ms.
pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

impl State {
    /// Files that went to the OS trash: ONE batch for the record, one handle lookup, one Undo
    /// batch. Every trash path (a grid's, the Viewer's) ends here.
    pub fn record_trashed(&mut self, mut done: Vec<Target>) -> Task<Message> {
        if done.is_empty() {
            return Task::none();
        }
        let at = now_ms();
        for t in &mut done {
            t.at_ms = at;
        }
        let rows: Vec<trash::New> = done
            .iter()
            .map(|t| trash::New {
                path: t.path.clone(),
                asset: t.item,
                size: t.size,
                at_ms: at,
                handle: None,
            })
            .collect();
        let keys: Vec<RowKey> = rows.iter().map(|r| (r.path.clone(), r.at_ms)).collect();
        self.library.send(lucidra_library::Cmd::Trash(rows));
        self.undo.push_batch(done, self.now);
        Task::perform(
            crate::jobs::blocking("lucidra-trash-handles", move || {
                crate::files::find_handles(keys)
            }),
            |r| Message::Trash(Msg::Handles(r.unwrap_or_default())),
        )
    }
}

#[cfg(test)]
#[path = "trash_tests.rs"]
mod tests;
