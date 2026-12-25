// SPDX-License-Identifier: GPL-3.0-or-later
//! TAG-RULES end-to-end tests (docs/specs/tagging.md AC-TAG-1, AC-TAG-2, AC-TAG-4).
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

use lucidra_library::{Catalog, Cmd, Event, Library, Options, db, ident, search};
use lucidra_media::image::testing::{ExifEntry, encode, jpeg_with_exif, solid_jpeg};
use rusqlite::{Connection, params};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-tag-rules-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

struct Harness {
    lib: Library,
    rx: Receiver<Event>,
    catalog: Option<Arc<Catalog>>,
    idle: bool,
}

impl Harness {
    fn start(data: &Path) -> Harness {
        let (tx, rx) = mpsc::channel();
        let lib = Library::start(
            data.to_path_buf(),
            Options {
                scan_on_start: true,
                ..Options::default()
            },
            move |e| {
                let _ = tx.send(e);
            },
        );
        Harness {
            lib,
            rx,
            catalog: None,
            idle: false,
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Harness) -> bool) {
        let end = Instant::now() + Duration::from_secs(30);
        while !done(self) {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Event::Catalog(c)) => self.catalog = Some(c),
                Ok(Event::Idle) => self.idle = true,
                Ok(Event::Progress(_)) => self.idle = false,
                Ok(Event::Opened(r)) => assert!(r.is_ok(), "opened: {r:?}"),
                Ok(Event::InUse) => panic!("catalog in use"),
                Ok(_) => {}
                Err(_) => panic!("timed out waiting for {what}"),
            }
        }
    }

    fn settle(&mut self, n: usize) {
        self.until(&format!("{n} items"), |h| {
            h.idle && h.catalog.as_ref().is_some_and(|c| c.items.len() == n)
        });
    }
}

fn png(w: u32, h: u32) -> Vec<u8> {
    let rgba = vec![128u8; (w * h * 4) as usize];
    encode(&rgba, w, h, image::ImageFormat::Png)
}

