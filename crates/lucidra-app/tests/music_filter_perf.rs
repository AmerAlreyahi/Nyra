// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MF-4: filtering 10,000 songs takes 16 ms or less (it runs on a worker; the list shows the last
//! answer until it comes). The filter's whole job, as the worker runs it ([`music_filter::run`]:
//! the matching songs and, with a chip open, its checklist with counts), over a library of 10,000
//! songs in 1,000 folders, 800 artists, 1,000 albums, 24 genres, 60 years and four formats.
//! Release build, CPU side:
//! `cargo test --release -p lucidra-app --test music_filter_perf -- --ignored --nocapture`.
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use lucidra_app::music_filter::{Field, Filter, apply, run};
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

/// `n` songs: folder `i / 10` (under 20 parents), artist `i % 800`, album `i % 1000`.
fn catalog(n: usize) -> Catalog {
    let dir = |parent: Option<u32>, name: String| Dir {
        root: 0,
        parent,
        name: OsString::from(name),
        children: Vec::new(),
        items: Vec::new(),
        total: 0,
        bytes: 0,
    };
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/music"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![dir(None, String::new())],
        ..Catalog::default()
    };
    for p in 0..20 {
        cat.dirs.push(dir(Some(0), format!("Genre folder {p}")));
    }
    for f in 0..n.div_ceil(10) {
        cat.dirs
            .push(dir(Some(1 + (f % 20) as u32), format!("Album folder {f}")));
    }
    let ext = ["flac", "mp3", "m4a", "opus"];
    for i in 0..n {
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: 21 + (i / 10) as u32,
            name: OsString::from(format!("{i:05}.{}", ext[i % 4])).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000,
            modified: 1000,
            duration_ms: 1000,
            favorite: false,
            file: 0,
        });
        // (one song in twenty has no tags: a folder of recordings)
        let tagged = i % 20 != 7;
        cat.songs.push(Song {
            item: i as u32,
            title: Some(format!("Song number {i}").into()),
            artist: tagged.then(|| format!("Artist {}", i % 800).into()),
            album: tagged.then(|| format!("Album {}", i % 1000).into()),
            genre: tagged.then(|| format!("Genre {}", i % 24).into()),
            year: if tagged { 1960 + (i % 60) as u16 } else { 0 },
            ..Song::default()
        });
    }
    cat
}

fn filters() -> Vec<(&'static str, Filter, Option<Field>)> {
    let pick = |p: &[(Field, &str)], words: &str| Filter {
        words: words.into(),
        picks: p.iter().map(|(f, v)| (*f, (*v).into())).collect(),
        hearts: false,
        ..Filter::default()
    };
    vec![
        ("words (one word)", pick(&[], "number 77"), None),
        ("words (no match)", pick(&[], "zzzz qqqq"), None),
        (
            "one artist",
            pick(&[(Field::Artist, "artist 12")], ""),
            None,
        ),
        (
            "3 artists + years 1960-1999 + mp3",
            pick(
                &[
                    (Field::Artist, "Artist 1"),
                    (Field::Artist, "Artist 2"),
                    (Field::Artist, "Artist 3"),
                    (Field::Year, "1960-1999"),
                    (Field::Format, "mp3"),
                ],
                "",
            ),
            None,
        ),
        (
            "a folder",
            pick(&[(Field::Folder, "Genre folder 3/Album folder 23")], ""),
            None,
        ),
        (
            "genre + checklist of albums",
            pick(&[(Field::Genre, "Genre 5")], ""),
            Some(Field::Album),
        ),
        (
            "years 1970-1989 + checklist of artists",
            pick(&[(Field::Year, "1970-1989")], "song"),
            Some(Field::Artist),
        ),
        (
            "nothing picked + checklist of folders",
            pick(&[], ""),
            Some(Field::Folder),
        ),
    ]
}

/// The medians of 25 runs, in ms.
fn median(f: impl Fn()) -> f64 {
    let mut t: Vec<f64> = (0..25)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        })
        .collect();
    t.sort_by(f64::total_cmp);
    t[12]
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_mf_4_filtering_ten_thousand_songs_takes_16_ms_or_less() {
    let cat = catalog(10_000);
    let mut worst = 0.0f64;
    for (label, f, want) in filters() {
        let ms = median(|| {
            std::hint::black_box(run(&f, &cat, want));
        });
        let hits = apply(&f, &cat).len();
        eprintln!("{label}: {hits} songs, {ms:.2} ms");
        worst = worst.max(ms);
    }
    eprintln!("worst median: {worst:.2} ms");
    assert!(worst <= 16.0, "{worst} ms");
}

/// The same work in a debug build must not be slow in kind (no quadratic step): a generous bound
/// that catches that, the real budget is the measurement above.
#[test]
fn ac_mf_4_the_work_is_linear_even_unoptimised() {
    let cat = catalog(10_000);
    for (label, f, want) in filters() {
        let t = Instant::now();
        let a = run(&f, &cat, want);
        let ms = t.elapsed().as_secs_f64() * 1e3;
        assert!(ms < 500.0, "{label}: {ms} ms for {} songs", a.hits.len());
    }
}
