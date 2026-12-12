// SPDX-License-Identifier: GPL-3.0-or-later
//! The catalog as the views see it (AC-LIB-10, AC-LIB-11): every item in memory in a compact form
//! (≈ 70 B + its name), its folder tree, and the Timeline order — loaded by one query on a reader
//! thread and handed to the UI as an `Arc` (the UI never queries SQLite). Paths are rebuilt from
//! the folder tree (a name per item, a name per folder), not stored whole.
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};

use rusqlite::Connection;

use crate::db::{self, Root};
use crate::ident::{self, Id};
use crate::kind::Kind;
use crate::pathbytes;
use lucidra_media::image::natural;

/// One indexed file.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: Id,
    pub kind: Kind,
    /// Its folder (an index into [`Catalog::dirs`]).
    pub dir: u32,
    pub name: Box<OsStr>,
    pub size: u64,
    /// The shown size (0 × 0 when unknown).
    pub width: u32,
    pub height: u32,
    /// When it was taken (wall-clock seconds from EXIF), else its modified time (UTC seconds).
    pub date: i64,
    pub duration_ms: u32,
}

impl Item {
    /// Width over height (1 when the size is unknown: a square tile).
    pub fn aspect(&self) -> f32 {
        match (self.width, self.height) {
            (w, h) if w > 0 && h > 0 => w as f32 / h as f32,
            _ => 1.0,
        }
    }
}

/// A folder: a root's own folder (no parent) or one inside it.
#[derive(Debug, Clone, PartialEq)]
pub struct Dir {
    /// The root (an index into [`Catalog::roots`]).
    pub root: u32,
    pub parent: Option<u32>,
    /// Its name (a root's folder: empty).
    pub name: OsString,
    /// Subfolders, newest first (their newest item), then by name.
    pub children: Vec<u32>,
    /// Its own items, newest first.
    pub items: Vec<u32>,
    /// Items in it and below.
    pub total: u32,
    /// Bytes of its own items.
    pub bytes: u64,
}

/// A song's tags (the Music page's All songs; audio items only, so photos cost nothing).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Song {
    /// Its item (an index into [`Catalog::items`]).
    pub item: u32,
    pub title: Option<Box<str>>,
    pub artist: Option<Box<str>>,
    pub album: Option<Box<str>>,
    /// The disc number (0: none).
    pub disc: u32,
    /// The track number (0: none).
    pub track: u32,
}

/// Everything the views draw.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalog {
    pub roots: Vec<Root>,
    /// Per root: its folder (an index into `dirs`).
    pub root_dirs: Vec<u32>,
    pub dirs: Vec<Dir>,
    pub items: Vec<Item>,
    /// Photos and videos, newest first (the Timeline).
    pub timeline: Vec<u32>,
    pub images: u32,
    pub videos: u32,
    pub audio: u32,
    /// The songs: by artist, album, track, then title (natural order, case ignored; a song
    /// without an artist after those with one).
    pub songs: Vec<Song>,
}

impl Catalog {
    /// The full path of `item` (its root's path, its folders, its name).
    pub fn path(&self, item: u32) -> Option<PathBuf> {
        let it = self.items.get(item as usize)?;
        let mut path = self.dir_path(it.dir)?;
        path.push(&*it.name);
        Some(path)
    }

    /// The full path of folder `dir`.
    pub fn dir_path(&self, dir: u32) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut at = self.dirs.get(dir as usize)?;
        while let Some(p) = at.parent {
            names.push(&at.name);
            at = self.dirs.get(p as usize)?;
        }
        let mut path = self.roots.get(at.root as usize)?.path.clone();
        path.extend(names.into_iter().rev());
        Some(path)
    }

    /// The folders from the root's down to `dir` (a breadcrumb).
    pub fn trail(&self, dir: u32) -> Vec<u32> {
        let mut out = vec![dir];
        let mut at = dir;
        while let Some(p) = self.dirs.get(at as usize).and_then(|d| d.parent) {
            out.push(p);
            at = p;
        }
        out.reverse();
        out
    }
}

