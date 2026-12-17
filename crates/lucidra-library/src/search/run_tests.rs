// SPDX-License-Identifier: GPL-3.0-or-later
//! The query language against a real catalog (AC-SR-2, AC-SR-3, AC-SR-4, AC-SR-7).
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use super::parse;
use super::run::ids;
use crate::db::{self, Facts, Row, Writer};
use crate::kind::Kind;

struct Fix {
    dir: PathBuf,
    w: Writer,
    root: i64,
}

impl Fix {
    fn new(name: &str) -> Fix {
        let dir = std::env::temp_dir().join(format!("lucidra-sr-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let root = w.add_root(Path::new("/pics")).unwrap().unwrap().id;
        Fix { dir, w, root }
    }

    fn reader(&self) -> Connection {
        db::open_reader(&self.dir).unwrap()
    }
}

impl Drop for Fix {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// An asset with every field the language reads.
struct A {
    id: u8,
    rel: &'static str,
    kind: Kind,
    ext: &'static str,
    size: u64,
    wh: (u32, u32),
    taken: Option<i64>,
    dur: Option<u64>,
    camera: Option<&'static str>,
    title: Option<&'static str>,
    artist: Option<&'static str>,
    album: Option<&'static str>,
}

fn a(id: u8, rel: &'static str) -> A {
    A {
        id,
        rel,
        kind: Kind::Image,
        ext: "jpg",
        size: 1000,
        wh: (4000, 3000),
        taken: Some(1_700_000_000),
        dur: None,
        camera: None,
        title: None,
        artist: None,
        album: None,
    }
}

fn row(root: i64, x: &A) -> Row {
    Row::Put {
        root,
        // (the scanner stores the OS's own separator: `\` on Windows)
        rel: x.rel.replace('/', std::path::MAIN_SEPARATOR_STR).into(),
        mtime: 1_000_000,
        facts: Box::new(Facts {
            id: [x.id; 32],
            kind: x.kind,
            ext: x.ext.into(),
            size: x.size,
            width: Some(x.wh.0),
            height: Some(x.wh.1),
            orientation: None,
            duration_ms: x.dur,
            taken_at: x.taken,
            taken_sub_ms: None,
            modified_at: 1_000_000,
            camera: x.camera.map(String::from),
            lens: None,
            is_screenshot: false,
            is_selfie: false,
            title: x.title.map(String::from),
            artist: x.artist.map(String::from),
            album: x.album.map(String::from),
            track_no: None,
            disc_no: None,
            year: None,
            genre: None,
            audio_codec: None,
        }),
        key: None,
    }
}

fn put(f: &mut Fix, list: &[A]) {
    let rows: Vec<Row> = list.iter().map(|x| row(f.root, x)).collect();
    f.w.apply(&rows).unwrap();
}

/// The ids (first byte) matching `q`, newest first.
fn found(f: &Fix, q: &str) -> Vec<u8> {
    ids(&f.reader(), &parse(q), None)
        .unwrap()
        .iter()
        .map(|i| i[0])
        .collect()
}

fn sorted(mut v: Vec<u8>) -> Vec<u8> {
    v.sort_unstable();
    v
}

/// 100 days: 2023-11-14 (1_700_000_000) and others.
fn library(name: &str) -> Fix {
    let mut f = Fix::new(name);
    let day = 86_400;
    put(
        &mut f,
        &[
            A {
                camera: Some("Pixel 8 Pro"),
                ..a(1, "2026/Wadi Rum/dunes.jpg")
            },
            A {
                taken: Some(1_700_000_000 - 400 * day),
                wh: (3000, 4000),
                ..a(2, "2026/Wadi Rum/camp.jpg")
            },
            A {
                ext: "png",
                taken: Some(1_700_000_000 - 800 * day),
                wh: (3440, 1440),
                ..a(3, "2025/Amman/city.png")
            },
            A {
                ext: "png",
                wh: (1000, 1000),
                ..a(4, "2025/Amman/logo.png")
            },
            A {
                kind: Kind::Video,
                ext: "mp4",
                size: 600_000_000,
                wh: (3840, 2160),
                dur: Some(125_000),
                ..a(5, "2026/Wadi Rum/clip.mp4")
            },
            A {
                kind: Kind::Audio,
                ext: "flac",
                size: 30_000_000,
                wh: (0, 0),
                dur: Some(200_000),
                title: Some("Nassam Alayna"),
                artist: Some("Fairuz"),
                album: Some("Wadi"),
                ..a(6, "music/Fairuz/nassam.flac")
            },
            A {
                ext: "cr2",
                wh: (6000, 4000),
                ..a(7, "2026/raw/IMG_0001.CR2")
            },
            A {
                ext: "gif",
                wh: (400, 400),
                ..a(8, "2026/fun/loop.gif")
            },
            A {
                title: Some("Café du Monde"),
                ..a(9, "2026/Paris/photo.jpg")
            },
            A {
                wh: (7680, 2000),
                ..a(10, "2026/wide/superwide.jpg")
            },
            A {
                title: Some("مرحبا بالعالم"),
                ..a(11, "2026/عمان/صورة.jpg")
            },
        ],
    );
    f
}

#[test]
fn ac_sr_2_words_match_name_folder_title_artist_album_camera_by_prefix() {
    let f = library("free");
    assert_eq!(found(&f, "dunes"), [1]);
    assert_eq!(found(&f, "dun"), [1]);
    assert_eq!(sorted(found(&f, "wadi")), [1, 2, 5, 6]); // folder, folder, folder, album
    assert_eq!(found(&f, "fairuz"), [6]);
    assert_eq!(found(&f, "nassam"), [6]);
    assert_eq!(found(&f, "pixel"), [1]);
    assert_eq!(found(&f, "pixel pro"), [1]);
    // several words AND together
    assert_eq!(sorted(found(&f, "wadi rum")), [1, 2, 5]);
    assert_eq!(found(&f, "wadi fairuz"), [6]);
    assert_eq!(found(&f, "wadi nothingthere"), Vec::<u8>::new());
    // the file name split at its punctuation
    assert_eq!(found(&f, "IMG_0001"), [7]);
    assert_eq!(found(&f, "img 0001 cr2"), [7]);
}

#[test]
fn ac_sr_2_case_and_accents_are_ignored_and_arabic_is_matched_as_typed() {
    let f = library("accents");
    assert_eq!(found(&f, "CAFE"), [9]);
    assert_eq!(found(&f, "café"), [9]);
    assert_eq!(found(&f, "DUNES"), [1]);
    assert_eq!(found(&f, "مرحبا"), [11]);
    assert_eq!(found(&f, "عمان"), [11]);
    assert_eq!(found(&f, "صورة"), [11]);
    assert_eq!(found(&f, "مرحبا بالعالم"), [11]);
    assert_eq!(found(&f, "\u{200F}مرحبا\u{200F}"), [11]);
}

#[test]
fn ac_sr_2_results_come_newest_first() {
    let f = library("order");
    // 1 (now-ish), 4, 8, 9.. all taken at 1_700_000_000; 2 is 400 days older, 3 is 800 older
    let all = found(&f, "type:image");
    let pos = |x| all.iter().position(|v| *v == x).unwrap();
    assert!(pos(1) < pos(2) && pos(2) < pos(3));
}

#[test]
fn ac_sr_3_type_ext_orient_ratio() {
    let f = library("tokens-a");
    assert_eq!(found(&f, "type:video"), [5]);
    assert_eq!(found(&f, "type:audio"), [6]);
    assert_eq!(found(&f, "type:raw"), [7]);
    assert_eq!(found(&f, "type:gif"), [8]);
    assert_eq!(sorted(found(&f, "type:video,audio")), [5, 6]);
    assert_eq!(sorted(found(&f, "ext:png")), [3, 4]);
    assert_eq!(sorted(found(&f, "ext:PNG,gif")), [3, 4, 8]);
    assert_eq!(found(&f, "orient:portrait"), [2]);
    assert_eq!(sorted(found(&f, "orient:square")), [4, 8]);
    assert!(found(&f, "orient:landscape").contains(&1));
    assert_eq!(sorted(found(&f, "is:ultrawide")), [3, 10]);
    assert_eq!(found(&f, "is:superwide"), [10]);
    assert_eq!(sorted(found(&f, "ratio:>2.2")), [3, 10]);
    assert_eq!(sorted(found(&f, "ratio:<1")), [2]);
    assert_eq!(sorted(found(&f, "ratio:1")), [4, 8]);
    assert_eq!(sorted(found(&f, "ratio:4:3")), [1, 9, 11]);
}

#[test]
fn ac_sr_3_res_w_h_size_duration() {
    let f = library("tokens-b");
    assert_eq!(sorted(found(&f, "res:>=4k")), [1, 2, 5, 7, 9, 10, 11]);
    assert_eq!(found(&f, "res:8k"), [10]);
    assert_eq!(sorted(found(&f, "res:4k")), [1, 2, 5, 7, 9, 11]);
    assert_eq!(found(&f, "res:1080p"), [3]);
    assert_eq!(sorted(found(&f, "w:>=3440")), [1, 3, 5, 7, 9, 10, 11]);
    assert_eq!(found(&f, "w:3440"), [3]);
    assert_eq!(sorted(found(&f, "h:>=4000")), [2, 7]);
    assert_eq!(found(&f, "size:>500mb"), [5]);
    assert_eq!(found(&f, "size:>20mb size:<100mb"), [6]);
    assert_eq!(sorted(found(&f, "duration:>2m")), [5, 6]);
    assert_eq!(found(&f, "duration:<150s duration:>2m"), [5]);
}

#[test]
fn ac_sr_3_dates_cameras_folders_artists() {
    let f = library("tokens-c");
    // 1_700_000_000 is 2023-11-14; asset 2 is 2022-10-10, asset 3 is 2021-09-05
    assert_eq!(found(&f, "year:2022"), [2]);
    assert_eq!(found(&f, "year:2021"), [3]);
    assert_eq!(found(&f, "year:2023").len(), 9);
    assert_eq!(found(&f, "date:2023-11").len(), 9);
    assert_eq!(found(&f, "date:2023-10"), Vec::<u8>::new());
    assert_eq!(found(&f, "date:2023-11-14").len(), 9);
    assert_eq!(found(&f, "date:2023-11-15"), Vec::<u8>::new());
    assert_eq!(sorted(found(&f, "date:2020..2022")), [2, 3]);
    assert_eq!(found(&f, "date:2022-10..2022-10"), [2]);
    assert_eq!(found(&f, "camera:\"pixel 8\""), [1]);
    assert_eq!(found(&f, "camera:pixel"), [1]);
    assert_eq!(found(&f, "artist:fairuz"), [6]);
    assert_eq!(found(&f, "album:wadi"), [6]);
    assert_eq!(found(&f, "lens:x"), Vec::<u8>::new());
    assert_eq!(sorted(found(&f, "in:\"/pics/2025\"")), [3, 4]);
    assert_eq!(sorted(found(&f, "in:\"/pics/2026/Wadi Rum\"")), [1, 2, 5]);
    assert_eq!(found(&f, "in:\"/pics/2026/Wad\""), Vec::<u8>::new());
    assert_eq!(found(&f, "in:\"/elsewhere\""), Vec::<u8>::new());
    assert_eq!(found(&f, "in:\"/pics\"").len(), 11);
}

#[test]
fn ac_sr_3_negation_or_and_unknown_tokens() {
    let f = library("logic");
    assert_eq!(sorted(found(&f, "wadi -rum")), [6]);
    assert_eq!(sorted(found(&f, "wadi -type:video -type:audio")), [1, 2]);
    assert_eq!(sorted(found(&f, "type:video OR type:audio")), [5, 6]);
    assert_eq!(sorted(found(&f, "dunes OR fairuz")), [1, 6]);
    assert_eq!(sorted(found(&f, "wadi type:video OR fairuz")), [5, 6]);
    // a negated token keeps the rows that lack the column
    assert_eq!(found(&f, "-camera:pixel").len(), 10);
    // unknown tokens are text: nothing has `tag:wall` in its words, no error
    assert_eq!(found(&f, "tag:wall"), Vec::<u8>::new());
    assert_eq!(found(&f, "dunes tag:wall"), Vec::<u8>::new());
    assert_eq!(found(&f, "year:abc"), Vec::<u8>::new());
}

#[test]
fn ac_sr_4_hostile_queries_are_safe_and_the_catalog_is_untouched() {
    let f = library("hostile");
    let before = found(&f, "type:image").len();
    let long = "wadi ".repeat(2000);
    let evil: Vec<String> = [
        "'; DROP TABLE assets; --",
        "\" OR 1=1 --",
        "\"",
        "\"\"\"",
        "%",
        "_",
        "%%%___",
        ";",
        "--",
        "-- -- --",
        "a\0b",
        "\0",
        "NEAR(",
        "wadi AND OR NOT",
        "*",
        "wadi*",
        "^wadi",
        "col:wadi",
        "filename:wadi",
        "{filename path}: wadi",
        "(((",
        ")",
        "😀🎉",
        "²",
        "\u{200F}\u{202E}",
        "وادي رم 😀 ‏",
        "camera:\"",
        "in:\"",
        "in:'; --",
        "camera:%",
        "camera:_",
        "ext:'",
        "date:..",
        "year:9999999999999999999999",
        "w:1e999",
        "size:99999999999999999999gb",
    ]
    .map(String::from)
    .into_iter()
    .chain([
        long,
        "x".repeat(10_240),
        "-".repeat(10_240),
        "\"".repeat(10_240),
    ])
    .collect();
    for q in &evil {
        let r = ids(&f.reader(), &parse(q), None);
        assert!(r.is_ok(), "{:?}: {r:?}", &q[..q.len().min(40)]);
    }
    // nothing was dropped or changed: the same count, the table still there
    assert_eq!(found(&f, "type:image").len(), before);
    let n: i64 = f
        .reader()
        .query_row("SELECT count(*) FROM assets", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 11);
}

#[test]
fn ac_sr_4_a_quote_or_percent_in_a_value_matches_literally() {
    let mut f = Fix::new("literal");
    put(
        &mut f,
        &[
            A {
                camera: Some("100% Cam_X"),
                ..a(1, "a.jpg")
            },
            A {
                camera: Some("100x CamyX"),
                ..a(2, "b.jpg")
            },
        ],
    );
    assert_eq!(found(&f, "camera:\"100%\""), [1]);
    assert_eq!(found(&f, "camera:cam_x"), [1]);
}

#[test]
fn ac_sr_7_the_index_follows_inserts_moves_rescans_and_deletions() {
    let mut f = Fix::new("sync");
    put(&mut f, &[a(1, "old/name.jpg"), a(2, "keep/other.jpg")]);
    f.w.sweep(f.root, &Default::default()).unwrap();
    assert_eq!(found(&f, "name"), [1]);
    // a rescan that finds the same file under a new name and folder: found there, not by the old
    f.w.apply(&[
        row(f.root, &a(1, "new/shiny.jpg")),
        Row::Seen {
            root: f.root,
            rel: "keep/other.jpg"
                .replace('/', std::path::MAIN_SEPARATOR_STR)
                .into(),
        },
    ])
    .unwrap();
    f.w.sweep(f.root, &Default::default()).unwrap();
    assert_eq!(found(&f, "shiny"), [1]);
    assert_eq!(found(&f, "name"), Vec::<u8>::new());
    // a rescan that no longer finds it: the asset and its index row go with its last path
    f.w.apply(&[Row::Seen {
        root: f.root,
        rel: "keep/other.jpg"
            .replace('/', std::path::MAIN_SEPARATOR_STR)
            .into(),
    }])
    .unwrap();
    f.w.sweep(f.root, &Default::default()).unwrap();
    assert_eq!(found(&f, "shiny"), Vec::<u8>::new());
    assert_eq!(found(&f, "other"), [2]);
    let rows = |f: &Fix| -> i64 {
        f.reader()
            .query_row("SELECT count(*) FROM search_fts", [], |r| r.get(0))
            .unwrap()
    };
    assert_eq!(rows(&f), 1);
    // removing the library folder empties both
    f.w.remove_root(f.root).unwrap();
    assert_eq!(rows(&f), 0);
    assert_eq!(found(&f, "other"), Vec::<u8>::new());
}

#[test]
fn ac_sr_5_a_catalog_made_before_the_index_gets_it_from_the_migration() {
    let dir = std::env::temp_dir().join(format!("lucidra-sr-old-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    {
        let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
        let root = w.add_root(Path::new("/pics")).unwrap().unwrap().id;
        w.apply(&[row(
            root,
            &A {
                title: Some("Sunset"),
                ..a(1, "trip/beach.jpg")
            },
        )])
        .unwrap();
        // as a catalog from before migration 4: no index, version 3
        let c = w.conn();
        c.execute_batch(db::UNDO_MIGRATION_5).unwrap();
        c.execute_batch(
            "DROP TRIGGER search_fts_delete; DROP TABLE search_fts; \
             DROP TABLE IF EXISTS face_rejects; DROP TABLE IF EXISTS faces; DROP TABLE IF EXISTS people; \
             DROP INDEX IF EXISTS assets_camera_taken; DROP INDEX IF EXISTS assets_burst; \
             DROP INDEX IF EXISTS tags_tag; DROP TABLE IF EXISTS tags; DROP TABLE IF EXISTS ml_done; \
             ALTER TABLE roots DROP COLUMN smart; ALTER TABLE assets DROP COLUMN is_selfie; \
             ALTER TABLE assets DROP COLUMN taken_sub_ms; \
             DELETE FROM meta WHERE key = 'fts_built'; PRAGMA user_version = 3;",
        )
        .unwrap();
    }
    let (w, _) = db::open(&dir, db::BUSY).unwrap();
    drop(w);
    let r = db::open_reader(&dir).unwrap();
    let got = |q: &str| ids(&r, &parse(q), None).unwrap().len();
    assert_eq!((got("beach"), got("trip"), got("sunset")), (1, 1, 1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-SR-7: an asset kept in two places is found by both names.
#[test]
fn ac_sr_7_two_paths_one_asset_both_names_found() {
    let mut f = Fix::new("rv-dup");
    put(&mut f, &[a(1, "x/alpha.jpg"), a(1, "y/beta.jpg")]);
    f.w.sweep(f.root, &Default::default()).unwrap();
    assert_eq!(found(&f, "beta"), [1], "beta");
    assert_eq!(found(&f, "alpha"), [1], "alpha (first copy's name)");
}

/// AC-SR-7: when one copy is deleted its name goes and the other's stays.
#[test]
fn ac_sr_7_delete_one_copy_index_follows() {
    let mut f = Fix::new("rv-dup2");
    put(&mut f, &[a(1, "x/alpha.jpg"), a(1, "y/beta.jpg")]);
    f.w.sweep(f.root, &Default::default()).unwrap();
    // beta deleted from disk; alpha unchanged
    f.w.apply(&[Row::Seen {
        root: f.root,
        rel: "x/alpha.jpg"
            .replace('/', std::path::MAIN_SEPARATOR_STR)
            .into(),
    }])
    .unwrap();
    f.w.sweep(f.root, &Default::default()).unwrap();
    assert_eq!(
        found(&f, "beta"),
        Vec::<u8>::new(),
        "deleted name still found"
    );
    assert_eq!(
        found(&f, "alpha"),
        [1],
        "remaining file not found by its name"
    );
}

/// AC-SR-3: `in:` works on paths stored with `\` (Windows) as on `/`: typed with either, by a
/// root-relative path or by a bare folder name at any depth.
#[test]
fn ac_sr_3_in_matches_backslash_paths_and_bare_folder_names() {
    let mut f = Fix::new("in-win");
    put(
        &mut f,
        &[
            a(1, "2026\\Wadi Rum\\a.jpg"),
            a(2, "2026\\Petra\\b.jpg"),
            a(3, "Wadi Rum\\c.jpg"),
            a(4, "old\\Wadi Rum\\deep\\d.jpg"),
            a(5, "Wadi Rumble\\e.jpg"),
        ],
    );
    let roots = f.w.roots().unwrap();
    let run = |q: &str| -> Vec<u8> {
        let (cond, params) = super::sql::inside_with(q, &roots, '\\');
        let conn = f.reader();
        let mut st = conn
            .prepare(&format!(
                "SELECT a.id FROM assets a WHERE {cond} ORDER BY a.id"
            ))
            .unwrap();
        let got: Vec<String> = st
            .query_map(rusqlite::params_from_iter(params), |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        got.iter()
            .map(|h| crate::ident::parse(h).unwrap()[0])
            .collect()
    };
    assert_eq!(run("/pics/2026/Wadi Rum"), [1], "typed with /");
    assert_eq!(run("\\pics\\2026\\Wadi Rum"), [1], "typed with \\");
    assert_eq!(run("/pics/2026"), [1, 2]);
    assert_eq!(
        run("Wadi Rum"),
        [1, 3, 4],
        "any folder of that name, not Wadi Rumble"
    );
    assert_eq!(run("old/Wadi Rum"), [4]);
}

/// AC-SR-3: `year:` and `date:` use the date the Timeline shows: taken, else the path's modified
/// time (not the asset row's own).
#[test]
fn ac_sr_3_a_file_without_exif_is_dated_by_its_path_mtime_as_the_timeline_does() {
    let mut f = Fix::new("date-mtime");
    let mut x = a(1, "no-exif.jpg");
    x.taken = None;
    let mut r = row(f.root, &x);
    if let Row::Put { mtime, facts, .. } = &mut r {
        facts.modified_at = 1_262_304_000_000; // 2010: the asset row
        *mtime = 1_609_459_200_000; // 2021: what the Timeline shows
    }
    f.w.apply(&[r]).unwrap();
    assert_eq!(found(&f, "year:2021"), [1]);
    assert_eq!(found(&f, "year:2010"), Vec::<u8>::new());
}

/// Breaks the search index the way a failed backfill leaves it: no table, flag cleared.
fn break_index(f: &Fix) -> Connection {
    let c = Connection::open(f.dir.join(db::FILE)).unwrap();
    c.execute_batch(
        "DROP TRIGGER search_fts_delete; DROP TABLE search_fts; \
         UPDATE meta SET value = '0' WHERE key = 'fts_built';",
    )
    .unwrap();
    c
}

/// AC-SR-6: an index that cannot be built does not stop the catalog from opening.
#[test]
fn ac_sr_6_a_failed_index_backfill_does_not_stop_the_catalog_from_opening() {
    let f = Fix::new("backfill-fails");
    let c = break_index(&f);
    assert!(db::migrate(&c).is_ok());
    // (the flag is still there: the next open tries again)
    assert!(!super::fts::ready(&c));
}

/// AC-SR-6: a query that cannot be answered (here: the index is not there) is an answer that
/// says so, not "nothing found".
#[test]
fn ac_sr_6_a_failed_query_is_told_apart_from_no_results() {
    let mut f = Fix::new("worker-failed");
    put(&mut f, &[a(1, "wadi.jpg")]);
    let cat = std::sync::Arc::new(crate::catalog::load(&f.reader()).unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    let send = super::worker::spawn(f.dir.clone(), move |a| {
        if let super::worker::Out::Found(found) = a {
            let _ = tx.send(found);
        }
    });
    let ask = |generation, text: &str| {
        send.send(super::worker::Msg::Search(super::worker::Request {
            generation,
            text: text.into(),
            catalog: cat.clone(),
        }))
        .unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()
    };
    let ok = ask(1, "zzzz");
    assert!(
        !ok.failed && ok.items.is_empty(),
        "no match is not a failure"
    );
    let _c = break_index(&f);
    let bad = ask(2, "wadi");
    assert!(bad.failed && bad.complete && bad.items.is_empty());
}

/// AC-SA2-5: `is:favorite` finds the favorites, `folder:` is `in:`.
#[test]
fn ac_sa2_5_is_favorite_and_folder_find_files() {
    let f = library("sa2");
    assert!(found(&f, "is:favorite").is_empty());
    f.w.set_favorite(&[2; 32], true).unwrap();
    assert_eq!(found(&f, "is:favorite"), [2]);
    assert_eq!(found(&f, "-is:favorite").len(), 10);
    assert_eq!(sorted(found(&f, "folder:Amman")), [3, 4]);
}
