// SPDX-License-Identifier: GPL-3.0-or-later
//! What the updater remembers between runs, in `<cache>/updates/state.json` (safe to delete: the
//! next start simply checks again). Times are Unix seconds, passed in, never read from a clock here.
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// The last check that reached the server and got a verified answer.
    pub last_ok: u64,
    /// The last check that failed (offline, refused): retried at most hourly.
    pub last_fail: u64,
    /// A verified update waiting for the next quit.
    pub staged: Option<Staged>,
    /// The version the "ready" toast was already shown for (once per version).
    pub toasted: Option<String>,
    /// Failed applies of `staged` (one automatic retry, then "Update failed · Retry").
    pub apply_failures: u32,
    /// The version that ran last ("Updated to X" is shown when it changes).
    pub last_version: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Staged {
    pub version: String,
    pub file: PathBuf,
    pub notes: String,
    /// SHA-256 of the file, checked again right before apply.
    pub sha256: String,
}

fn file(updates: &Path) -> PathBuf {
    updates.join("state.json")
}

/// The saved state; defaults for a missing or unreadable file.
pub fn load(updates: &Path) -> State {
    std::fs::read(file(updates))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Saves `state` (write to a temp file, then rename: never half a file).
pub fn save(updates: &Path, state: &State) -> std::io::Result<()> {
    std::fs::create_dir_all(updates)?;
    let tmp = updates.join("state.json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_vec(state).map_err(std::io::Error::other)?,
    )?;
    std::fs::rename(tmp, file(updates))
}