#[test]
fn ac_tag_1_a_e2e_probe_and_rules_index_correctly() {
    let base = temp("probe");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();

    // 1. iPhone front-camera JPEG -> is_selfie = 1, is_screenshot = 0
    let selfie_jpg = jpeg_with_exif(
        &solid_jpeg(32, 24, [10, 20, 30]),
        &[
            ExifEntry::Ascii(0x010F, "Apple"),
            ExifEntry::Ascii(0x0110, "iPhone 15"),
        ],
        &[
            ExifEntry::Ascii(0x9003, "2024:10:12 10:15:00"),
            ExifEntry::Ascii(0xA434, "iPhone 15 front TrueDepth camera"),
        ],
        &[],
        Some(1),
        None,
    );
    std::fs::write(pics.join("IMG_0001.jpg"), selfie_jpg).unwrap();

    // 2. PNG 1170x2532 no EXIF -> is_screenshot = 0 (its size says nothing)
    std::fs::write(pics.join("IMG_0002.png"), png(1170, 2532)).unwrap();

    // 3. Screenshot filename -> is_screenshot = 1
    std::fs::write(pics.join("Screenshot_20241012-101500.png"), png(64, 64)).unwrap();

    // 4. 1920x1080 PNG named wallpaper.png -> is_screenshot = 0
    std::fs::write(pics.join("wallpaper.png"), png(1920, 1080)).unwrap();

    // 5. JPEG with UserComment = "Screenshot" (no Make/Model/LensModel) -> is_screenshot = 1
    let uc_jpg = jpeg_with_exif(
        &solid_jpeg(40, 30, [40, 50, 60]),
        &[],
        &[ExifEntry::Undefined(0x9286, b"ASCII\0\0\0Screenshot\0")],
        &[],
        None,
        None,
    );
    std::fs::write(pics.join("ios_shot.jpg"), uc_jpg).unwrap();

    // 6. 5 burst shots 120 ms apart, same camera
    for i in 0..5u32 {
        let sub = format!("{:03}", i * 120);
        let b_jpg = jpeg_with_exif(
            &solid_jpeg(20 + i, 20, [i as u8, 10, 20]),
            &[
                ExifEntry::Ascii(0x010F, "Google"),
                ExifEntry::Ascii(0x0110, "Pixel 8"),
            ],
            &[
                ExifEntry::Ascii(0x9003, "2024:10:12 11:00:00"),
                ExifEntry::Ascii(0x9291, &sub),
            ],
            &[],
            None,
            None,
        );
        std::fs::write(pics.join(format!("PXL_{i}.jpg")), b_jpg).unwrap();
    }

    let mut h = Harness::start(&data);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(10);

    let conn = db::open_reader(&data).unwrap();
    let check_name = |name: &str| -> (i64, i64, Option<String>, Option<i64>, Option<String>) {
        conn.query_row(
            "SELECT coalesce(a.is_screenshot, 0), coalesce(a.is_selfie, 0), a.lens, a.taken_sub_ms, a.burst_id \
             FROM assets a JOIN asset_paths p ON p.asset_id = a.id \
             WHERE p.rel_path = ?1",
            // (stored as the OS's own bytes: UTF-16 on Windows)
            params![lucidra_library::pathbytes::to_bytes(Path::new(name))],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )
        .unwrap()
    };

    let (ss, sf, lens, _, _) = check_name("IMG_0001.jpg");
    assert_eq!((ss, sf), (0, 1));
    assert_eq!(lens.as_deref(), Some("iPhone 15 front TrueDepth camera"));

    assert_eq!(check_name("IMG_0002.png").0, 0);
    assert_eq!(check_name("Screenshot_20241012-101500.png").0, 1);
    assert_eq!(check_name("wallpaper.png").0, 0);
    assert_eq!(check_name("ios_shot.jpg").0, 1);

    let burst0 = check_name("PXL_0.jpg");
    assert_eq!(burst0.3, Some(0));
    assert!(burst0.4.is_some());
    for i in 1..5 {
        let bi = check_name(&format!("PXL_{i}.jpg"));
        assert_eq!(bi.3, Some(i as i64 * 120));
        assert_eq!(bi.4, burst0.4, "all 5 burst photos share burst_id");
    }

    // Search via FTS and tokens
    let count = |q: &str| -> usize {
        search::run::ids(&conn, &search::parse(q), None)
            .unwrap()
            .len()
    };
    assert_eq!(count("is:screenshot"), 2);
    assert_eq!(count("tag:screenshot"), 2);
    assert_eq!(count("Screenshots"), 2);
    assert_eq!(count("is:selfie"), 1);
    assert_eq!(count("Selfies"), 1);
    assert_eq!(count("is:burst"), 5);
    assert_eq!(count("Bursts"), 5);

    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_1_d_e_lens_edit_and_migration_rekey_preserve_favorites() {
    let base = temp("rekey");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();

    // A normal rear-camera photo
    let rear = jpeg_with_exif(
        &solid_jpeg(32, 24, [1, 2, 3]),
        &[ExifEntry::Ascii(0x0110, "Cam")],
        &[ExifEntry::Ascii(0xA434, "Rear 24mm")],
        &[],
        None,
        None,
    );
    let file_path = pics.join("photo.jpg");
    std::fs::write(&file_path, &rear).unwrap();

    // Also create a screenshot file that will be present before migration
    std::fs::write(pics.join("Screenshot_1.png"), png(64, 64)).unwrap();

    let mut h = Harness::start(&data);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(2);

    // Mark Screenshot_1.png as favorite
    let shot_id = h
        .catalog
        .as_ref()
        .unwrap()
        .items
        .iter()
        .find(|it| it.name.to_string_lossy() == "Screenshot_1.png")
        .unwrap()
        .id;
    h.lib.send(Cmd::Favorite(shot_id, true));
    h.until("favorite saved", |h| {
        h.catalog
            .as_ref()
            .is_some_and(|c| c.items.iter().any(|it| it.id == shot_id && it.favorite))
    });
    drop(h);

    // Simulate an older schema (v4) where is_screenshot was NULL and rekey = 0
    {
        let c = Connection::open(data.join(db::FILE)).unwrap();
        c.execute_batch(
            "PRAGMA foreign_keys = OFF;
             UPDATE assets SET is_screenshot = NULL, is_selfie = NULL, lens = NULL;
             UPDATE asset_paths SET rekey = 0;",
        )
        .unwrap();
        // (back to schema 4: tags, ml_done and the facts columns, then the identity schema)
        c.execute_batch(db::UNDO_MIGRATION_5).unwrap();
        c.execute_batch("PRAGMA user_version = 4;").unwrap();
    }

    // Reopen: migration runs, marks images rekey = 1; scan_on_start re-reads facts, keeps favorite
    let mut h = Harness::start(&data);
    h.settle(2);
    let cat = h.catalog.as_ref().unwrap();
    let shot_after = cat.items.iter().find(|it| it.id == shot_id).unwrap();
    assert!(
        shot_after.favorite,
        "favorite preserved across migration rekey"
    );

    let conn = db::open_reader(&data).unwrap();
    let is_ss: i64 = conn
        .query_row(
            "SELECT is_screenshot FROM assets WHERE id = ?1",
            params![ident::hex(&shot_id)],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(is_ss, 1, "rekey re-read is_screenshot on existing item");

    // Now edit metadata (change LensModel to Front camera) -> rescan updates is_selfie
    let front = jpeg_with_exif(
        &solid_jpeg(32, 24, [1, 2, 3]),
        &[ExifEntry::Ascii(0x0110, "Cam")],
        &[ExifEntry::Ascii(0xA434, "Front 12mm")],
        &[],
        None,
        None,
    );
    std::fs::write(&file_path, &front).unwrap();
    h.idle = false;
    h.lib.send(Cmd::Rescan(None));
    h.until("idle after edit", |h| h.idle);

    let is_sf: i64 = conn
        .query_row(
            "SELECT coalesce(a.is_selfie, 0) FROM assets a \
             JOIN asset_paths p ON p.asset_id = a.id WHERE p.rel_path = ?1",
            params![lucidra_library::pathbytes::to_bytes(Path::new("photo.jpg"))],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(
        is_sf, 1,
        "metadata edit updating LensModel updates is_selfie"
    );

    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn ac_tag_2_b_c_tags_table_fts_and_negation() {
    let base = temp("tags");
    let data = base.join("data");
    let (mut w, _) = db::open(&data, db::BUSY).unwrap();
    let root = w.add_root(Path::new("/pics")).unwrap().unwrap().id;
    let id_cat = [1u8; 32];
    let id_dog = [2u8; 32];
    let id_rej = [3u8; 32];
    let row = |id: [u8; 32], rel: &str| db::Row::Put {
        root,
        rel: rel.into(),
        mtime: 1_000_000,
        facts: Box::new(db::Facts {
            id,
            kind: lucidra_library::Kind::Image,
            ext: "jpg".into(),
            size: 100,
            width: Some(800),
            height: Some(600),
            orientation: Some(1),
            duration_ms: None,
            taken_at: Some(1_700_000_000),
            modified_at: 1_000_000,
            camera: None,
            lens: None,
            taken_sub_ms: None,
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
    };
    w.apply(&[
        row(id_cat, "a.jpg"),
        row(id_dog, "b.jpg"),
        row(id_rej, "c.jpg"),
    ])
    .unwrap();

    // Insert model tags + one rejected tag, then reindex FTS
    {
        let conn = w.conn();
        conn.execute(
            "INSERT INTO tags(asset_id, tag, source, score, model, rejected) VALUES(?1, 'cat', 1, 0.45, 'm1', 0)",
            params![ident::hex(&id_cat)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags(asset_id, tag, source, score, model, rejected) VALUES(?1, 'dog', 1, 0.45, 'm1', 0)",
            params![ident::hex(&id_dog)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tags(asset_id, tag, source, score, model, rejected) VALUES(?1, 'cat', 1, 0.45, 'm1', 1)",
            params![ident::hex(&id_rej)],
        )
        .unwrap();
        // Guard check: source = 1 with model = NULL must fail CHECK constraint
        let bad = conn.execute(
            "INSERT INTO tags(asset_id, tag, source, score, model) VALUES(?1, 'cat', 1, 0.4, NULL)",
            params![ident::hex(&id_dog)],
        );
        assert!(bad.is_err(), "source=1 without model violates CHECK");

        search::fts::reindex(conn, &ident::hex(&id_cat)).unwrap();
        search::fts::reindex(conn, &ident::hex(&id_dog)).unwrap();
        search::fts::reindex(conn, &ident::hex(&id_rej)).unwrap();
    }

    let reader = db::open_reader(&data).unwrap();
    let find =
        |q: &str| -> Vec<[u8; 32]> { search::run::ids(&reader, &search::parse(q), None).unwrap() };
    assert_eq!(find("tag:cat"), vec![id_cat]);
    assert_eq!(find("tag:Cat"), vec![id_cat]);
    assert_eq!(find("tag:قطة"), vec![id_cat]);
    assert_eq!(find("cat"), vec![id_cat]);
    assert_eq!(find("قطة"), vec![id_cat]);
    let not_cat = find("-tag:cat");
    assert_eq!(not_cat.len(), 2);
    assert!(!not_cat.contains(&id_cat));

    drop(w);
    let _ = std::fs::remove_dir_all(&base);
}

/// Owner, 2026-12-23: 110 of 409 "Screenshots" were wallpapers, marked for their size alone. A
/// library that has them so puts them right at its next scan; a real screenshot stays one.
#[test]
fn owner_2026_12_23_wallpapers_marked_as_screenshots_are_put_right() {
    let base = temp("wallshots");
    let pics = base.join("pics");
    let data = base.join("data");
    std::fs::create_dir_all(&pics).unwrap();
    std::fs::write(pics.join("wall.png"), png(1920, 1080)).unwrap();
    std::fs::write(pics.join("Screenshot_1.png"), png(64, 64)).unwrap();
    let mut h = Harness::start(&data);
    h.lib.send(Cmd::AddRoot(pics.clone()));
    h.settle(2);
    drop(h);
    let shots = || -> i64 {
        db::open_reader(&data)
            .unwrap()
            .query_row(
                "SELECT count(*) FROM assets WHERE is_screenshot = 1",
                [],
                |r| r.get(0),
            )
            .unwrap()
    };
    {
        // (as schema 11 left it: the wallpaper marked, nothing to read again)
        let c = Connection::open(data.join(db::FILE)).unwrap();
        c.execute_batch(
            "UPDATE assets SET is_screenshot = 1; UPDATE asset_paths SET rekey = 0;
             DROP TABLE playlists; DROP TABLE film_words; DROP TABLE film_folders; DROP TABLE film_notes; PRAGMA user_version = 11;",
        )
        .unwrap();
    }
    assert_eq!(shots(), 2);
    let mut h = Harness::start(&data);
    h.settle(2);
    assert_eq!(shots(), 1, "only the named one is a screenshot");
    drop(h);
    let _ = std::fs::remove_dir_all(&base);
}