/// Loads the catalog from `conn` (a reader) in one read transaction: its queries see one
/// snapshot (an item committed between two of them is never half in). Blocking: the reader
/// thread calls it.
pub fn load(conn: &Connection) -> rusqlite::Result<Catalog> {
    let tx = conn.unchecked_transaction()?;
    let cat = load_in(&tx)?;
    tx.commit()?;
    Ok(cat)
}

fn load_in(conn: &Connection) -> rusqlite::Result<Catalog> {
    let roots = db::roots(conn)?;
    let root_index: HashMap<i64, u32> = roots
        .iter()
        .enumerate()
        .map(|(i, r)| (r.id, i as u32))
        .collect();
    let mut cat = Catalog {
        roots,
        ..Catalog::default()
    };
    for (i, _) in cat.roots.iter().enumerate() {
        cat.root_dirs.push(cat.dirs.len() as u32);
        cat.dirs.push(Dir {
            root: i as u32,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: 0,
            bytes: 0,
        });
    }
    let mut child: HashMap<(u32, OsString), u32> = HashMap::new();
    // two plain scans and a join in memory: SQLite's join walks the paths by asset and looks
    // every asset up by its text key (100k: ~370 ms); two table scans are ~70 ms each
    let mut facts: HashMap<Id, Facts> = HashMap::new();
    {
        let mut st =
            conn.prepare("SELECT id, kind, width, height, taken_at, duration_ms FROM assets")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let (Some(id), Some(kind)) = (
                ident::parse(r.get_ref(0)?.as_str()?),
                Kind::of_str(r.get_ref(1)?.as_str()?),
            ) else {
                continue;
            };
            facts.insert(
                id,
                Facts {
                    tags: None,
                    kind,
                    width: r.get::<_, Option<u32>>(2)?.unwrap_or(0),
                    height: r.get::<_, Option<u32>>(3)?.unwrap_or(0),
                    taken: r.get(4)?,
                    duration_ms: r
                        .get::<_, Option<i64>>(5)?
                        .map_or(0, |d| d.clamp(0, i64::from(u32::MAX)) as u32),
                },
            );
        }
    }
    // the songs' tags: a second query on the (kind, taken_at) index, so a library of photos reads
    // no extra column (measured: the tags in the scan above cost +6 % on 10k photos)
    {
        let mut st = conn.prepare(
            "SELECT id, title, artist, album, track_no, disc_no FROM assets WHERE kind = ?1",
        )?;
        let mut rows = st.query([Kind::Audio.as_str()])?;
        while let Some(r) = rows.next()? {
            let Some(id) = ident::parse(r.get_ref(0)?.as_str()?) else {
                continue;
            };
            let Some(f) = facts.get_mut(&id) else {
                continue;
            };
            let text = |i: usize| -> rusqlite::Result<Option<Box<str>>> {
                Ok(r.get::<_, Option<String>>(i)?
                    .filter(|t| !t.trim().is_empty())
                    .map(String::into_boxed_str))
            };
            f.tags = Some(Box::new(Song {
                item: 0,
                title: text(1)?,
                artist: text(2)?,
                album: text(3)?,
                track: r
                    .get::<_, Option<i64>>(4)?
                    .map_or(0, |t| t.clamp(0, 9999) as u32),
                disc: r
                    .get::<_, Option<i64>>(5)?
                    .map_or(0, |t| t.clamp(0, 9999) as u32),
            }));
        }
    }
    // the paths in key order (root, path): a folder's files come together
    let mut st = conn.prepare(
        "SELECT root_id, rel_path, size, mtime, asset_id FROM asset_paths ORDER BY root_id, rel_path",
    )?;
    let mut rows = st.query([])?;
    let mut last: Option<(u32, PathBuf, u32)> = None;
    while let Some(r) = rows.next()? {
        let Some(&root) = root_index.get(&r.get::<_, i64>(0)?) else {
            continue;
        };
        let rel = pathbytes::from_bytes(r.get_ref(1)?.as_blob()?);
        let Some(name) = rel.file_name().map(Box::<OsStr>::from) else {
            continue;
        };
        let Some(id) = ident::parse(r.get_ref(4)?.as_str()?) else {
            continue;
        };
        let Some(f) = facts.get(&id) else { continue };
        // the folder chain under the root, made as it is first met (rows come in path order:
        // most share the previous row's folder, which is then reused without a lookup)
        let parent = rel.parent().unwrap_or(Path::new(""));
        if let Some((r0, p0, d0)) = &last
            && *r0 == root
            && p0 == parent
        {
            let dir = *d0;
            push(&mut cat, r, id, f, dir, name)?;
            continue;
        }
        let mut dir = cat.root_dirs[root as usize];
        for c in parent.components() {
            let Component::Normal(part) = c else { continue };
            let key = (dir, part.to_os_string());
            dir = match child.get(&key) {
                Some(&d) => d,
                None => {
                    let d = cat.dirs.len() as u32;
                    cat.dirs.push(Dir {
                        root,
                        parent: Some(dir),
                        name: key.1.clone(),
                        children: Vec::new(),
                        items: Vec::new(),
                        total: 0,
                        bytes: 0,
                    });
                    cat.dirs[dir as usize].children.push(d);
                    child.insert(key, d);
                    d
                }
            };
        }
        last = Some((root, parent.to_path_buf(), dir));
        push(&mut cat, r, id, f, dir, name)?;
    }
    finish(&mut cat);
    Ok(cat)
}

