// SPDX-License-Identifier: GPL-3.0-or-later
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
            taken_sub_ms: None,
            modified_at: 1_000_000,
            camera: None,
            lens: None,
            is_screenshot: false,
            is_selfie: false,
            title: None,
            artist: None,
            album: None,
            track_no: None,
            disc_no: None,
            year: None,
            genre: None,
            audio_codec: None,
        }),
        key: None,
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
        ..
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
        key: None,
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
            ..Song::default()
        });
    }
    // (the best of three: another program's work is not the sort's)
    let took = (0..3).map(|_| {
        let mut cat = cat.clone();
        let t = std::time::Instant::now();
        finish(&mut cat);
        t.elapsed()
    });
    let best = took.min().unwrap();
    assert!(best < std::time::Duration::from_millis(350), "{best:?}");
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

/// AC-MF-1 / AC-MF-5: a song's genre and year come from the database into the catalog (a
/// blank genre is none, a year past 9999 is clamped), Arabic as written.
#[test]
fn ac_mf_5_songs_carry_genre_and_year() {
    let dir = std::env::temp_dir().join(format!("lucidra-cat-genre-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/music")).unwrap().unwrap();
    let mut rows = Vec::new();
    for (id, genre, year) in [
        (1u8, Some("Folk"), Some(1994u32)),
        (2, Some("طرب"), Some(1987)),
        (3, Some("  "), None),
        (4, None, Some(100_000)),
    ] {
        let mut row = song(
            r.id,
            &format!("{id}.flac"),
            id,
            (Some(&format!("t{id}")), None, None, 0),
        );
        if let Row::Put { facts, .. } = &mut row {
            facts.genre = genre.map(Into::into);
            facts.year = year;
        }
        rows.push(row);
    }
    w.apply(&rows).unwrap();
    let cat = load(&db::open_reader(&dir).unwrap()).unwrap();
    let by_title = |t: &str| {
        cat.songs
            .iter()
            .find(|s| s.title.as_deref() == Some(t))
            .unwrap()
    };
    assert_eq!(
        (by_title("t1").genre.as_deref(), by_title("t1").year),
        (Some("Folk"), 1994)
    );
    assert_eq!(
        (by_title("t2").genre.as_deref(), by_title("t2").year),
        (Some("طرب"), 1987)
    );
    assert_eq!(
        (by_title("t3").genre.as_deref(), by_title("t3").year),
        (None, 0)
    );
    assert_eq!(by_title("t4").year, 9999, "clamped, never wrapped");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Search perf guard: the stored `sort_date` always equals the date expression (taken_at, else the
/// earliest path mtime, else modified_at) through inserts, edits, moves and deletes, and a search's
/// first page walks the `assets_sort` index instead of sorting the whole table (a TEMP B-TREE).
#[test]
fn perf_guard_search_sorts_on_the_stored_date_index() {
    let dir = std::env::temp_dir().join(format!("lucidra-sortdate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let r = w.add_root(Path::new("/pics")).unwrap().unwrap();
    w.apply(&[
        put(r.id, "a.jpg", 1, Kind::Image, Some(300)),
        put(r.id, "b.mp4", 2, Kind::Video, None),
        put(r.id, "c/b-copy.mp4", 2, Kind::Video, None),
    ])
    .unwrap();
    let c = db::open_reader(&dir).unwrap();
    let check = |c: &rusqlite::Connection| {
        let bad: i64 = c
            .query_row(
                "SELECT count(*) FROM assets WHERE sort_date IS NOT coalesce(taken_at, \
                 (SELECT min(p.mtime) FROM asset_paths p WHERE p.asset_id = assets.id) / 1000, modified_at / 1000)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bad, 0, "sort_date out of step with the date expression");
    };
    check(&c);
    w.conn()
        .execute(
            "UPDATE asset_paths SET mtime = 5000 WHERE rel_path = CAST('b.mp4' AS BLOB)",
            [],
        )
        .unwrap();
    check(&c);
    w.conn()
        .execute("UPDATE assets SET taken_at = 77 WHERE taken_at = 300", [])
        .unwrap();
    check(&c);
    w.conn()
        .execute(
            "DELETE FROM asset_paths WHERE rel_path = CAST('c/b-copy.mp4' AS BLOB)",
            [],
        )
        .unwrap();
    check(&c);
    let plan: Vec<String> = c
        .prepare(&format!(
            "EXPLAIN QUERY PLAN SELECT a.id FROM assets a WHERE a.missing_since IS NULL AND (a.kind = 'image') \
             ORDER BY {DATE_SQL} DESC, a.id LIMIT 200"
        ))
        .unwrap()
        .query_map([], |r| r.get::<_, String>(3))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(plan.iter().any(|p| p.contains("_sort")), "{plan:?}");
    assert!(!plan.iter().any(|p| p.contains("TEMP B-TREE")), "{plan:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
