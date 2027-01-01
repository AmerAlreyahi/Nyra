// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-4: a frame of All songs over a 10,000-song library, as a frame builds it (one `view` and
//! one layout), with the plain tiles and with every row on screen holding its cover, scrolled
//! to the top, the middle and the end; and what asking for the covers of the rows on screen costs.
//! Release build, CPU side:
//! `cargo test --release -p lucidra-app --test song_covers_perf -- --ignored --nocapture`.
use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Msg, Thumb, songs};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

fn catalog(n: usize) -> Catalog {
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/music"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    for i in 0..n {
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: 0,
            name: OsString::from(format!("{i:05}.flac")).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000,
            modified: 1000,
            duration_ms: 200_000,
            favorite: false,
            file: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.songs.push(Song {
            item: i as u32,
            title: Some(format!("Song number {i}").into()),
            artist: Some(format!("Artist {}", i / 12).into()),
            album: Some(format!("Album {}", i / 12).into()),
            ..Song::default()
        });
    }
    cat
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_sc_4_a_frame_of_all_songs_over_ten_thousand_songs() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1280.0, 800.0);
    s.settings.library.music_view = lucidra_core::music_view::MusicView::Songs;
    s.library.show(catalog(10_000));
    let _ = s.update(Message::Go(Route::Music));
    let cat = s.library.catalog.clone().unwrap();
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut frame = |s: &State| -> f64 {
        let t = Instant::now();
        let view = lucidra_app::view::view(s);
        let _ = iced_runtime::user_interface::UserInterface::build(
            view,
            s.window_size,
            iced_runtime::user_interface::Cache::default(),
            &mut r,
        );
        t.elapsed().as_secs_f64() * 1e3
    };
    let handle = lucidra_kit::upload::handle(80, 80, vec![90; 80 * 80 * 4]);
    let mut worst = 0.0f64;
    for (label, y) in [("top", 0.0), ("middle", 260_000.0), ("end", 1e9)] {
        let _ = s.update(Message::Library(Msg::SongsScrolled(y, 640.0)));
        let w = songs::window(y, 640.0, 10_000, 24.0);
        let plain = (0..30).map(|_| frame(&s)).fold(f64::MAX, f64::min);
        for song in &cat.songs[w.built.clone()] {
            let id = cat.items[song.item as usize].id;
            s.library.rows.insert(
                id,
                Thumb::Picture {
                    handle: handle.clone(),
                    w: 80,
                    h: 80,
                    final_: true,
                    tier: 320,
                },
                80 * 80 * 4,
            );
        }
        let covers = (0..30).map(|_| frame(&s)).fold(f64::MAX, f64::min);
        eprintln!(
            "all songs, 10k, {label}: {} rows built, plain tiles {plain:.2} ms, with covers {covers:.2} ms",
            w.built.len()
        );
        worst = worst.max(plain).max(covers);
    }
    // what asking costs: the window, the pending map, the pool's jobs (no cache: the jobs end at once)
    let dir = std::env::temp_dir().join(format!("lucidra-song-perf-{}", std::process::id()));
    s.library.attach_cache(dir.clone());
    let t = Instant::now();
    for k in 0..200 {
        let _ = s.update(Message::Library(Msg::SongsScrolled(k as f32 * 52.0, 640.0)));
    }
    eprintln!(
        "asking after each of 200 scroll steps: {:.3} ms per step",
        t.elapsed().as_secs_f64() * 1e3 / 200.0
    );
    let _ = std::fs::remove_dir_all(&dir);
    assert!(worst < 16.0, "{worst}");
}
