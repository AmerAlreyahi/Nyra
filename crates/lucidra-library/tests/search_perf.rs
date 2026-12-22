// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SR-5: first results of a search on the 100k mock library, per token family: p50 and p95 of
//! the work the search thread does for the first page (parse, SQL, mapping to items, ordering),
//! with the catalog and its id map already there. Release build:
//! `cargo test --release -p lucidra-library --test search_perf -- --ignored --nocapture`.
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use lucidra_library::categories::summary;
use lucidra_library::db::{self, Facts, Row};
use lucidra_library::kind::Kind;
use lucidra_library::search::worker::{self, Index, PAGE};
use lucidra_library::{Catalog, catalog};

const N: usize = 100_000;
const CAMERAS: [&str; 5] = [
    "Pixel 8 Pro",
    "iPhone 15",
    "Canon EOS R6",
    "Sony A7 IV",
    "Nikon Z6",
];
const PLACES: [&str; 8] = [
    "Wadi Rum", "Amman", "Petra", "Aqaba", "Jerash", "Dead Sea", "Madaba", "Ajloun",
];
const ARTISTS: [&str; 6] = [
    "Fairuz",
    "Umm Kulthum",
    "Marcel Khalife",
    "Sabah Fakhri",
    "Mashrou Leila",
    "Julia Boutros",
];

/// A library of `N` files shaped like a life: photos by year and place, some films, some songs.
fn build(dir: &Path) -> Arc<Catalog> {
    let _ = std::fs::remove_dir_all(dir);
    let (mut w, _) = db::open(dir, db::BUSY).unwrap();
    let root = w.add_root(Path::new("/lib")).unwrap().unwrap().id;
    let mut rows = Vec::with_capacity(500);
    for i in 0..N {
        let year = 2017 + i % 9;
        let place = PLACES[i / 7 % PLACES.len()];
        let (kind, ext, rel, wh, dur, title, artist, album) = match i % 20 {
            0 | 1 => (
                Kind::Video,
                "mp4",
                format!("{year}/{place}/VID_{i:06}.mp4"),
                if i % 3 == 0 {
                    (3840, 2160)
                } else {
                    (1920, 1080)
                },
                Some(30_000 + (i as u64 % 600) * 1000),
                None,
                None,
                None,
            ),
            2 => (
                Kind::Audio,
                "flac",
                format!(
                    "music/{}/Album {}/{:02} track {i}.flac",
                    ARTISTS[i / 20 % 6],
                    i / 400,
                    i % 17
                ),
                (0, 0),
                Some(180_000),
                Some(format!("Track {i} of the night")),
                Some(ARTISTS[i / 20 % 6].to_string()),
                Some(format!("Album {}", i / 400)),
            ),
            _ => (
                Kind::Image,
                if i % 11 == 0 { "png" } else { "jpg" },
                format!(
                    "{year}/{place}/IMG_{i:06}.{}",
                    if i % 11 == 0 { "png" } else { "jpg" }
                ),
                match i % 7 {
                    0 => (3000, 4000),
                    1 => (3440, 1440),
                    2 => (4000, 4000),
                    3 => (7680, 2160),
                    _ => (4000, 3000),
                },
                None,
                None,
                None,
                None,
            ),
        };
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        rows.push(Row::Put {
            root,
            rel: rel.into(),
            mtime: 1_500_000_000_000 + i as i64 * 1_000_000,
            facts: Box::new(Facts {
                id,
                kind,
                ext: ext.into(),
                size: 2_000_000 + (i as u64 % 900) * 100_000,
                width: Some(wh.0),
                height: Some(wh.1),
                orientation: None,
                duration_ms: dur,
                taken_at: Some(1_483_228_800 + (i as i64 % 3000) * 86_400 / 3 + (i as i64) * 7),
                taken_sub_ms: None,
                modified_at: 1_500_000_000_000 + i as i64 * 1_000_000,
                camera: (kind == Kind::Image).then(|| CAMERAS[i % 5].to_string()),
                lens: None,
                is_screenshot: false,
                is_selfie: false,
                title,
                artist,
                album,
                track_no: None,
                disc_no: None,
                year: None,
                genre: None,
                audio_codec: None,
            }),
            key: None,
        });
        if rows.len() == 500 {
            w.apply(&rows).unwrap();
            rows.clear();
        }
    }
    w.apply(&rows).unwrap();
    w.sweep(root, &Default::default()).unwrap();
    w.checkpoint().unwrap();
    drop(w);
    Arc::new(catalog::load(&db::open_reader(dir).unwrap()).unwrap())
}

