// SPDX-License-Identifier: GPL-3.0-or-later
//! The scrubber's seek previews (docs/specs/seek-previews.md): which slot of a film a position
//! belongs to, which slots to make around it, and the disk cache `cache/seek-thumbs/{id}/{ms}ms.jpg`
//! (160 px JPEGs, written beside then renamed, owner-only, trimmed with the thumbnails: [`files`]
//! joins `thumbs::trim`'s list, `thumbs::clear` removes [`root`]). Pure and blocking; no frame is
//! made here: the app asks the grab helper (ADR 0018) and hands the JPEG to [`make`].
use std::fs;
use std::io::{self, Read, Seek};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lucidra_media::image::{Rgba, thumb};

use crate::ident::{self, Id};

/// A preview's width (px); its height follows the film's aspect.
pub const WIDTH: u32 = 160;
/// Slots made around the hovered one (each side) once the pointer is on the scrubber.
pub const AHEAD: u32 = 5;
/// A film shorter than this has slots of at most 10 s; longer, at most 20 s (the design's table).
const LONG_FILM: f64 = 3600.0;
/// A cached preview larger than this is not read (a replaced file is a miss, never a big read).
const MAX_BYTES: u64 = 256 << 10;

/// The finest slot: a short recording's preview changes as its picture does.
const FINEST: f64 = 0.5;

/// Seconds a slot lasts in a film of `duration` seconds: 1/600 of it (a scrubber is about that
/// many pixels wide), never under [`FINEST`] (a 5 s recording has ten slots, not one) nor over
/// the table's 10 s / 20 s.
pub fn step(duration: f64) -> f64 {
    let most = match duration < LONG_FILM {
        true => 10.0,
        false => 20.0,
    };
    (duration / 600.0).clamp(FINEST, most)
}

/// How many slots a film has (at least one).
pub fn count(duration: f64) -> u32 {
    (duration.max(0.0) / step(duration)).ceil().max(1.0) as u32
}

/// The slot `secs` belongs to: slots are `step` long, and each shows the frame at its middle, so
/// this is also the nearest slot.
pub fn slot_at(secs: f64, duration: f64) -> u32 {
    let n = (secs.max(0.0) / step(duration)) as u32;
    n.min(count(duration) - 1)
}

/// The film time slot `slot` shows: its middle, kept inside the film.
pub fn time_of(slot: u32, duration: f64) -> f64 {
    let mid = (f64::from(slot) + 0.5) * step(duration);
    mid.min((duration - 0.1).max(0.0))
}

/// The slots to make for a hover on `slot` of `count`: it first, then each step away (the one
/// ahead before the one behind), [`AHEAD`] either side, inside the film.
pub fn wanted(slot: u32, count: u32) -> Vec<u32> {
    let mut out = vec![slot];
    for d in 1..=AHEAD {
        out.extend(slot.checked_add(d).filter(|s| *s < count));
        out.extend(slot.checked_sub(d));
    }
    out
}

/// The cache's seek-preview folder.
pub fn root(cache: &Path) -> PathBuf {
    cache.join("seek-thumbs")
}

/// Where the preview of film `id` at `secs` lives: the key is the time itself (ms), so a change of
/// the slots never serves a picture of another time.
pub fn file(cache: &Path, id: &Id, secs: f64) -> PathBuf {
    let ms = (secs.max(0.0) * 1000.0).round() as u64;
    root(cache).join(ident::hex(id)).join(format!("{ms}ms.jpg"))
}

/// The film's id for the cache: its quick id (`ident`: size plus the file's head, middle and tail)
/// and its modification time, so a film written again at the same path gets new previews.
pub fn film_id(path: &Path) -> io::Result<Id> {
    let mut f = fs::File::open(path)?;
    let meta = f.metadata()?;
    let size = meta.len();
    // (a file system with no modification time: the content id alone)
    let modified = (meta.modified().ok())
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let mut first = Vec::new();
    (&mut f)
        .take(ident::CHUNK.min(size))
        .read_to_end(&mut first)?;
    f.rewind()?;
    let quick = ident::quick_id(&mut f, size, &first, &mut Vec::new())?;
    let mut h = blake3::Hasher::new();
    h.update(&quick);
    h.update(&modified.to_le_bytes());
    Ok(*h.finalize().as_bytes())
}

/// The cached preview at `secs`, if there is one that is still a preview: decoded, at most
/// [`thumb::SIDE`] px. Marks it used (the trim's clock).
pub fn read(cache: &Path, id: &Id, secs: f64) -> Option<Rgba> {
    let path = file(cache, id, secs);
    let mut bytes = Vec::new();
    fs::File::open(&path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_BYTES {
        return None;
    }
    let made = thumb::decode_cached(&bytes).ok()?;
    crate::thumbs::touch(&path);
    Some(made)
}

/// A frame's JPEG (the grab helper's) as the preview: [`WIDTH`] px on the long side, and the
/// bytes to cache.
pub fn make(jpeg: Vec<u8>) -> Option<(Rgba, Vec<u8>)> {
    let small = thumb::from_bytes_fit(jpeg, WIDTH).ok()?;
    let bytes = thumb::encode(&small)?;
    Some((small, bytes))
}

/// Keeps `bytes` as the preview at `secs` of film `id` (beside, then renamed; folders and file owner-only).
pub fn store(cache: &Path, id: &Id, secs: f64, bytes: &[u8]) -> io::Result<()> {
    let path = file(cache, id, secs);
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut made = fs::DirBuilder::new();
    made.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut made, 0o700);
    made.create(dir)?;
    crate::thumbs::write_atomic(&path, bytes)
}

/// The cache's seek files: (path, bytes, last used), for the thumbnail trim.
pub(crate) fn files(cache: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    let Ok(films) = fs::read_dir(root(cache)) else {
        return out;
    };
    for film in films.flatten() {
        let Ok(entries) = fs::read_dir(film.path()) else {
            continue;
        };
        for e in entries.flatten() {
            if let Ok(m) = e.metadata()
                && m.is_file()
            {
                let at = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                out.push((e.path(), m.len(), at));
            }
        }
    }
    out
}

/// Removes film folders the trim emptied.
pub(crate) fn remove_empty_folders(cache: &Path) {
    let Ok(films) = fs::read_dir(root(cache)) else {
        return;
    };
    for film in films.flatten() {
        // (remove_dir only removes an empty folder)
        let _ = fs::remove_dir(film.path());
    }
}

#[cfg(test)]
#[path = "seek_tests.rs"]
mod tests;
