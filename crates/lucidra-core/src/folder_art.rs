// SPDX-License-Identifier: GPL-3.0-or-later
//! The cover picture that lives in a song's folder (docs/specs/song-covers.md, AC-SC-2): the one
//! rule and the one cache every part of the app asks (the player's queue, Recently played, All
//! songs, the song stage and the mini player all get their folder art from here).
//!
//! The rule: in one directory listing, the first of `cover`, `folder`, `front`, `album`,
//! `albumart`, `albumartsmall` (any case) with the extension jpg, jpeg, png or webp; failing
//! that, the folder's only image. Blocking (one `read_dir`): call from a worker thread.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// The names a folder's cover goes by (any case), most usual first.
pub const NAMES: &[&str] = &[
    "cover",
    "folder",
    "front",
    "album",
    "albumart",
    "albumartsmall",
];
/// The cover Nyra puts beside songs it copied from a server that have no picture in them (it comes last here, and no scan
/// takes it for a photo).
pub const OWN: &str = ".cover.jpg";
/// The cover formats read.
pub const EXTS: &[&str] = &["jpg", "jpeg", "png", "webp"];
/// The most directory entries one lookup looks at (a folder of tens of thousands of files is a
/// dump, not an album: never a deep scan).
pub const MAX_SCANNED: usize = 20_000;
/// The folders remembered; past this the memory is emptied (a library has a few thousand albums).
const MAX_FOLDERS: usize = 8_192;

/// The cover image in folder `dir`, if any (one directory listing, nothing read inside a file).
pub fn find(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(usize, PathBuf)> = None;
    let (mut images, mut only) = (0usize, None);
    for entry in std::fs::read_dir(dir).ok()?.take(MAX_SCANNED).flatten() {
        // (a folder is no cover; a link is let through: reading it later decides)
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let path = entry.path();
        if entry.file_name() == OWN {
            best.get_or_insert((NAMES.len(), path));
            continue;
        }
        let (Some(stem), Some(ext)) = (
            path.file_stem().and_then(|s| s.to_str()),
            path.extension().and_then(|s| s.to_str()),
        ) else {
            continue;
        };
        if !EXTS.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
            continue;
        }
        images += 1;
        if let Some(rank) = NAMES.iter().position(|n| n.eq_ignore_ascii_case(stem))
            && best.as_ref().is_none_or(|(r, _)| rank < *r)
        {
            best = Some((rank, path));
        } else if images == 1 {
            only = Some(path);
        }
    }
    match best {
        Some((_, p)) => Some(p),
        None if images == 1 => only,
        None => None,
    }
}

/// What a folder said, and the folder's modified time when it said it.
type Entry = (Option<SystemTime>, Arc<OnceLock<Option<PathBuf>>>);

/// A memory of [`find`]'s answers: one listing per folder however many songs ask, asked again when
/// the folder's modified time moves (a cover added, removed or renamed).
#[derive(Debug, Default)]
pub struct FolderArt {
    folders: Mutex<HashMap<PathBuf, Entry>>,
    reads: AtomicU64,
}

impl FolderArt {
    pub fn new() -> FolderArt {
        FolderArt::default()
    }

    /// `dir`'s cover image (a stat, and one listing the first time or after the folder changed).
    /// Two threads asking for the same new folder share one listing.
    pub fn get(&self, dir: &Path) -> Option<PathBuf> {
        let at = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
        let slot = {
            let mut folders = self.folders.lock().unwrap_or_else(|e| e.into_inner());
            if folders.len() >= MAX_FOLDERS && !folders.contains_key(dir) {
                folders.clear();
            }
            let entry = folders.entry(dir.to_path_buf()).or_default();
            if entry.0 != at {
                *entry = (at, Arc::default());
            }
            entry.1.clone()
        };
        slot.get_or_init(|| {
            self.reads.fetch_add(1, Ordering::Relaxed);
            find(dir)
        })
        .clone()
    }

    /// How many directory listings were made (tests and measurements).
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }
}

/// The app's one memory of folder art.
pub fn shared() -> &'static FolderArt {
    static SHARED: OnceLock<FolderArt> = OnceLock::new();
    SHARED.get_or_init(FolderArt::new)
}

#[cfg(test)]
mod own_tests {
    use super::*;

    /// AC-SYNC-2: the cover Nyra put beside copied songs is used, but never before one of the user's.
    #[test]
    fn ac_sync_2_the_copied_cover_comes_last() {
        let dir = std::env::temp_dir().join(format!("nyra-own-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let put = |name: &str| std::fs::write(dir.join(name), b"x").unwrap();
        put(OWN);
        assert_eq!(find(&dir), Some(dir.join(OWN)));
        put("a.jpg");
        put("b.jpg");
        assert_eq!(find(&dir), Some(dir.join(OWN)), "two photos are no cover");
        put("front.png");
        assert_eq!(find(&dir), Some(dir.join("front.png")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
