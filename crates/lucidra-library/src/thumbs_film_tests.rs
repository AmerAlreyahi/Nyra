// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-2: a film's frame goes through the photo thumbnails' cache, order and cancellation.
use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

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
        false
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
        "written to thumbs/320-v2/{{aa}}/{{id}}"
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
    let source = |_: &Path, _: &Path, _: &mut dyn FnMut(&[u8]) -> bool| {
        ticket.cancel();
        false
    };
    let got = load_or_make(&cache, &[2; 32], &d, Kind::Video, &ticket, |_| {}, &source);
    assert!(matches!(got, Made::Cancelled), "{got:?}");
    let _ = fs::remove_dir_all(&d);
}

/// Ages a folder. Windows refuses a plain open of a directory: it wants the backup-semantics
/// flag (to open one) and the write-attributes right (to set its time).
fn set_dir_modified(dir: &Path, when: SystemTime) {
    let mut o = fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        o.access_mode(0x0100 /* FILE_WRITE_ATTRIBUTES */)
            .custom_flags(0x0200_0000 /* FILE_FLAG_BACKUP_SEMANTICS */);
    }
    #[cfg(not(windows))]
    o.read(true);
    o.open(dir).unwrap().set_modified(when).unwrap();
}

#[test]
fn review_the_trim_removes_stale_frame_files_but_not_a_running_grabs() {
    let d = temp("scratch");
    let dir = scratch(&d).join("p1-abc");
    fs::create_dir_all(&dir).unwrap();
    let (stale, live) = (dir.join("a.tmp.jpg"), dir.join("b.tmp.jpg"));
    fs::write(&stale, b"half a frame").unwrap();
    fs::write(&live, b"being written").unwrap();
    let old = SystemTime::now() - Duration::from_secs(120);
    fs::OpenOptions::new()
        .write(true)
        .open(&stale)
        .unwrap()
        .set_modified(old)
        .unwrap();
    // a killed helper's empty folder, long unused
    let empty = scratch(&d).join("p2-def");
    fs::create_dir_all(&empty).unwrap();
    set_dir_modified(&empty, old);
    trim(&d, 1 << 30);
    assert!(!empty.exists(), "an old empty folder goes");
    assert!(!stale.exists(), "a kill's leftover goes");
    assert!(live.exists(), "a file a grab may be about to read stays");
    assert_eq!(thumbs::usage(&d), 0, "frame files are not thumbnails");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn review_a_film_whose_grabber_is_stuck_is_not_a_final_placeholder() {
    let d = temp("stuck");
    let cache = d.join("cache");
    let stuck = |_: &Path, _: &Path, _: &mut dyn FnMut(&[u8]) -> bool| true;
    let got = load_or_make(
        &cache,
        &[6; 32],
        &d,
        Kind::Video,
        &Ticket::new(),
        |_| {},
        &stuck,
    );
    assert!(matches!(got, Made::Cancelled), "{got:?}");
    let _ = fs::remove_dir_all(&d);
}
