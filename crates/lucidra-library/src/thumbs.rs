// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnail disk cache (PLAN.md §6.3, ADR 0013 §5, AC-LIB-6): `cache/thumbs/320/{aa}/{id}`
//! (two-level fan-out by the id's first byte), JPEG or QOI bytes (`lucidra_media::image::thumb`),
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

/// The cache's folder for this thumbnail size under the cache dir.
pub fn folder(cache: &Path) -> PathBuf {
    cache.join("thumbs").join(thumb::SIDE.to_string())
}

/// Where `id`'s thumbnail lives.
pub fn file(cache: &Path, id: &Id) -> PathBuf {
    let hex = ident::hex(id);
    folder(cache).join(&hex[..2]).join(hex)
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
    let at = file(cache, id);
    if let Ok(bytes) = fs::read(&at)
        && let Ok(rgba) = thumb::decode_cached(&bytes)
    {
        touch(&at);
        return Made::Picture(rgba);
    }
    let made = match kind {
        Kind::Image => match thumb::make(path, ticket, preview) {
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
            .and_then(|b| thumb::from_bytes(b).ok())
            .or_else(|| crate::probe::folder_cover(path).and_then(|b| thumb::from_bytes(b).ok())),
        Kind::Video => match frames::best(film_frames, path, &scratch(cache)) {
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

/// Writes `bytes` to `path` through a temp file in the same folder and a rename (a reader never
/// sees half a thumbnail; a kill leaves at most a stray `.tmp`, removed by the next trim).
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(dir)?;
    // (unique per write: two pool threads making the same thumbnail never share a temp file)
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_extension(format!("{}-{n}.tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Marks a cached thumbnail used now (its modified time is the LRU's clock), unless it was within
/// [`TOUCH_EVERY`] (a stat, no write).
fn touch(path: &Path) {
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

/// The cache's files: (path, bytes, last used).
fn files(cache: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    let Ok(fans) = fs::read_dir(folder(cache)) else {
        return out;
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
    out
}

/// Bytes the cache holds.
pub fn usage(cache: &Path) -> u64 {
    files(cache).iter().map(|f| f.1).sum()
}

/// Deletes the least recently used thumbnails (and stray temp files) until the cache holds at
/// most 90 % of `cap` bytes; returns what it holds after. Blocking (a directory walk).
pub fn trim(cache: &Path, cap: u64) -> u64 {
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
    used
}

/// Deletes the whole thumbnail cache (Settings › Library › Clear). Returns the bytes freed.
pub fn clear(cache: &Path) -> u64 {
    let used = usage(cache);
    let _ = fs::remove_dir_all(folder(cache));
    used
}

#[cfg(test)]
mod tests {
    use super::*;
    use lucidra_media::image::testing::solid_jpeg;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lucidra-thumbs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn ac_lib_6_made_once_then_read_from_the_cache_and_safe_to_delete() {
        let d = temp("cache");
        let photo = d.join("p.jpg");
        fs::write(&photo, solid_jpeg(800, 600, [200, 100, 50])).unwrap();
        let id = [7u8; 32];
        let cache = d.join("cache");
        let Made::Picture(a) = load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none,
        ) else {
            panic!("no thumbnail")
        };
        assert_eq!((a.width, a.height), (320, 240));
        assert!(file(&cache, &id).exists());
        // the source gone: the cache still answers
        fs::remove_file(&photo).unwrap();
        assert!(matches!(
            load_or_make(
                &cache,
                &id,
                &photo,
                Kind::Image,
                &Ticket::new(),
                |_| {},
                &frames::none
            ),
            Made::Picture(_)
        ));
        // a damaged cache file is a miss, never a crash
        fs::write(file(&cache, &id), b"garbage").unwrap();
        assert!(matches!(
            load_or_make(
                &cache,
                &id,
                &photo,
                Kind::Image,
                &Ticket::new(),
                |_| {},
                &frames::none
            ),
            Made::None
        ));
        assert!(clear(&cache) > 0);
        assert_eq!(usage(&cache), 0);
        // videos: a placeholder
        assert!(matches!(
            load_or_make(
                &cache,
                &id,
                &photo,
                Kind::Video,
                &Ticket::new(),
                |_| {},
                &frames::none
            ),
            Made::None
        ));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn review_a_cancelled_decode_is_not_a_final_none() {
        let d = temp("cancelled");
        let photo = d.join("p.jpg");
        fs::write(&photo, solid_jpeg(800, 600, [1, 2, 3])).unwrap();
        let t = Ticket::new();
        t.cancel();
        let got = load_or_make(
            &d.join("cache"),
            &[3u8; 32],
            &photo,
            Kind::Image,
            &t,
            |_| {},
            &frames::none,
        );
        assert!(matches!(got, Made::Cancelled), "{got:?}");
        assert!(!file(&d.join("cache"), &[3u8; 32]).exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// Re-review 5: a read failure (here: the "photo" is a folder) says nothing about the file,
    /// so it is asked again later, not remembered as "no picture" for good.
    #[test]
    fn rereview_5_an_io_failure_is_not_a_final_none() {
        let d = temp("io-failure");
        let not_a_file = d.join("p.jpg");
        fs::create_dir_all(&not_a_file).unwrap();
        let got = load_or_make(
            &d.join("cache"),
            &[4u8; 32],
            &not_a_file,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none,
        );
        assert!(matches!(got, Made::Cancelled), "{got:?}");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn review_a_cache_hit_writes_the_clock_at_most_hourly() {
        let d = temp("touch");
        let photo = d.join("p.jpg");
        fs::write(&photo, solid_jpeg(64, 48, [9, 9, 9])).unwrap();
        let cache = d.join("cache");
        let id = [5u8; 32];
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none,
        );
        let at = file(&cache, &id);
        let set = |age: u64| {
            let f = fs::OpenOptions::new().write(true).open(&at).unwrap();
            f.set_modified(SystemTime::now() - Duration::from_secs(age))
                .unwrap();
        };
        let mtime = || fs::metadata(&at).unwrap().modified().unwrap();
        // used a minute ago: a hit leaves the file alone
        set(60);
        let before = mtime();
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none,
        );
        assert_eq!(
            mtime(),
            before,
            "a hit wrote the clock again within the hour"
        );
        // used two days ago: moved to now (the trim keeps it)
        set(2 * 86_400);
        let before = mtime();
        load_or_make(
            &cache,
            &id,
            &photo,
            Kind::Image,
            &Ticket::new(),
            |_| {},
            &frames::none,
        );
        assert!(mtime() > before);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn review_temp_names_differ_per_write() {
        let d = temp("tmpnames");
        let p = file(&d, &[1u8; 32]);
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    for _ in 0..20 {
                        write_atomic(&p, &[7u8; 4096]).unwrap();
                    }
                });
            }
        });
        assert_eq!(fs::read(&p).unwrap(), vec![7u8; 4096]);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn ac_lib_6_trim_keeps_the_newest_under_the_cap() {
        let d = temp("trim");
        let base = SystemTime::now() - std::time::Duration::from_secs(1000);
        for i in 0..10u8 {
            let p = file(&d, &[i; 32]);
            write_atomic(&p, &[0u8; 1000]).unwrap();
            let f = fs::OpenOptions::new().write(true).open(&p).unwrap();
            f.set_modified(base + std::time::Duration::from_secs(u64::from(i)))
                .unwrap();
        }
        fs::write(folder(&d).join("00").join("x.tmp"), b"half").unwrap();
        assert_eq!(
            trim(&d, 20_000),
            10_000,
            "under the cap: only temp files go"
        );
        let left = trim(&d, 5000);
        assert!(left <= 4500, "trimmed to 90 % of the cap: {left}");
        // the newest stay
        assert!(file(&d, &[9; 32]).exists() && !file(&d, &[0; 32]).exists());
        let _ = fs::remove_dir_all(&d);
    }
}