/// An asset's facts the views use.
struct Facts {
    /// A song's tags (audio only).
    tags: Option<Box<Song>>,
    kind: Kind,
    width: u32,
    height: u32,
    taken: Option<i64>,
    duration_ms: u32,
}

/// Adds the item of path row `r` to folder `dir`.
fn push(
    cat: &mut Catalog,
    r: &rusqlite::Row<'_>,
    id: Id,
    f: &Facts,
    dir: u32,
    name: Box<OsStr>,
) -> rusqlite::Result<()> {
    let mtime_s = r.get::<_, i64>(3)?.div_euclid(1000);
    let size = r.get::<_, i64>(2)?.max(0) as u64;
    let kind = f.kind;
    let item = Item {
        id,
        kind,
        dir,
        name,
        size,
        width: f.width,
        height: f.height,
        // ponytail: a file without EXIF is dated by its modified time in UTC (taken_at is wall
        // clock); add the local offset (a zone lookup per platform) when day sections must match
        // the user's calendar for such files.
        date: f.taken.unwrap_or(mtime_s),
        duration_ms: f.duration_ms,
    };
    match kind {
        Kind::Image => cat.images += 1,
        Kind::Video => cat.videos += 1,
        Kind::Audio => cat.audio += 1,
    }
    let i = cat.items.len() as u32;
    if let Some(t) = &f.tags {
        cat.songs.push(Song {
            item: i,
            ..(**t).clone()
        });
    }
    let d = &mut cat.dirs[dir as usize];
    d.items.push(i);
    d.bytes += size;
    cat.items.push(item);
    Ok(())
}

/// The natural-order rank of each text, lower-cased and compared as the file lists are (equal
/// texts share a rank; `None` ranks last). One key per distinct text.
fn ranks<'a>(texts: impl Iterator<Item = Option<&'a str>>) -> Vec<u32> {
    let lower: Vec<Option<String>> = texts.map(|t| t.map(str::to_lowercase)).collect();
    let mut distinct: Vec<&str> = lower.iter().flatten().map(String::as_str).collect();
    distinct.sort_unstable();
    distinct.dedup();
    let mut keyed: Vec<_> = distinct.into_iter().map(|t| (natural::key(t), t)).collect();
    keyed.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let rank: HashMap<&str, u32> = keyed.iter().zip(0..).map(|((_, t), r)| (*t, r)).collect();
    lower
        .iter()
        .map(|t| t.as_deref().map_or(u32::MAX, |t| rank[t]))
        .collect()
}

