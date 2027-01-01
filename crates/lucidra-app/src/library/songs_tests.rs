// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SC-1 and AC-SC-3 in the app: only the song rows on screen and a screen around are asked,
//! stale asks are cancelled on scroll, a made cover arrives as a small row texture and fades in,
//! and a song with no cover is asked once.
use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use iced::futures::channel::mpsc;
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::ident::Id;
use lucidra_library::kind::Kind;
use lucidra_media::image::Ticket;

use super::{PITCH, ROW_PX, window};
use crate::library::{Inbox, Library, Thumb};

/// `n` songs in one folder `dir`, ids numbered from 1.
fn catalog(dir: &Path, n: usize) -> Catalog {
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: dir.to_path_buf(),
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
            name: OsString::from(format!("{i:05}.mp3")).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000,
            modified: 1000,
            duration_ms: 1000,
            favorite: false,
            file: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.songs.push(Song {
            item: i as u32,
            ..Song::default()
        });
    }
    cat
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-songs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn library(dir: &Path, n: usize) -> (Library, mpsc::UnboundedReceiver<Inbox>) {
    let mut l = Library::default();
    l.show(catalog(dir, n));
    l.cache = Some(dir.join("cache"));
    let (to, from) = mpsc::unbounded();
    l.to_app = Some(to);
    (l, from)
}

/// The song rows built and on screen (what the view draws and what is asked are one rule).
#[test]
fn ac_sc_1_the_window_is_the_screen_and_a_screen_around_it() {
    // 10,000 songs, a 600 px area, scrolled 5,000 px down
    let w = window(5000.0, 600.0, 10_000, 24.0);
    let (row_h, h) = (PITCH, 600.0);
    assert!(w.seen.start as f32 * row_h <= 5000.0 && w.seen.end as f32 * row_h >= 5600.0);
    assert!(w.seen.len() <= 13, "{:?}", w.seen);
    assert!(w.built.start <= w.seen.start && w.built.end >= w.seen.end);
    assert!(w.built.len() as f32 * row_h <= 3.0 * h + 2.0 * row_h);
    // the ends
    let top = window(0.0, 600.0, 10_000, 24.0);
    assert_eq!(top.built.start, 0);
    let end = window(1e9, 600.0, 10_000, 24.0);
    assert_eq!(end.built.end, 10_000);
    assert_eq!(window(0.0, 600.0, 0, 24.0).built, 0..0);
    assert_eq!(window(0.0, 600.0, 3, 24.0).built, 0..3);
}