/// Three model tags on every item (300k rows).
fn add_tags(dir: &Path, cat: &Catalog) {
        let (w, _) = db::open(dir, db::BUSY).unwrap();
        let conn = w.conn();
        let tx = conn.unchecked_transaction().unwrap();
        let mut ins_tag = tx
            .prepare("INSERT INTO tags(asset_id, tag, source, score, model) VALUES(?1, ?2, 1, 0.45, 'm1')")
            .unwrap();
        let mut ins_fts = tx
            .prepare("UPDATE search_fts SET tags = ?2 WHERE rowid = (SELECT rowid FROM assets WHERE id = ?1)")
            .unwrap();
        let pool = [
            ("cat", "Cat قطة"),
            ("dog", "Dog كلب"),
            ("beach", "Beach شاطئ"),
            ("sunset", "Sunset غروب الشمس"),
            ("food", "Food طعام"),
            ("car", "Car سيارة"),
            ("tree", "Tree شجرة"),
            ("night", "Night ليل"),
        ];
        for (i, it) in cat.items.iter().enumerate() {
            let id_hex = lucidra_library::ident::hex(&it.id);
            let mut fts_tags = String::new();
            for j in 0..3 {
                let (tid, words) = pool[(i + j * 3) % pool.len()];
                ins_tag.execute(rusqlite::params![id_hex, tid]).unwrap();
                if !fts_tags.is_empty() {
                    fts_tags.push(' ');
                }
                fts_tags.push_str(words);
            }
            ins_fts
                .execute(rusqlite::params![id_hex, fts_tags])
                .unwrap();
        }
        drop(ins_tag);
        drop(ins_fts);
        tx.commit().unwrap();
        w.checkpoint().unwrap();
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[((v.len() - 1) as f64 * p).round() as usize]
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_sr_5_first_results_on_100k() {
    let dir = std::env::temp_dir().join(format!("lucidra-search-perf-{}", std::process::id()));
    let t = Instant::now();
    let cat = build(&dir);
    println!(
        "built {} items in {:.1} s",
        cat.items.len(),
        t.elapsed().as_secs_f64()
    );
    let conn = db::open_reader(&dir).unwrap();
    let mut index = Index::default();
    // the id map is built once per catalog (on the first search)
    let t = Instant::now();
    worker::items(&conn, &cat, &mut index, "wadi", Some(PAGE + 1)).unwrap();
    println!(
        "first search incl. id map: {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    let queries = [
        ("free text word", "petra"),
        ("free text prefix", "wad"),
        ("free text two words", "wadi rum img"),
        ("free text rare", "VID_099999"),
        ("free text artist", "fairuz"),
        ("free text camera", "pixel"),
        ("type", "type:video"),
        ("ext", "ext:png"),
        ("year", "year:2020"),
        ("date range", "date:2020-03..2020-06"),
        ("orient", "orient:portrait"),
        ("ratio", "ratio:16:9"),
        ("is:ultrawide", "is:ultrawide"),
        ("res", "res:>=4k"),
        ("w / h", "w:>=3440 h:<2000"),
        ("camera", "camera:\"pixel 8\""),
        ("in", "in:\"/lib/2020/Petra\""),
        ("artist / album", "artist:fairuz album:\"album 3\""),
        ("duration", "duration:>5m"),
        ("size", "size:>200mb"),
        ("negation", "petra -type:video"),
        ("or", "petra OR aqaba"),
        ("word + token", "amman type:image year:2022"),
        ("no match", "zzzzqx"),
        // broad: most of the library matches, so the sort has the most to do
        ("broad type:image", "type:image"),
        ("broad in:/lib", "in:/lib"),
        ("broad -in:", "-in:\"/lib/2020/Petra\""),
        ("broad OR chain", "type:image OR type:video OR type:audio"),
        ("broad in: bare name", "in:Petra"),
    ];
    println!("| query | token | first page p50 ms | p95 ms | all results p50 ms |");
    let mut worst: f64 = 0.0;
    for (name, q) in queries {
        let mut first = Vec::new();
        for _ in 0..40 {
            let t = Instant::now();
            let items = worker::items(&conn, &cat, &mut index, q, Some(PAGE + 1)).unwrap();
            first.push(t.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(items);
        }
        let mut all = Vec::new();
        for _ in 0..5 {
            let t = Instant::now();
            let items = worker::items(&conn, &cat, &mut index, q, None).unwrap();
            all.push(t.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(items);
        }
        let (p50, p95) = (pct(&mut first, 0.5), pct(&mut first, 0.95));
        worst = worst.max(p95);
        println!(
            "| {name} | `{q}` | {p50:.2} | {p95:.2} | {:.1} |",
            pct(&mut all, 0.5)
        );
    }
    println!("worst p95 of the first page: {worst:.2} ms");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        worst <= 50.0,
        "first results over the 50 ms budget: {worst:.1} ms"
    );
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_tag_2_d_tags_on_100k_with_300k_tag_rows() {
    let dir = std::env::temp_dir().join(format!("lucidra-tag-perf-{}", std::process::id()));
    let cat = build(&dir);
    add_tags(&dir, &cat);
    let conn = db::open_reader(&dir).unwrap();
    let mut index = Index::default();
    worker::items(&conn, &cat, &mut index, "tag:cat", Some(PAGE + 1)).unwrap();

    for (name, q) in [
        ("tag:cat", "tag:cat"),
        ("bare cat", "cat"),
        ("bare arabic cat", "قطة"),
        ("negated -tag:cat", "-tag:cat"),
        ("is:panorama", "is:panorama"),
    ] {
        let mut times = Vec::new();
        for _ in 0..40 {
            let t = Instant::now();
            let items = worker::items(&conn, &cat, &mut index, q, Some(PAGE + 1)).unwrap();
            times.push(t.elapsed().as_secs_f64() * 1e3);
            std::hint::black_box(items);
        }
        let (p50, p95) = (pct(&mut times, 0.5), pct(&mut times, 0.95));
        println!("| {name} | `{q}` | {p50:.2} | {p95:.2} |");
        assert!(p95 <= 50.0, "{name} p95 {p95:.2} ms > 50 ms");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_cat_4_category_counts_on_100k() {
    let dir = std::env::temp_dir().join(format!("lucidra-cat-perf-{}", std::process::id()));
    let cat = build(&dir);
    for tagged in [false, true] {
        if tagged {
            add_tags(&dir, &cat);
        }
        let conn = db::open_reader(&dir).unwrap();
        let mut times = Vec::new();
        let mut tiles = 0;
        for _ in 0..20 {
            let t = Instant::now();
            tiles = summary::load(&conn).unwrap().len();
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let (p50, p95) = (pct(&mut times, 0.5), pct(&mut times, 0.95));
        println!("categories, tags {tagged}: {tiles} tiles, p50 {p50:.1} ms, p95 {p95:.1} ms");
        assert!(p50 <= 50.0, "over the 50 ms budget: {p50:.1} ms");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
