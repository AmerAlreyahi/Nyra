// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-2: a film's frame goes through the photo thumbnails' cache, order and cancellation.
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use lucidra_media::image::Ticket;
use lucidra_media::image::testing::solid_jpeg;

use crate::frames;
use crate::kind::Kind;
use crate::thumbs::{self, Made, file, load_or_make, scratch, trim};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-film-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn ac_vt_2_a_film_frame_is_cached_once_like_a_photo() {
    let d = temp("cached");
    let cache = d.join("cache");
    let id = [9u8; 32];
    let film = d.join("film.mp4");
    fs::write(&film, b"a film").unwrap();
    let grabs = Cell::new(0);
    let source = |_: &Path, _: &Path, accept: &mut dyn FnMut(&[u8]) -> bool| {
        grabs.set(grabs.get() + 1);
        accept(&solid_jpeg(1280, 720, [90, 120, 150]));
    };
    let first = load_or_make(
        &cache,
        &id,
        &film,
        Kind::Video,
        &Ticket::new(),
        |_| {},
        &source,
    );
    let Made::Picture(px) = first else {
        panic!("no thumbnail: {first:?}")
    };
    assert_eq!((px.width, px.height), (320, 180));
    assert!(
        file(&cache, &id).exists(),
        "written to thumbs/320/{{aa}}/{{id}}"
    );
    // the second time (a new session, a scroll back) it is the cache's: the film is not opened,
    // and the file may even be gone
    fs::remove_file(&film).unwrap();
    let again = load_or_make(
        &cache,
        &id,
        &film,
        Kind::Video,
        &Ticket::new(),
        |_| {},
        &source,
    );
    assert!(matches!(again, Made::Picture(_)));
    assert_eq!(grabs.get(), 1, "made once, never again");
    // Settings › Library › Clear takes it like any other
    assert!(thumbs::clear(&cache) > 0);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_vt_2_a_film_without_a_frame_is_a_final_placeholder_and_writes_nothing() {
    let d = temp("none");
    let cache = d.join("cache");
    let got = load_or_make(
        &cache,
        &[1; 32],
        &d,
        Kind::Video,
        &Ticket::new(),
        |_| {},
        &frames::none,
    );
    assert!(matches!(got, Made::None), "{got:?}");
    assert!(!file(&cache, &[1; 32]).exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_vt_2_a_film_whose_tile_scrolled_away_is_asked_again_later() {
    let d = temp("cancel");
    let cache = d.join("cache");
    let ticket = Ticket::new();
    let source = |_: &Path, _: &Path, _: &mut dyn FnMut(&[u8]) -> bool| ticket.cancel();
    let got = load_or_make(&cache, &[2; 32], &d, Kind::Video, &ticket, |_| {}, &source);
    assert!(matches!(got, Made::Cancelled), "{got:?}");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ac_vt_2_a_frame_file_a_kill_left_behind_is_trimmed_with_the_cache() {
    let d = temp("scratch");
    fs::create_dir_all(scratch(&d)).unwrap();
    let stray = scratch(&d).join("frame-1-0.tmp");
    fs::write(&stray, b"half a frame").unwrap();
    trim(&d, 1 << 30);
    assert!(!stray.exists());
    let _ = fs::remove_dir_all(&d);
}
