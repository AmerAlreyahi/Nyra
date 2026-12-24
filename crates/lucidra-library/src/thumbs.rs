// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnail disk cache (PLAN.md §6.3, ADR 0013 §5, AC-LIB-6): `cache/thumbs/320-v2/{aa}/{id}`
//! (two-level fan-out by the id's first byte; `640-v2` and `1280-v2` beside it for the larger
//! tiers, AC-TT-1), JPEG or QOI bytes (`lucidra_media::image::thumb`),
//! written atomically (temp file + rename), touched on use, trimmed oldest-first past the cap.
//! Always safe to delete: a missing or damaged file is made again. Blocking: pool threads only.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use lucidra_media::image::{Error, Rgba, Ticket, thumb};

use crate::frames::{self, Source};
use crate::ident::{self, Id};
use crate::kind::Kind;

/// The cache's folder for the base (320 px) tier under the cache dir.
pub fn folder(cache: &Path) -> PathBuf {
    folder_at(cache, thumb::SIDE)
}

/// The cache's folder for tier `side` (one of [`thumb::TIERS`]).
pub fn folder_at(cache: &Path, side: u32) -> PathBuf {
    cache
        .join("thumbs")
        .join(format!("{side}-v{}", thumb::PIPELINE))
}

/// Every tier's folder (what the usage, the trim and Clear cover, AC-TT-5).
fn folders(cache: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    thumb::TIERS.into_iter().map(|t| folder_at(cache, t))
}

/// Removes the folders of older sizes and pipeline versions next to [`folders`] (`320`, from before
/// the colour conversion, ADR 0021): their thumbnails are never read again.
fn sweep_old_versions(cache: &Path) {
    let current: Vec<PathBuf> = folders(cache).collect();
    let Ok(entries) = fs::read_dir(cache.join("thumbs")) else {
        return;
    };
    for e in entries.flatten() {
        if !current.contains(&e.path()) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

/// Where `id`'s base (320 px) thumbnail lives.
pub fn file(cache: &Path, id: &Id) -> PathBuf {
    file_at(cache, id, thumb::SIDE)
}

/// Where `id`'s thumbnail of tier `side` lives.
pub fn file_at(cache: &Path, id: &Id, side: u32) -> PathBuf {
    let hex = ident::hex(id);
    folder_at(cache, side).join(&hex[..2]).join(hex)
}

/// A folder for the frame files a film's source writes while it works (`frames::Source`): under
/// the thumbnail folder, so the trim removes what a kill left behind (`sweep_scratch`).
pub fn scratch(cache: &Path) -> PathBuf {
    folder(cache).join("tmp")
}

/// A frame file younger than this may belong to a running grab (whose timeout is 5 s): the trim
/// leaves it alone.
pub const SCRATCH_STALE: Duration = Duration::from_secs(60);

/// Removes the frame files (and emptied per-process folders) in [`scratch`] that no running grab
/// can still need: older than [`SCRATCH_STALE`].
pub fn sweep_scratch(cache: &Path) {
    fn walk(dir: &Path, now: SystemTime) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(m) = fs::symlink_metadata(e.path()) else {
                continue;
            };
            let old = m
                .modified()
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age >= SCRATCH_STALE);
            if m.is_dir() {
                walk(&e.path(), now);
                // (a folder a live process still uses is made again by its next grab)
                if old {
                    let _ = fs::remove_dir(e.path());
                }
            } else if old {
                let _ = fs::remove_file(e.path());
            }
        }
    }
    walk(&scratch(cache), SystemTime::now());
}

/// What a thumbnail request gives.
#[derive(Debug)]
pub enum Made {
    /// A picture (from the cache or just made).
    Picture(Rgba),
    /// Nothing to show: a video the frame source gave nothing for (placeholder tile), audio
    /// without a cover, or a file that does not decode (its tile shows the kind's glyph). Final:
    /// not asked again this session.
    None,
    /// The request was cancelled before its picture was made (its tile scrolled away), or an I/O
    /// failure stopped it (an unreadable disk, no RAW helper): nothing is known about the file,
    /// it is asked again when it comes back.
    Cancelled,
}

/// A cached thumbnail's modified time (the LRU's clock) is moved forward at most this often: a
/// tile scrolled into view again and again writes its metadata once an hour, not every time.
pub const TOUCH_EVERY: Duration = Duration::from_secs(3600);

/// `id`'s thumbnail: from the cache when it is there (and touched), else made from `path` and
/// written. `preview` gets the embedded EXIF preview first while a photo is decoded; `film_frames`
/// gives a film's frames (AC-VT-1; `frames::none` where there is no grabber).
pub fn load_or_make(
    cache: &Path,
    id: &Id,
    path: &Path,
    kind: Kind,
    ticket: &Ticket,
    preview: impl FnMut(Rgba),
    film_frames: Source,
) -> Made {
    load_or_make_at(
        cache,
        id,
        path,
        kind,
        thumb::SIDE,
        ticket,
        preview,
        film_frames,
    )
}

