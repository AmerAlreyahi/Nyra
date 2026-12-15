// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/thumb-tiers.md: sharp thumbnails in three sizes (AC-TT-1..5), on the disk cache.
use std::cell::{Cell, RefCell};
use std::fs;
use std::path::{Path, PathBuf};

use lucidra_media::image::testing::solid_jpeg;
use lucidra_media::image::{Rgba, Ticket};

use crate::frames;
use crate::kind::Kind;
use crate::thumbs::{self, Made, file_at, load_or_make, load_or_make_at, trim};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-tiers-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn make(cache: &Path, id: &[u8; 32], photo: &Path, side: u32, shown: &RefCell<Vec<Rgba>>) -> Made {
    load_or_make_at(
        cache,
        id,
        photo,
        Kind::Image,
        side,
        &Ticket::new(),
        |p| shown.borrow_mut().push(p),
        &frames::none,
    )
}

fn photo(d: &Path) -> PathBuf {
    let p = d.join("big.jpg");
    fs::write(&p, solid_jpeg(3000, 2000, [200, 100, 50])).unwrap();
    p
}

/// AC-TT-1: each tier has its own folder beside today's, named by its long side.
#[test]
fn ac_tt_1_tiers_live_in_folders_beside_the_320_one() {
    let c = Path::new("c");
    let id = [3u8; 32];
    assert_eq!(thumbs::file(c, &id), file_at(c, &id, 320));
    for t in [320, 640, 1280] {
        let f = file_at(c, &id, t);
        assert!(
            f.starts_with(c.join("thumbs").join(format!("{t}-v2"))),
            "{f:?}"
        );
    }
}

/// AC-TT-3 and AC-TT-4: a tier is made only when asked, from the real image (not the 320 file).
#[test]
fn ac_tt_3_ac_tt_4_a_tier_is_made_only_when_asked_from_the_real_photo() {
    let d = temp("only");
    let (cache, p, id) = (d.join("cache"), photo(&d), [1u8; 32]);
    let shown = RefCell::new(Vec::new());
    let Made::Picture(a) = make(&cache, &id, &p, 320, &shown) else {
        panic!("no 320")
    };
    assert_eq!((a.width, a.height), (320, 213));
    assert!(!file_at(&cache, &id, 640).exists(), "nothing pre-made");
    assert!(!file_at(&cache, &id, 1280).exists());
    let Made::Picture(b) = make(&cache, &id, &p, 1280, &shown) else {
        panic!("no 1280")
    };
    assert_eq!(
        (b.width, b.height),
        (1280, 853),
        "a real decode, not an upscale"
    );
    assert!(file_at(&cache, &id, 1280).exists());
    assert!(!file_at(&cache, &id, 640).exists(), "only the tier asked");
    // the source gone: each tier answers from its own file
    fs::remove_file(&p).unwrap();
    assert!(matches!(make(&cache, &id, &p, 1280, &shown), Made::Picture(r) if r.width == 1280));
    assert!(matches!(make(&cache, &id, &p, 640, &shown), Made::None));
    let _ = fs::remove_dir_all(&d);
}

/// AC-TT-2: while the sharp tier is made, the best smaller tier on the disk is shown at once
/// (before the slow part, never empty).
#[test]
fn ac_tt_2_the_smaller_tier_on_disk_is_shown_before_the_sharp_one_is_made() {
    let d = temp("show");
    let (cache, p, id) = (d.join("cache"), photo(&d), [2u8; 32]);
    let none = RefCell::new(Vec::new());
    make(&cache, &id, &p, 320, &none);
    make(&cache, &id, &p, 640, &none);
    let shown = RefCell::new(Vec::new());
    let Made::Picture(big) = make(&cache, &id, &p, 1280, &shown) else {
        panic!()
    };
    let shown = shown.into_inner();
    assert_eq!(shown.len(), 1, "one picture shown first");
    assert_eq!(shown[0].width, 640, "the largest smaller tier");
    assert_eq!(big.width, 1280);
    // a cache hit shows nothing first: it IS the answer
    let again = RefCell::new(Vec::new());
    make(&cache, &id, &p, 1280, &again);
    assert!(again.borrow().is_empty());
    let _ = fs::remove_dir_all(&d);
}

/// AC-TT-4: a film is grabbed again at the tier's size, once per tier (the grab is the frame at
/// its own size; the tier is how far it is decoded down).
#[test]
fn ac_tt_4_a_film_is_grabbed_once_per_tier_at_the_tier_size() {
    let d = temp("film");
    let (cache, id) = (d.join("cache"), [4u8; 32]);
    let film = d.join("f.mp4");
    fs::write(&film, b"film").unwrap();
    let grabs = Cell::new(0);
    let source = |_: &Path, _: &Path, accept: &mut dyn FnMut(&[u8]) -> bool| {
        grabs.set(grabs.get() + 1);
        accept(&solid_jpeg(1920, 1080, [90, 120, 150]));
        false
    };
    let ask = |side| {
        load_or_make_at(
            &cache,
            &id,
            &film,
            Kind::Video,
            side,
            &Ticket::new(),
            |_| {},
            &source,
        )
    };
    for (side, want) in [(320, (320, 180)), (1280, (1280, 720))] {
        let Made::Picture(f) = ask(side) else {
            panic!("no frame at {side}")
        };
        assert_eq!((f.width, f.height), want);
    }
    assert_eq!(grabs.get(), 2);
    ask(1280);
    ask(320);
    assert_eq!(grabs.get(), 2, "each tier is grabbed once, then cached");
    let _ = fs::remove_dir_all(&d);
}

/// AC-TT-5: the trim and Clear cover every tier.
#[test]
fn ac_tt_5_usage_trim_and_clear_cover_every_tier() {
    let d = temp("trim");
    let (cache, p) = (d.join("cache"), photo(&d));
    let none = RefCell::new(Vec::new());
    for (n, side) in [(1u8, 320), (2, 640), (3, 1280)] {
        make(&cache, &[n; 32], &p, side, &none);
    }
    let used = thumbs::usage(&cache);
    let size = |t, n| fs::metadata(file_at(&cache, &[n; 32], t)).unwrap().len();
    assert_eq!(used, size(320, 1) + size(640, 2) + size(1280, 3));
    assert!(size(1280, 3) > size(640, 2) && size(640, 2) > size(320, 1));
    // a trim keeps the tier folders (they are the current version) and drops the oldest first
    assert_eq!(trim(&cache, u64::MAX), used);
    assert!(file_at(&cache, &[3; 32], 1280).exists());
    let left = trim(&cache, size(1280, 3));
    assert!(left < used);
    assert_eq!(thumbs::clear(&cache), left);
    assert_eq!(thumbs::usage(&cache), 0);
    assert!(!file_at(&cache, &[3; 32], 1280).exists());
    let _ = fs::remove_dir_all(&d);
}

/// AC-TT-1 (the base tier is today's): `load_or_make` is the 320 one.
#[test]
fn ac_tt_1_load_or_make_is_the_base_tier() {
    let d = temp("base");
    let (cache, p, id) = (d.join("cache"), photo(&d), [5u8; 32]);
    let Made::Picture(a) = load_or_make(
        &cache,
        &id,
        &p,
        Kind::Image,
        &Ticket::new(),
        |_| {},
        &frames::none,
    ) else {
        panic!()
    };
    assert_eq!(a.width, 320);
    assert!(file_at(&cache, &id, 320).exists());
    let _ = fs::remove_dir_all(&d);
}