/// AC-SC-1: 10,000 songs ask a few dozen covers; scrolling away cancels what left.
#[test]
fn ac_sc_1_only_the_rows_on_screen_and_around_are_asked_and_stale_asks_are_cancelled() {
    let dir = temp("ask");
    let (mut l, _from) = library(&dir, 10_000);
    l.songs_scroll = (0.0, 600.0);
    l.want_songs(24.0, 900.0);
    let first: HashSet<Id> = l.row_pending.keys().copied().collect();
    assert!(
        !first.is_empty() && first.len() <= 40,
        "{} asked",
        first.len()
    );
    let tickets: Vec<Ticket> = l.row_pending.values().map(|p| p.0.clone()).collect();
    l.songs_scroll = (300_000.0, 600.0);
    l.want_songs(24.0, 900.0);
    assert!(l.row_pending.keys().all(|id| !first.contains(id)));
    assert!(tickets.iter().all(Ticket::cancelled));
    // the page left: asked for nothing, nothing in flight
    l.want(None, lucidra_core::settings::GridLayout::Justified, 1200.0);
    assert!(l.row_pending.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Drives the library's inbox until `done` or a deadline.
fn pump(l: &mut Library, from: &mut mpsc::UnboundedReceiver<Inbox>, want: usize) {
    // (no clock: the worker answers in milliseconds, 20 million yields are a generous wait)
    let mut got = 0;
    for _ in 0..20_000_000 {
        if got >= want {
            break;
        }
        match from.try_recv() {
            Ok(Inbox::Thumb(id, px, fin, wrote)) => {
                l.thumb(id, px, fin, wrote, u64::MAX);
                got += usize::from(fin);
            }
            Ok(Inbox::Row(id, px, wrote)) => {
                l.row(id, px, wrote, u64::MAX);
                got += 1;
            }
            Ok(_) => {}
            Err(_) => std::thread::yield_now(),
        }
    }
    assert_eq!(got, want, "covers did not arrive");
}

/// AC-SC-1 and AC-SC-3: the folder's picture reaches the row as a small texture, fading in; a
/// folder without one gives each song a final "none" and nothing is asked again.
#[test]
fn ac_sc_1_a_cover_arrives_as_a_row_texture_that_fades_in_and_ac_sc_3_none_is_final() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let dir = temp("arrive");
    let (mut l, mut from) = library(&dir, 3);
    // a picture in the folder: 320 x 200 (a 2:1 cover is cropped to a square, 80 px)
    let jpeg = lucidra_media::image::testing::solid_jpeg(600, 375, [20, 120, 220]);
    std::fs::write(dir.join("cover.jpg"), jpeg).unwrap();
    for i in 0..3 {
        std::fs::write(dir.join(format!("{i:05}.mp3")), b"not really audio").unwrap();
    }
    l.songs_scroll = (0.0, 600.0);
    l.want_songs(24.0, 900.0);
    pump(&mut l, &mut from, 3);
    let cat = l.catalog.clone().unwrap();
    // Every cover registered a fade when it arrived. The fades share one clock (`fade_now`, moved
    // by each arrival), so on a slow runner (macOS CI) the first cover could be judged more than
    // THUMB_IN (160 ms) after it began and read as finished: judge them all at one instant.
    for it in &cat.items {
        assert!(
            l.fresh.contains_key(&it.id),
            "a cover made now is fading in"
        );
    }
    l.retime_fades(std::time::Instant::now());
    for it in &cat.items {
        match l.rows.peek(&it.id) {
            Some(Thumb::Picture { w, h, .. }) => assert_eq!((*w, *h), (ROW_PX, ROW_PX)),
            other => panic!("no cover for a song of that folder: {other:?}"),
        }
        assert!(
            l.thumb_alpha(&it.id) < 1.0,
            "a cover made now fades in (reduced {}, cpu {}, software adapter {})",
            lucidra_kit::motion::reduced(),
            lucidra_kit::fade::cpu(),
            lucidra_kit::glass::software_adapter_known()
        );
    }
    assert!(l.fading());
    // nothing is asked again for covers already there
    l.want_songs(24.0, 900.0);
    assert!(l.row_pending.is_empty());

    // a folder with no picture: final, and not asked again
    let none = temp("none");
    let (mut l, mut from) = library(&none, 2);
    for i in 0..2 {
        std::fs::write(none.join(format!("{i:05}.mp3")), b"not really audio").unwrap();
    }
    l.songs_scroll = (0.0, 600.0);
    l.want_songs(24.0, 900.0);
    pump(&mut l, &mut from, 2);
    assert!(
        cat.items
            .iter()
            .take(2)
            .all(|it| matches!(l.rows.peek(&it.id), None | Some(Thumb::None)))
    );
    assert!(l.row_pending.is_empty());
    l.want_songs(24.0, 900.0);
    assert!(
        l.row_pending.is_empty(),
        "a song with no cover is not retried"
    );
    let _ = (
        std::fs::remove_dir_all(&dir),
        std::fs::remove_dir_all(&none),
    );
}

type Ask = dyn Fn(&mut Library);

/// AC-SC-1 (review): a song's row cover is its own small picture; the 320 px thumbnail stays the
/// file's picture for the Folders grid. In both orders: All songs then Folders, Folders then All
/// songs, a folder tile of a song is a 320 px picture (not the stretched row texture) and the row
/// is the small square.
#[test]
fn ac_sc_1_the_row_cover_and_the_folder_tile_are_different_pictures_in_both_orders() {
    use crate::library::Which;
    use lucidra_core::settings::GridLayout;
    for songs_first in [true, false] {
        let dir = temp(if songs_first { "order-a" } else { "order-b" });
        let (mut l, mut from) = library(&dir, 2);
        std::fs::write(
            dir.join("cover.jpg"),
            lucidra_media::image::testing::solid_jpeg(600, 600, [200, 80, 20]),
        )
        .unwrap();
        for i in 0..2 {
            std::fs::write(dir.join(format!("{i:05}.mp3")), b"not really audio").unwrap();
        }
        l.songs_scroll = (0.0, 600.0);
        l.scroll.insert(Which::Folder(0), (0.0, 600.0, 900.0));
        let cat = l.catalog.clone().unwrap();
        let first = cat.items[0].id;
        let ask_songs = |l: &mut Library| l.want_songs(24.0, 900.0);
        let ask_folder =
            |l: &mut Library| l.want(Some(Which::Folder(0)), GridLayout::Square, 900.0);
        let (a, b): (&Ask, &Ask) = match songs_first {
            true => (&ask_songs, &ask_folder),
            false => (&ask_folder, &ask_songs),
        };
        a(&mut l);
        pump(&mut l, &mut from, 2);
        b(&mut l);
        pump(&mut l, &mut from, 2);
        match l.thumbs.peek(&first) {
            Some(Thumb::Picture { w, h, .. }) => {
                assert_eq!(
                    (*w, *h),
                    (320, 320),
                    "the folder tile is the 320 px thumbnail"
                )
            }
            other => panic!("folder tile: {other:?} (songs first: {songs_first})"),
        }
        match l.rows.peek(&first) {
            Some(Thumb::Picture { w, h, .. }) => assert_eq!((*w, *h), (ROW_PX, ROW_PX)),
            other => panic!("row: {other:?} (songs first: {songs_first})"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// AC-SC-1 (review): a taller window shows more song rows, and their covers are asked without a
/// scroll (the list reports its height only when scrolled).
#[test]
fn ac_sc_1_a_window_resize_asks_the_covers_of_the_rows_it_now_shows() {
    use crate::app::{Message, State};
    use crate::route::Route;
    let dir = temp("resize");
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.settings.library.music_view = lucidra_core::music_view::MusicView::Songs;
    s.window_size = iced::Size::new(1280.0, 400.0);
    s.library.show(catalog(&dir, 1000));
    s.library.cache = Some(dir.join("cache"));
    let (to, _from) = mpsc::unbounded();
    s.library.to_app = Some(to);
    let _ = s.update(Message::Go(Route::Music));
    // (scrolled once: the list has reported its own height, 300, which a resize does not update)
    let _ = s.update(Message::Library(crate::library::Msg::SongsScrolled(
        0.0, 300.0,
    )));
    let small = s.library.row_pending.len();
    assert!(small > 0);
    let id = iced::window::Id::unique();
    let _ = s.update(Message::WindowResized(id, iced::Size::new(1280.0, 1400.0)));
    let big = s.library.row_pending.len();
    assert!(
        big > small + 10,
        "{small} asked at 400 px, {big} at 1400 px"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