/// The cached picture of tier `side`, touched (what [`load_or_make_at`] answers first).
fn cached(cache: &Path, id: &Id, side: u32) -> Option<Rgba> {
    let at = file_at(cache, id, side);
    let rgba = thumb::decode_cached_at(&fs::read(&at).ok()?, side).ok()?;
    touch(&at);
    Some(rgba)
}

/// [`load_or_make`] at tier `side` (AC-TT-2, AC-TT-4). On a miss at a tier above the base, the
/// largest smaller tier on the disk goes to `preview` first (the tile is never bare while the
/// sharp one is made), and a source with nothing bigger to give (a RAW without a large enough
/// preview) answers `Made::None`: the caller keeps the smaller picture.
#[allow(clippy::too_many_arguments)]
pub fn load_or_make_at(
    cache: &Path,
    id: &Id,
    path: &Path,
    kind: Kind,
    side: u32,
    ticket: &Ticket,
    mut preview: impl FnMut(Rgba),
    film_frames: Source,
) -> Made {
    if let Some(rgba) = cached(cache, id, side) {
        return Made::Picture(rgba);
    }
    let at = file_at(cache, id, side);
    let smaller = thumb::TIERS
        .into_iter()
        .rev()
        .filter(|&t| t < side)
        .find_map(|t| cached(cache, id, t));
    // (a smaller tier from the disk, ~1 ms, beats the embedded preview: that one is not decoded)
    let embedded = smaller.is_none();
    if let Some(rgba) = smaller {
        preview(rgba);
    }
    let mut embedded = |p| {
        if embedded {
            preview(p);
        }
    };
    if let Some(at_server) = lucidra_core::remote::parse(path) {
        return from_server(cache, &at_server, id, side, ticket);
    }
    let made = match kind {
        Kind::Image => match thumb::make_at(path, ticket, side, &mut embedded) {
            Ok(rgba) => Some(rgba),
            // A read or helper I/O failure says nothing about the file: not final, asked again
            // when the tile comes back. (ponytail: a file the OS keeps failing to read is retried
            // each time its tile scrolls in; it is one failed open.)
            Err(Error::Io(_)) => return Made::Cancelled,
            Err(_) => None,
        },
        // (the song's own picture, else its folder's: one listing per folder, AC-SC-2)
        // ponytail: the thumbnail is cached per song, so the songs of one album each decode the
        // album's cover.jpg once when first shown (the folder listing is shared, the decode is not);
        // key the cached thumbnail by the cover file once albums have an id.
        // ponytail: a cached thumbnail is trusted by the song's id alone, so a cover.jpg replaced
        // later shows the old picture until the cache is cleared; compare the folder art's modified
        // time (one stat, kept beside the thumbnail) if replaced covers prove common.
        // (an embedded picture that cannot be used, over 4096 px, a GIF, damaged, falls through to
        // the folder's: the song is not left bare for a bad tag)
        Kind::Audio => crate::probe::audio_cover(path)
            .and_then(|b| thumb::from_bytes_fit(b, side).ok())
            .or_else(|| {
                crate::probe::folder_cover(path).and_then(|b| thumb::from_bytes_fit(b, side).ok())
            }),
        Kind::Video => match frames::best_at(film_frames, path, &scratch(cache), side) {
            frames::Found::Frame(f) => Some(f),
            frames::Found::None => None,
            // (its grabber is stuck just now: not final, asked again when the tile comes back)
            frames::Found::Later => return Made::Cancelled,
        },
    };
    match made {
        None if ticket.cancelled() => Made::Cancelled,
        Some(rgba) => {
            if !ticket.cancelled()
                && let Some(bytes) = thumb::encode(&rgba)
            {
                let _ = write_atomic(&at, &bytes);
            }
            Made::Picture(rgba)
        }
        None => Made::None,
    }
}

/// Drops the thumbnails of these items, every size.
pub fn forget(cache: &Path, ids: &[Id]) {
    for id in ids {
        for side in thumb::TIERS {
            let _ = fs::remove_file(file_at(cache, id, side));
        }
    }
}

/// Drops every thumbnail of a server's items (their ids begin with its number); an error: some are left.
pub fn forget_server(cache: &Path, source: &lucidra_core::remote::Source) -> std::io::Result<()> {
    let starts = lucidra_core::remote::hex(source);
    let mut left = Ok(());
    let mut told = |e: std::io::Error| {
        if e.kind() != std::io::ErrorKind::NotFound {
            left = Err(e);
        }
    };
    for side in thumb::TIERS {
        // (they share one folder, named by an id's beginning)
        let mut id = [0; 32];
        id[..16].copy_from_slice(source);
        let at = file_at(cache, &id, side);
        let files = match fs::read_dir(at.parent().unwrap_or(cache)) {
            Ok(files) => files,
            Err(e) => {
                told(e);
                continue;
            }
        };
        for f in files {
            let gone = f.and_then(
                |f| match f.file_name().to_string_lossy().starts_with(&starts) {
                    true => fs::remove_file(f.path()),
                    false => Ok(()),
                },
            );
            if let Err(e) = gone {
                told(e);
            }
        }
    }
    left
}

