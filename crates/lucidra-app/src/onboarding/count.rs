// SPDX-License-Identifier: GPL-3.0-or-later
//! How many photos, videos or songs a folder holds (AC-ONBOARD-3b): a walk over names and
//! extensions only (no file is opened), stopping at [`CAP`] entries or [`LIMIT`] per folder, and
//! at once when `stop` is set (the guide left step 2). One walk at a time, on its own thread.
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Entries looked at before the count is given as "N+".
pub const CAP: u32 = 100_000;
/// Time a folder may take before no count is shown for it.
pub const LIMIT: Duration = Duration::from_secs(3);

/// What a row counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Photos,
    Videos,
    Songs,
    /// An added folder: every kind of media, "N items".
    Items,
}

/// What a walk found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    /// Asked for, not answered yet.
    Pending,
    /// `n` matches; `capped`: the walk stopped at [`CAP`] entries, there may be more.
    Known { n: u32, capped: bool },
    /// Too slow, or stopped: nothing is shown.
    Unknown,
    /// The folder cannot be read.
    Unreadable,
}

fn matches(kind: Kind, name: &Path) -> bool {
    let Some(ext) = name.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let ext = ext.to_ascii_lowercase();
    let image = || lucidra_media::image::format::extensions().contains(&ext.as_str());
    let video = || lucidra_player::video::EXTENSIONS.contains(&ext.as_str());
    let song = || lucidra_player::tags::EXTENSIONS.contains(&ext.as_str());
    match kind {
        Kind::Photos => image(),
        Kind::Videos => video(),
        Kind::Songs => song(),
        Kind::Items => image() || video() || song(),
    }
}

/// Walks `root` for `kind` ([`Count::Unknown`] when `stop` is set or [`LIMIT`] passes).
pub fn walk(root: &Path, kind: Kind, stop: &AtomicBool) -> Count {
    walk_with(root, kind, stop, CAP, LIMIT)
}

pub(super) fn walk_with(
    root: &Path,
    kind: Kind,
    stop: &AtomicBool,
    cap: u32,
    limit: Duration,
) -> Count {
    let began = Instant::now();
    let Ok(first) = std::fs::read_dir(root) else {
        return Count::Unreadable;
    };
    let (mut n, mut seen) = (0u32, 0u32);
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut reading = Some(first);
    loop {
        let Some(read) = reading
            .take()
            .or_else(|| dirs.pop().and_then(|d| std::fs::read_dir(d).ok()))
        else {
            if dirs.is_empty() {
                return Count::Known { n, capped: false };
            }
            continue;
        };
        for entry in read.flatten() {
            if stop.load(Ordering::Relaxed) || began.elapsed() > limit {
                return Count::Unknown;
            }
            seen += 1;
            if seen >= cap {
                return Count::Known { n, capped: true };
            }
            let Ok(t) = entry.file_type() else { continue };
            if t.is_dir() {
                dirs.push(entry.path());
            } else if t.is_file() && matches(kind, &entry.path()) {
                n += 1;
            }
        }
    }
}
