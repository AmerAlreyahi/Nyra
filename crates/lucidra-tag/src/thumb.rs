// SPDX-License-Identifier: GPL-3.0-or-later
//! The only file the helper reads besides its models: a cached thumbnail under `--cache`
//! (ADR 0022 §3, guard `ac_tag_guard_thumbs_only`). The path is checked first, by its real
//! location, so a `..`, a symlink out of the cache or a planted original is refused before
//! anything is opened.
use std::io::Read;
use std::path::{Path, PathBuf};

use lucidra_media::image::{Rgba, thumb};

/// A thumbnail is a few tens of KB; a file over this is not one.
const MAX_BYTES: u64 = 8 << 20;

/// Why a thumbnail was not given.
#[derive(Debug)]
pub enum Refusal {
    /// Outside the cache (or not UTF-8): nothing was opened.
    Outside,
    /// Missing, not a plain file, too big, or does not decode.
    Unreadable(String),
}

/// The folder `cache` as the helper compares against: its real path.
pub fn root(cache: &Path) -> Option<PathBuf> {
    std::fs::canonicalize(cache).ok()
}

/// Reads and decodes the thumbnail at `requested`, which must be inside `root`.
pub fn read(root: &Path, requested: &Path) -> Result<Rgba, Refusal> {
    read_at(root, requested, thumb::SIDE)
}

/// [`read`] for a file of tier `side` (320, 640 or 1280).
pub fn read_at(root: &Path, requested: &Path, side: u32) -> Result<Rgba, Refusal> {
    requested.to_str().ok_or(Refusal::Outside)?;
    let real = std::fs::canonicalize(requested).map_err(|e| Refusal::Unreadable(e.to_string()))?;
    if !real.starts_with(root) {
        return Err(Refusal::Outside);
    }
    let file = std::fs::File::open(&real).map_err(|e| Refusal::Unreadable(e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Refusal::Unreadable(e.to_string()))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(Refusal::Unreadable("too large".into()));
    }
    thumb::decode_cached_at(&bytes, side).map_err(|e| Refusal::Unreadable(e.to_string()))
}
