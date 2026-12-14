// SPDX-License-Identifier: GPL-3.0-or-later
//! The wallpaper copies in Lucidra's data folder (AC-WP-2): their names and the clean-up. The
//! copy is Lucidra's own file; the user's photo is only ever read.
use std::path::{Path, PathBuf};

/// The folder of the copies inside the data folder.
pub const FOLDER: &str = "wallpapers";

/// What a copy is named after: the photo (its path, size and time, so an edited photo gets a new
/// copy and the OS reloads it) and the size it was cut to.
pub struct Source<'a> {
    pub photo: &'a Path,
    pub len: u64,
    pub modified_secs: u64,
    pub room: (u32, u32),
}

/// `<dir>/<id>.jpg`: the id is 16 hex digits of an FNV-1a hash of what the copy is made from.
// ponytail: FNV-1a, not a cryptographic hash: a collision only reuses another photo's copy, and
// the name is not a secret; widen the id if two photos ever collide in practice.
pub fn copy_path(dir: &Path, s: &Source) -> PathBuf {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for b in bytes {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        // (a separator the fields cannot fake)
        h = (h ^ 0xff).wrapping_mul(0x0000_0100_0000_01b3);
    };
    feed(s.photo.as_os_str().as_encoded_bytes());
    feed(&s.len.to_le_bytes());
    feed(&s.modified_secs.to_le_bytes());
    feed(&s.room.0.to_le_bytes());
    feed(&s.room.1.to_le_bytes());
    dir.join(format!("{h:016x}.jpg"))
}

/// A name this module made (so the clean-up never touches anything else in the folder).
fn ours(name: &std::ffi::OsStr) -> bool {
    let Some(name) = name.to_str() else {
        return false;
    };
    name.strip_suffix(".jpg").is_some_and(|id| {
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// The newest copies are always kept, whatever the OS says is in use: it may not see every screen
/// (another macOS Space, a monitor that is unplugged now) and a copy is cheap.
pub const KEEP_NEWEST: usize = 8;

/// A copy's leftover from a write that never finished: `<16 hex>.tmp`.
fn leftover(name: &std::ffi::OsStr) -> bool {
    name.to_str()
        .and_then(|n| n.strip_suffix(".tmp"))
        .is_some_and(is_id)
}

fn is_id(id: &str) -> bool {
    id.len() == 16
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Deletes what Lucidra left in `dir` that nothing needs: the unfinished writes, and the copies
/// that no screen shows (`keep`: what the OS reports as in use plus the new copy) and that are not
/// among the [`KEEP_NEWEST`]. `keep: None` is "the OS could not say": no copy is deleted then.
/// Compared by file name: the folder is ours, and the OS may spell the path differently (case,
/// separators). Returns how many went; a file that cannot be deleted stays (the next set tries
/// again). Only `<16 hex>.jpg` and `<16 hex>.tmp` regular files are ever touched.
// (AC-TR-4's scan allows exactly three `remove_file` calls in this file: two here and `discard`)
pub fn prune(dir: &Path, keep: Option<&[PathBuf]>) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut gone = 0;
    let mut copies = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name();
        if !e.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if leftover(&name) {
            gone += usize::from(std::fs::remove_file(e.path()).is_ok());
        } else if ours(&name) {
            let at = e.metadata().and_then(|m| m.modified()).ok();
            copies.push((at, name, e.path()));
        }
    }
    let Some(keep) = keep else {
        return gone;
    };
    let keep: Vec<&std::ffi::OsStr> = keep.iter().filter_map(|p| p.file_name()).collect();
    // newest first (a copy whose time cannot be read counts as the oldest)
    copies.sort_by_key(|c| std::cmp::Reverse(c.0));
    for (_, name, path) in copies.into_iter().skip(KEEP_NEWEST) {
        if !keep.contains(&name.as_os_str()) {
            gone += usize::from(std::fs::remove_file(path).is_ok());
        }
    }
    gone
}

/// Deletes the copy `path` (a copy of ours that was made for a set the OS then refused). Anything
/// that is not `<16 hex>.jpg` is left alone.
pub fn discard(path: &Path) {
    if path.file_name().is_some_and(ours) && path.is_file() {
        let _ = std::fs::remove_file(path);
    }
}
