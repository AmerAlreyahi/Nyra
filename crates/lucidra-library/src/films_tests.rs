// SPDX-License-Identifier: GPL-3.0-or-later
use std::fs;
use std::time::{Duration, Instant};

use super::*;
use crate::db::{self, Facts, Row};
use crate::remote::tests::Lib;
use crate::{Cmd, catalog};

fn ep(title: &str, s: u16, e: u16, name: Option<&str>) -> Named {
    Named {
        title: title.into(),
        episode: Some((s, e)),
        name: name.map(Into::into),
        sure: true,
        ..Named::default()
    }
}

/// AC-FM-1: what a name says, and what it does not.
#[test]
fn ac_fm_1_what_a_name_says() {
    for (stem, want) in [
        ("Night Shift S01E04", ep("Night Shift", 1, 4, None)),
        (
            "night.shift.s02e10.The.Door.1080p.WEB-DL.x264-GRP",
            ep("night shift", 2, 10, Some("The Door")),
        ),
        (
            "Night Shift - 1x04 - The Door",
            ep("Night Shift", 1, 4, Some("The Door")),
        ),
        (
            "Night Shift (2019) S01E01",
            ep("Night Shift (2019", 1, 1, None),
        ),
        ("S03E05", ep("", 3, 5, None)),
        ("مسلسل الليل S01E02", ep("مسلسل الليل", 1, 2, None)),
        ("Night Shift S01E04E05", ep("Night Shift", 1, 4, None)),
    ] {
        let got = read(stem);
        assert_eq!(
            (&got.episode, &got.name, got.sure),
            (&want.episode, &want.name, true),
            "{stem}"
        );
        assert_eq!(got.title.trim_end_matches(')'), want.title, "{stem}");
    }
    for (stem, title, year, sure, likely) in [
        ("The Long Coast (2024)", "The Long Coast", 2024, false, true),
        (
            "The.Long.Coast.2024.1080p.BluRay.x265",
            "The Long Coast",
            2024,
            true,
            false,
        ),
        (
            "The Long Coast (2024) [1080p]",
            "The Long Coast",
            2024,
            true,
            true,
        ),
        ("1917 (2019) 720p", "1917", 2019, true, true),
        ("2012 (2009)", "2012", 2009, false, true),
        ("الساحل الطويل (2024)", "الساحل الطويل", 2024, false, true),
    ] {
        let got = read(stem);
        assert_eq!(
            (&*got.title, got.year, got.sure, got.likely),
            (title, year, sure, likely),
            "{stem}"
        );
    }
    // a clip of one's own is never one
    for stem in [
        "IMG_1234",
        "VID_20260704_1080p",
        "20240612_183000",
        "PXL_20240612.TS",
        "GX010042",
        "DJI_0042",
        "holiday 1920x1080",
        "wedding 2024",
        "birthday 16x9",
        "Screen Recording 2024-01-02",
        "WhatsApp Video 2024-01-02 at 10.11.12",
        "2024",
        "family dinner",
        "trip 1x1000",
        "s10e notes",
        "Sara's party",
        "",
        "(((",
        "S01E",
        "1x",
        "é(2024",
    ] {
        let got = read(stem);
        assert!(!got.sure && !got.likely, "{stem}: {got:?}");
    }
}

#[test]
fn ac_fm_1_names_of_folders_and_pictures() {
    for (f, n) in [
        ("Season 1", Some(1)),
        ("S02", Some(2)),
        ("Staffel 3", Some(3)),
        ("Specials", Some(0)),
        ("Summer", None),
        ("Series", None),
    ] {
        assert_eq!(season(f), n, "{f}");
    }
    for (p, want) in [
        ("poster", Some(true)),
        ("Coast", Some(true)),
        ("coast-fanart", Some(false)),
        ("season01-poster", Some(false)),
        ("me at the coast", None),
        ("coastline", None),
    ] {
        assert_eq!(beside(p, "Coast"), want, "{p}");
    }
}