/// Orders the lists and counts the totals.
fn finish(cat: &mut Catalog) {
    let items = &cat.items;
    let newest_first = |a: &u32, b: &u32| {
        let (x, y) = (&items[*a as usize], &items[*b as usize]);
        y.date.cmp(&x.date).then_with(|| x.name.cmp(&y.name))
    };
    let mut timeline: Vec<u32> = (0..items.len() as u32)
        .filter(|&i| items[i as usize].kind != Kind::Audio)
        .collect();
    timeline.sort_unstable_by(newest_first);
    cat.timeline = timeline;
    let title = |s: &Song| -> String {
        match &s.title {
            Some(t) => t.to_lowercase(),
            None => items[s.item as usize].name.to_string_lossy().to_lowercase(),
        }
    };
    // (artist, album, disc, track, then title; natural order, lower case). B1: building natural
    // keys inside the comparison cost ~10M key builds (~1 s) for 100k songs. Now the distinct
    // artists and albums (a few hundred) are ranked once, the songs sort on four integers, and
    // a title key is built only for songs that tie on all four (an untagged album).
    let songs = std::mem::take(&mut cat.songs);
    let artists = ranks(songs.iter().map(|s| s.artist.as_deref()));
    let albums = ranks(songs.iter().map(|s| s.album.as_deref()));
    let mut order: Vec<(u32, u32, u32, u32, u32)> = (0..songs.len())
        .map(|i| {
            (
                artists[i],
                albums[i],
                songs[i].disc,
                songs[i].track,
                i as u32,
            )
        })
        .collect();
    order.sort_unstable();
    let mut start = 0;
    while start < order.len() {
        let same = |o: &(u32, u32, u32, u32, u32)| {
            o.0 == order[start].0
                && o.1 == order[start].1
                && o.2 == order[start].2
                && o.3 == order[start].3
        };
        let end = start + order[start..].iter().take_while(|o| same(o)).count();
        if end - start > 1 {
            order[start..end]
                .sort_by_cached_key(|o| (natural::key(&title(&songs[o.4 as usize])), o.4));
        }
        start = end;
    }
    let mut slots: Vec<Option<Song>> = songs.into_iter().map(Some).collect();
    cat.songs = order
        .iter()
        .filter_map(|o| slots[o.4 as usize].take())
        .collect();
    for d in &mut cat.dirs {
        d.items.sort_unstable_by(newest_first);
    }
    // each folder's newest item, itself and below (children come after their parent)
    let mut newest: Vec<i64> = cat
        .dirs
        .iter()
        .map(|d| {
            d.items
                .iter()
                .map(|&i| items[i as usize].date)
                .max()
                .unwrap_or(i64::MIN)
        })
        .collect();
    for i in (0..cat.dirs.len()).rev() {
        if let Some(p) = cat.dirs[i].parent {
            newest[p as usize] = newest[p as usize].max(newest[i]);
        }
    }
    // subfolders newest first (the board's `2026, 2025`; `Wadi Rum trip, Amman, …`), then by
    // name in natural order
    let names: Vec<OsString> = cat.dirs.iter().map(|d| d.name.clone()).collect();
    for d in &mut cat.dirs {
        d.children.sort_by(|a, b| {
            newest[*b as usize].cmp(&newest[*a as usize]).then_with(|| {
                lucidra_media::image::natural::cmp(
                    &names[*a as usize].to_string_lossy(),
                    &names[*b as usize].to_string_lossy(),
                )
            })
        });
    }
    // totals bottom up (children always come after their parent)
    for i in (0..cat.dirs.len()).rev() {
        let own = cat.dirs[i].items.len() as u32;
        let total = own + cat.dirs[i].total;
        cat.dirs[i].total = total;
        if let Some(p) = cat.dirs[i].parent {
            cat.dirs[p as usize].total += total;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Facts, Row};

    fn put(root: i64, rel: &str, id: u8, kind: Kind, taken: Option<i64>) -> Row {
        Row::Put {
            root,
            rel: rel.into(),
            mtime: 1_000_000,
            facts: Box::new(Facts {
                id: [id; 32],
                kind,
                ext: "x".into(),
                size: 100,
                width: Some(30),
                height: Some(20),
                orientation: None,
                duration_ms: Some(4200),
                taken_at: taken,
                modified_at: 1_000_000,
                camera: None,
                title: None,
                artist: None,
                album: None,
                track_no: None,
                disc_no: None,
                year: None,
                audio_codec: None,
            }),
        }
    }

    #[test]
    fn ac_lib_10_the_catalog_has_the_tree_the_timeline_and_paths() {
        let dir = std::env::temp_dir().join(format!("lucidra-cat-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
        w.apply(&[
            put(r.id, "a.jpg", 1, Kind::Image, Some(300)),
            put(r.id, "2026/Wadi Rum/b.jpg", 2, Kind::Image, Some(500)),
            put(r.id, "2026/Wadi Rum/c.mp4", 3, Kind::Video, None),
            put(r.id, "2026/Amman/d.jpg", 4, Kind::Image, Some(400)),
            put(r.id, "music/e.flac", 5, Kind::Audio, None),
        ])
        .unwrap();
        let cat = load(&db::open_reader(&dir).unwrap()).unwrap();
        assert_eq!((cat.images, cat.videos, cat.audio), (3, 1, 1));
        let names: Vec<_> = cat
            .timeline
            .iter()
            .map(|&i| cat.items[i as usize].name.to_str().unwrap())
            .collect();
        // c.mp4 has no taken date: its mtime (1000 s) is the newest
        assert_eq!(names, ["c.mp4", "b.jpg", "d.jpg", "a.jpg"]);
        let root = &cat.dirs[cat.root_dirs[0] as usize];
        assert_eq!(root.total, 5);
        let kids: Vec<_> = root
            .children
            .iter()
            .map(|&d| cat.dirs[d as usize].name.to_str().unwrap())
            .collect();
        // newest first (both hold a file dated by its mtime, 1000 s), then by name
        assert_eq!(kids, ["2026", "music"]);
        let b = cat.items.iter().position(|i| &*i.name == "b.jpg").unwrap() as u32;
        assert_eq!(cat.path(b).unwrap(), Path::new("/pics/2026/Wadi Rum/b.jpg"));
        let trail = cat.trail(cat.items[b as usize].dir);
        assert_eq!(trail.len(), 3);
        assert_eq!(cat.dirs[trail[1] as usize].total, 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn song(
        root: i64,
        rel: &str,
        id: u8,
        tags: (Option<&str>, Option<&str>, Option<&str>, u32),
    ) -> Row {
        let Row::Put {
            root,
            rel,
            mtime,
            mut facts,
        } = put(root, rel, id, Kind::Audio, None)
        else {
            unreachable!()
        };
        facts.title = tags.0.map(Into::into);
        facts.artist = tags.1.map(Into::into);
        facts.album = tags.2.map(Into::into);
        facts.track_no = (tags.3 > 0).then_some(tags.3);
        Row::Put {
            root,
            rel,
            mtime,
            facts,
        }
    }

    #[test]
    fn review_nit_songs_sort_by_disc_before_track() {
        let dir = std::env::temp_dir().join(format!("lucidra-cat-disc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let r = w.add_root(Path::new("/music")).unwrap().unwrap();
        let mut rows = Vec::new();
        // (id, disc, track): disc 2 track 1 must come after disc 1 track 2
        for (id, disc, track) in [(1u8, 2, 1), (2, 1, 2), (3, 1, 1), (4, 2, 2)] {
            let mut row = song(
                r.id,
                &format!("{id}.flac"),
                id,
                (Some("t"), Some("a"), Some("b"), track),
            );
            if let Row::Put { facts, .. } = &mut row {
                facts.disc_no = Some(disc);
                facts.title = Some(format!("d{disc}t{track}"));
            }
            rows.push(row);
        }
        w.apply(&rows).unwrap();
        let cat = load(&db::open_reader(&dir).unwrap()).unwrap();
        let order: Vec<_> = cat
            .songs
            .iter()
            .map(|s| s.title.as_deref().unwrap())
            .collect();
        assert_eq!(order, ["d1t1", "d1t2", "d2t1", "d2t2"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `cargo test --release -p lucidra-library perf_100k -- --ignored --nocapture`: the numbers
    /// of docs/perf.md (B1): 100k tagged songs written, then `load`ed.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn perf_100k_songs_load() {
        let dir = std::env::temp_dir().join(format!("lucidra-cat-100k-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let r = w.add_root(Path::new("/music")).unwrap().unwrap();
        let names = ["Nour", "نور", "Amman Session", "", "Zeit 2", "Zeit 10"];
        let rows: Vec<Row> = (0..100_000u32)
            .map(|i| {
                let a = names[(i % 6) as usize];
                let mut id = [0u8; 32];
                id[..4].copy_from_slice(&i.to_le_bytes());
                let mut row = song(
                    r.id,
                    &format!("{}/{i}.mp3", i % 500),
                    0,
                    (
                        Some(&format!("Song {}", (i * 7919) % 100_000)),
                        Some(a),
                        Some(&format!("Album {}", i % 700)),
                        i % 14,
                    ),
                );
                if let Row::Put { facts, .. } = &mut row {
                    facts.id = id;
                }
                row
            })
            .collect();
        for chunk in rows.chunks(5000) {
            w.apply(chunk).unwrap();
        }
        let reader = db::open_reader(&dir).unwrap();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let cat = load(&reader).unwrap();
            println!(
                "PERF songs n={} load_ms={:.1}",
                cat.songs.len(),
                t.elapsed().as_secs_f64() * 1e3
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn breaker_b1_sorting_songs_builds_each_key_once() {
        // the old sort built two keys per comparison (~1 s for 100k songs in release); 30k songs
        // sort in ~100 ms in a debug build (the old way: ~600 ms)
        let mut cat = Catalog::default();
        for i in 0..30_000u32 {
            cat.songs.push(Song {
                item: i,
                title: Some(format!("Title {}", (i * 7919) % 30_000).into()),
                artist: Some(format!("Artist {}", i % 300).into()),
                album: Some(format!("Album {}", i % 40).into()),
                disc: 0,
                track: i % 12,
            });
        }
        let t = std::time::Instant::now();
        finish(&mut cat);
        assert!(
            t.elapsed() < std::time::Duration::from_millis(350),
            "{:?}",
            t.elapsed()
        );
    }

    #[test]
    fn ac_vm_4_songs_are_listed_by_artist_album_track_with_their_tags() {
        let dir = std::env::temp_dir().join(format!("lucidra-cat-songs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let r = w.add_root(Path::new("/music")).unwrap().unwrap();
        w.apply(&[
            song(
                r.id,
                "b/2.flac",
                1,
                (
                    Some("Salt Roads"),
                    Some("Nour Khalil"),
                    Some("Desert Glass"),
                    2,
                ),
            ),
            song(
                r.id,
                "b/1.flac",
                2,
                (
                    Some("Last Light"),
                    Some("nour khalil"),
                    Some("Desert Glass"),
                    1,
                ),
            ),
            song(
                r.id,
                "a/x.mp3",
                3,
                (Some("Jabal"), Some("Amman Session"), None, 0),
            ),
            song(r.id, "z/no tags.ogg", 4, (None, None, None, 0)),
            put(r.id, "a/photo.jpg", 5, Kind::Image, Some(5)),
        ])
        .unwrap();
        let cat = load(&db::open_reader(&dir).unwrap()).unwrap();
        let order: Vec<String> = cat
            .songs
            .iter()
            .map(|s| match &s.title {
                Some(t) => t.to_string(),
                None => cat.items[s.item as usize]
                    .name
                    .to_string_lossy()
                    .into_owned(),
            })
            .collect();
        assert_eq!(order, ["Jabal", "Last Light", "Salt Roads", "no tags.ogg"]);
        assert_eq!(cat.songs.len() as u32, cat.audio);
        let salt = &cat.songs[2];
        assert_eq!(salt.artist.as_deref(), Some("Nour Khalil"));
        assert_eq!(salt.album.as_deref(), Some("Desert Glass"));
        assert_eq!(cat.items[salt.item as usize].kind, Kind::Audio);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
