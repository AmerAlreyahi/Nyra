// SPDX-License-Identifier: GPL-3.0-or-later
//! After a swap the `.old` copies wait for the new version to prove itself (ADR 0026 §8): a
//! journal in `<updates>/pending.json` counts starts; `confirm` (the window opened) deletes the
//! `.old` copies; a third start after two that never confirmed puts them back.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::swap::{self, Entry};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    pub entries: Vec<Entry>,
    /// Starts of the new version that did not reach `confirm`.
    pub starts: u32,
}

/// Starts without a confirmation after which the old version comes back.
pub const MAX_UNCONFIRMED: u32 = 2;

fn file(updates: &Path) -> PathBuf {
    updates.join("pending.json")
}

fn read(updates: &Path) -> Option<Pending> {
    serde_json::from_slice(&std::fs::read(file(updates)).ok()?).ok()
}

fn write(updates: &Path, p: &Pending) -> std::io::Result<()> {
    crate::atomic_file::write(
        &file(updates),
        &serde_json::to_vec(p).map_err(std::io::Error::other)?,
    )
}

/// Records a finished swap.
pub fn record(updates: &Path, entries: Vec<Entry>) -> std::io::Result<()> {
    std::fs::create_dir_all(updates)?;
    write(updates, &Pending { entries, starts: 0 })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// Nothing pending (the normal case: one `metadata` call).
    Normal,
    /// The new version is on probation (this start was counted).
    Probation,
    /// The new version never started well: the old files are back; start again.
    RolledBack,
}

/// Called first thing at start-up.
pub fn on_start(updates: &Path) -> Start {
    let Some(mut p) = read(updates) else {
        return Start::Normal;
    };
    if p.starts >= MAX_UNCONFIRMED {
        swap::rollback(&p.entries);
        let _ = std::fs::remove_file(file(updates));
        return Start::RolledBack;
    }
    p.starts += 1;
    // (a start that cannot be counted - a full disk - would never reach the third: fail safe,
    // the old version comes back now)
    if write(updates, &p).is_err() {
        swap::rollback(&p.entries);
        let _ = std::fs::remove_file(file(updates));
        return Start::RolledBack;
    }
    Start::Probation
}

/// The new version is up (its window opened): the `.old` copies are deleted.
pub fn confirm(updates: &Path) {
    if let Some(p) = read(updates) {
        swap::confirm(&p.entries);
        let _ = std::fs::remove_file(file(updates));
    }
}

#[cfg(test)]
#[path = "pending_tests.rs"]
mod tests;