/// A catalogue of files `(path, minutes)`: a `.jpg` is a photo.
fn library(name: &str, files: &[(&str, u64)]) -> (PathBuf, db::Writer, i64) {
    let dir = std::env::temp_dir().join(format!("nyra-films-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (mut w, _) = db::open(&dir, db::BUSY).unwrap();
    let root = w.add_root(Path::new("/v")).unwrap().unwrap().id;
    let rows = files.iter().enumerate().map(|(n, (rel, min))| {
        let mut id = [0; 32];
        id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
        let kind = if rel.ends_with(".jpg") {
            Kind::Image
        } else {
            Kind::Video
        };
        Row::Put {
            root,
            rel: rel.into(),
            mtime: 1_000_000 + n as i64,
            key: None,
            facts: Box::new(Facts {
                id,
                kind,
                size: 1000 + n as u64,
                duration_ms: Some(min * 60_000),
                ..*db::tests::facts(1)
            }),
        }
    });
    let rows: Vec<Row> = rows.collect();
    w.apply(&rows).unwrap();
    w.sweep(root, &Default::default()).unwrap();
    (dir, w, root)
}

fn load(dir: &Path) -> Catalog {
    catalog::load(&db::open_reader(dir).unwrap()).unwrap()
}

fn titles(cat: &Catalog) -> Vec<String> {
    let of = |f: &Film| match f.episode {
        Some((s, e)) => format!("{} {s}x{e}", f.title),
        None => f.title.to_string(),
    };
    cat.films.iter().map(of).collect()
}

/// AC-FM-1, AC-FM-3, AC-FM-4: the films of a library, their pictures, and what stays in the Timeline.
#[test]
fn ac_fm_3_films_leave_the_timeline_with_their_pictures() {
    let (dir, w, _) = library(
        "timeline",
        &[
            (
                "Movies/The Long Coast (2024)/The Long Coast (2024).mkv",
                110,
            ),
            ("Movies/The Long Coast (2024)/poster.jpg", 0),
            ("Movies/The Long Coast (2024)/fanart.jpg", 0),
            ("Movies/The Long Coast (2024)/me by the sea.jpg", 0),
            ("Movies/The Long Coast (2024)/sample 1080p 2024.mkv", 1),
            ("Shows/Night Shift/poster.jpg", 0),
            ("Shows/Night Shift/Season 1/Night.Shift.S01E02.mkv", 42),
            ("Shows/Night Shift/Season 1/Night.Shift.S01E01.mkv", 42),
            ("Shows/Night Shift/Season 1/03 - The Door.mkv", 42),
            ("Camera/Wedding (2024).mp4", 12),
            ("Camera/IMG_0001.mp4", 90),
            ("Camera/poster.jpg", 0),
        ],
    );
    let cat = load(&dir);
    assert_eq!(
        titles(&cat),
        ["Night Shift 1x1", "Night Shift 1x2", "The Long Coast"]
    );
    let name = |i: u32| cat.items[i as usize].name.to_string_lossy().into_owned();
    let posters: Vec<_> = cat
        .films
        .iter()
        .map(|f| f.poster.map(|p| cat.path(p).unwrap()))
        .collect();
    assert_eq!(posters[0], Some("/v/Shows/Night Shift/poster.jpg".into()));
    assert_eq!(
        posters[2],
        Some("/v/Movies/The Long Coast (2024)/poster.jpg".into())
    );
    let mut left: Vec<String> = cat.timeline.iter().map(|&i| name(i)).collect();
    left.sort();
    let want = [
        "03 - The Door.mkv",
        "IMG_0001.mp4",
        "Wedding (2024).mp4",
        "me by the sea.jpg",
        "poster.jpg",
        "sample 1080p 2024.mkv",
    ];
    assert_eq!(left, want);
    // a folder marked as films: everything in it, by its number and its season
    w.set_film_folder(Path::new("/v/Shows"), true).unwrap();
    let cat = load(&dir);
    assert_eq!(
        titles(&cat),
        [
            "Night Shift 1x1",
            "Night Shift 1x2",
            "Night Shift 1x3",
            "The Long Coast"
        ]
    );
    assert_eq!(cat.films[2].name.as_deref(), Some("The Door"));
    // a film that goes leaves the others where they are
    let less = cat.without_many(&[cat.films[0].item]).unwrap();
    assert_eq!(
        titles(&less),
        ["Night Shift 1x2", "Night Shift 1x3", "The Long Coast"]
    );
    assert_eq!(less.path(less.films[2].poster.unwrap()), posters[2].clone());
    w.set_film_folder(Path::new("/v/Shows"), false).unwrap();
    assert_eq!(load(&dir).films.len(), 3);
}

/// AC-FM-2: the user's word wins over every sign, both ways; watched is kept beside it.
#[test]
fn ac_fm_2_the_users_word_wins() {
    let (dir, w, _) = library(
        "word",
        &[("a/Night Shift S01E01.mkv", 42), ("a/family.mp4", 5)],
    );
    let cat = load(&dir);
    let id = |name: &str| {
        let i = cat.items.iter().position(|i| &*i.name == name).unwrap();
        cat.item_id(i as u32)
    };
    let (show, own) = (id("Night Shift S01E01.mkv"), id("family.mp4"));
    w.set_seen(&show, true).unwrap();
    assert!(load(&dir).films[0].seen);
    w.set_film(&show, false).unwrap();
    w.set_film(&own, true).unwrap();
    let now = load(&dir);
    assert_eq!(
        (titles(&now), now.timeline.len()),
        (vec!["family".to_string()], 1)
    );
    w.set_film(&show, true).unwrap();
    let now = load(&dir);
    let show = now.films.iter().find(|f| f.episode.is_some()).unwrap();
    assert!(show.seen, "still watched");
    // (an item that is not there is nobody's: no error, no row)
    w.set_film(&[9; 32], true).unwrap();
}

/// AC-FM-1: a note beside a video, found by a real scan; it goes, and the film is a video again.
#[test]
fn ac_fm_1_a_note_beside_it() {
    let lib = Lib::new("films-note");
    let here = lib.dir.join("Videos");
    fs::create_dir_all(here.join("one")).unwrap();
    // (a film's bytes are not needed: the smallest file a video's name gets indexed with)
    let clip = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/clip.mp4");
    if fs::copy(clip, here.join("one/coast.mp4")).is_err() {
        fs::write(
            here.join("one/coast.mp4"),
            b"\0\0\0\x18ftypmp42\0\0\0\0mp42isom",
        )
        .unwrap();
    }
    fs::write(here.join("one/movie.NFO"), "<movie/>").unwrap();
    lib.lib.send(Cmd::AddRoot(here.clone()));
    let wait = |n: usize| {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            // (the library may still be making its tables)
            let cat = db::open_reader(&lib.dir).and_then(|c| catalog::load(&c));
            let cat = cat.unwrap_or_default();
            if cat.films.len() == n && !cat.items.is_empty() {
                return;
            }
            assert!(
                Instant::now() < until,
                "{n} films, not {} of {}",
                cat.films.len(),
                cat.items.len()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait(1);
    fs::remove_file(here.join("one/movie.NFO")).unwrap();
    lib.lib.send(Cmd::Rescan(None));
    wait(0);
}

/// AC-FM-6: 100,000 videos are looked at quickly (a debug build has room for ten times).
#[test]
fn ac_fm_6_a_large_library() {
    let t = Instant::now();
    for i in 0..100_000 {
        std::hint::black_box(read(match i % 3 {
            0 => "IMG_1234",
            1 => "night.shift.s02e10.The.Door.1080p.WEB-DL.x264-GRP",
            _ => "a walk by the sea with everyone",
        }));
    }
    let most = if cfg!(debug_assertions) { 6000 } else { 400 };
    assert!(t.elapsed().as_millis() < most, "{:?}", t.elapsed());
}

/// How long the films take of a catalog's load: 100,000 videos, a third of them episodes, a tenth films with a poster.
#[test]
#[ignore = "a measure, by hand"]
fn ac_fm_6_the_load_of_a_large_library() {
    let names: Vec<(String, u64)> = (0..100_000)
        .map(|i| match i % 10 {
            0 => (format!("Films/F{i} (2024)/F{i} (2024).mkv"), 100),
            1 => (format!("Films/F{} (2024)/poster.jpg", i - 1), 0),
            2..5 => (
                format!(
                    "Shows/Show {}/Season 1/Show S01E{:02}.mkv",
                    i / 100,
                    i % 100
                ),
                42,
            ),
            _ => (format!("Camera/{}/IMG_{i}.mp4", i / 1000), 1),
        })
        .collect();
    let files: Vec<(&str, u64)> = names.iter().map(|(n, m)| (n.as_str(), *m)).collect();
    let (dir, _w, _) = library("large", &files);
    let conn = db::open_reader(&dir).unwrap();
    let mut best = [f64::MAX; 2];
    for _ in 0..5 {
        let t = Instant::now();
        let mut cat = catalog::load(&conn).unwrap();
        best[0] = best[0].min(t.elapsed().as_secs_f64() * 1000.0);
        // (once more on a catalog that has them already: the films' part alone)
        let t = Instant::now();
        find(&conn, &mut cat).unwrap();
        best[1] = best[1].min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("load {:.0} ms, of it films {:.0} ms", best[0], best[1]);
}