/// A server item's thumbnail, from the server's own picture of it (a film's too): asked for once, then kept
/// as any other (AC-IMM-7).
fn from_server(
    cache: &Path,
    item: &lucidra_core::remote::Remote,
    id: &Id,
    side: u32,
    ticket: &Ticket,
) -> Made {
    use lucidra_sources::immich::{Fault, Size};
    // (the server's small one is 250 px on its short side)
    let size = if side <= thumb::SIDE {
        Size::Thumb
    } else {
        Size::Preview
    };
    let part = file_at(cache, id, side).with_extension("server");
    let _ = part.parent().map(fs::create_dir_all);
    let got = lucidra_sources::open::fetch(item, size, &part, &|| ticket.cancelled());
    let made = match got {
        Ok(()) => fs::read(&part)
            .ok()
            .and_then(|b| thumb::from_bytes_fit(b, side).ok()),
        Err(Fault::Gone) => None,
        // (it says nothing about the picture: asked again when the tile comes back)
        Err(_) => return Made::Cancelled,
    };
    let _ = fs::remove_file(&part);
    let Some(rgba) = made else { return Made::None };
    if let Some(bytes) = thumb::encode(&rgba) {
        lucidra_sources::open::keep(&item.source, || {
            write_atomic(&file_at(cache, id, side), &bytes)
        });
    }
    Made::Picture(rgba)
}

/// Writes `bytes` to `path` through a temp file in the same folder and a rename (a reader never
/// sees half a thumbnail; a kill leaves at most a stray `.tmp`, removed by the next trim).
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    // (unique per write: two pool threads making the same thumbnail never share a temp file)
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    {
        // (owner only: a cache file is nobody else's business)
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.open(&tmp)?.write_all(bytes)?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Marks a cached thumbnail used now (its modified time is the LRU's clock), unless it was within
/// [`TOUCH_EVERY`] (a stat, no write).
pub(crate) fn touch(path: &Path) {
    let now = SystemTime::now();
    let recent = fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age < TOUCH_EVERY) || t > now);
    if recent {
        return;
    }
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(now);
    }
}

/// The film engine's compiled shaders (mpv's `gpu-shader-cache-dir`; it makes a missing one again).
pub fn film_shaders(cache: &Path) -> PathBuf {
    cache.join("film-shaders")
}

/// The cache's files: (path, bytes, last used).
fn files(cache: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    // (the scrubber's seek previews live in the same budget: the same trim, the same Clear)
    out.extend(crate::seek::files(cache));
    // (and the film engine's shaders, which it never removes itself)
    for e in (fs::read_dir(film_shaders(cache)).into_iter().flatten()).flatten() {
        if let Ok(m) = e.metadata()
            && m.is_file()
        {
            let at = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((e.path(), m.len(), at));
        }
    }
    for dir in folders(cache) {
        let Ok(fans) = fs::read_dir(dir) else {
            continue;
        };
        for fan in fans.flatten().filter(|f| f.file_name() != "tmp") {
            let Ok(entries) = fs::read_dir(fan.path()) else {
                continue;
            };
            for e in entries.flatten() {
                if let Ok(m) = e.metadata()
                    && m.is_file()
                {
                    out.push((
                        e.path(),
                        m.len(),
                        m.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    ));
                }
            }
        }
    }
    out
}

/// Bytes the cache holds.
pub fn usage(cache: &Path) -> u64 {
    files(cache).iter().map(|f| f.1).sum()
}

/// Deletes the least recently used thumbnails (and stray temp files) until the cache holds at
/// most 90 % of `cap` bytes; returns what it holds after. Blocking (a directory walk).
pub fn trim(cache: &Path, cap: u64) -> u64 {
    sweep_old_versions(cache);
    sweep_scratch(cache);
    let mut all = files(cache);
    let mut used: u64 = all.iter().map(|f| f.1).sum();
    for (p, n, _) in all
        .iter()
        .filter(|f| f.0.extension().is_some_and(|e| e == "tmp"))
    {
        if fs::remove_file(p).is_ok() {
            used -= n;
        }
    }
    if used <= cap {
        return used;
    }
    let goal = cap / 10 * 9;
    all.sort_by_key(|f| f.2);
    for (p, n, _) in all {
        if used <= goal {
            break;
        }
        if fs::remove_file(&p).is_ok() {
            used = used.saturating_sub(n);
        }
    }
    crate::seek::remove_empty_folders(cache);
    used
}

/// Deletes the whole thumbnail cache (Settings › Library › Clear). Returns the bytes freed.
pub fn clear(cache: &Path) -> u64 {
    let used = usage(cache);
    for dir in folders(cache) {
        let _ = fs::remove_dir_all(dir);
    }
    let _ = fs::remove_dir_all(crate::seek::root(cache));
    let _ = fs::remove_dir_all(film_shaders(cache));
    used
}

#[cfg(test)]
#[path = "thumbs_tests.rs"]
mod tests;
