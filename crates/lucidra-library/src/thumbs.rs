// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnail disk cache (PLAN.md §6.3, ADR 0013 §5, AC-LIB-6): `cache/thumbs/320/{aa}/{id}`
//! (two-level fan-out by the id's first byte), JPEG or QOI bytes (`lucidra_media::image::thumb`),
//! written atomically (temp file + rename), touched on use, trimmed oldest-first past the cap.
//! Always safe to delete: a missing or damaged file is made again. Blocking: pool threads only.
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use lucidra_media::image::{Rgba, Ticket, thumb};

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

/// What a thumbnail request gives.
#[derive(Debug)]
pub enum Made {
    /// A picture (from the cache or just made).
    Picture(Rgba),
    /// Nothing to show: a video (placeholder tile), audio without a cover, or a file that does
    /// not decode (its tile shows the kind's glyph).
    None,
}

/// `id`'s thumbnail: from the cache when it is there (and touched), else made from `path` and
/// written. `preview` gets the embedded EXIF preview first while a photo is decoded.
pub fn load_or_make(
    cache: &Path,
    id: &Id,
    path: &Path,
    kind: Kind,
    ticket: &Ticket,
    preview: impl FnMut(Rgba),
) -> Made {
    let at = file(cache, id);
    if let Ok(bytes) = fs::read(&at)
        && let Ok(rgba) = thumb::decode_cached(&bytes)
    {
        touch(&at);
        return Made::Picture(rgba);
    }
    let made = match kind {
        Kind::Image => thumb::make(path, ticket, preview).ok(),
        Kind::Audio => crate::probe::audio_cover(path).and_then(|b| thumb::from_bytes(b).ok()),
        // ponytail: videos get a placeholder tile (film glyph + duration); grab a frame at 10 %
        // through the runtime-loaded mpv (lucidra-player, from the app) in the seek-thumbs PR.
        Kind::Video => None,
    };
    match made {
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
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Marks a cached thumbnail used now (its modified time is the LRU's clock).
fn touch(path: &Path) {
    if let Ok(f) = fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

/// The cache's files: (path, bytes, last used).
fn files(cache: &Path) -> Vec<(PathBuf, u64, SystemTime)> {
    let mut out = Vec::new();
    let Ok(fans) = fs::read_dir(folder(cache)) else {
        return out;
    };
    for fan in fans.flatten() {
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
        let Made::Picture(a) =
            load_or_make(&cache, &id, &photo, Kind::Image, &Ticket::new(), |_| {})
        else {
            panic!("no thumbnail")
        };
        assert_eq!((a.width, a.height), (320, 240));
        assert!(file(&cache, &id).exists());
        // the source gone: the cache still answers
        fs::remove_file(&photo).unwrap();
        assert!(matches!(
            load_or_make(&cache, &id, &photo, Kind::Image, &Ticket::new(), |_| {}),
            Made::Picture(_)
        ));
        // a damaged cache file is a miss, never a crash
        fs::write(file(&cache, &id), b"garbage").unwrap();
        assert!(matches!(
            load_or_make(&cache, &id, &photo, Kind::Image, &Ticket::new(), |_| {}),
            Made::None
        ));
        assert!(clear(&cache) > 0);
        assert_eq!(usage(&cache), 0);
        // videos: a placeholder
        assert!(matches!(
            load_or_make(&cache, &id, &photo, Kind::Video, &Ticket::new(), |_| {}),
            Made::None
        ));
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
