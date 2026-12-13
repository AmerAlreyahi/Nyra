// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-VT-1: the frame choice (black frames skipped), with a fake source of JPEGs. The real grab is
//! tested in `lucidra-player` (tests/grab.rs); the whole path in `thumbs::tests`.
use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use lucidra_media::image::testing::solid_jpeg;

use super::*;

fn grey(v: u8) -> Vec<u8> {
    solid_jpeg(640, 360, [v, v, v])
}

/// A source that gives `frames` in order while the callback says "keep going", counting.
fn gives(frames: &[Vec<u8>], asked: &Rc<Cell<usize>>) -> Box<SourceFn> {
    let (frames, asked) = (frames.to_vec(), asked.clone());
    Box::new(move |_, _, accept| {
        for f in &frames {
            asked.set(asked.get() + 1);
            if accept(f) {
                break;
            }
        }
        false
    })
}

fn luma_of(px: &Rgba) -> f32 {
    mean_luma(px)
}

#[test]
fn ac_vt_1_a_good_first_frame_is_the_thumbnail() {
    let frames = [grey(120), grey(200), grey(60)];
    let asked = Rc::new(Cell::new(0));
    let Found::Frame(got) = best(&*gives(&frames, &asked), Path::new("f.mp4"), Path::new("s"))
    else {
        panic!("no frame")
    };
    assert_eq!(asked.get(), 1, "the later positions are not even taken");
    assert!((luma_of(&got) - 120.0).abs() < 4.0);
    assert_eq!((got.width, got.height), (320, 180));
}

#[test]
fn ac_vt_1_a_nearly_black_frame_is_skipped_for_the_next_position() {
    let frames = [grey(5), grey(15), grey(90)];
    let asked = Rc::new(Cell::new(0));
    let Found::Frame(got) = best(&*gives(&frames, &asked), Path::new("f.mp4"), Path::new("s"))
    else {
        panic!("no frame")
    };
    assert_eq!(asked.get(), 3, "10 % and 25 % were too dark, 50 % was kept");
    assert!((luma_of(&got) - 90.0).abs() < 4.0);
}

#[test]
fn ac_vt_1_all_dark_keeps_the_brightest() {
    let frames = [grey(2), grey(12), grey(7)];
    let asked = Rc::new(Cell::new(0));
    let Found::Frame(got) = best(&*gives(&frames, &asked), Path::new("f.mp4"), Path::new("s"))
    else {
        panic!("no frame")
    };
    assert_eq!(asked.get(), 3);
    assert!((luma_of(&got) - 12.0).abs() < 4.0, "{}", luma_of(&got));
}

#[test]
fn ac_vt_1_no_frames_or_an_undecodable_one_is_no_thumbnail() {
    let asked = Rc::new(Cell::new(0));
    assert!(matches!(
        best(&none, Path::new("f.mp4"), Path::new("s")),
        Found::None
    ));
    let junk = [b"not a jpeg".to_vec()];
    assert!(matches!(
        best(&*gives(&junk, &asked), Path::new("f.mp4"), Path::new("s")),
        Found::None
    ));
}

#[test]
fn ac_vt_1_the_dark_limit_is_a_mean_luma_of_16() {
    let px = |v: u8| Rgba {
        width: 4,
        height: 4,
        pixels: [v, v, v, 255].repeat(16),
    };
    assert!(mean_luma(&px(15)) < DARK_BELOW);
    assert!(mean_luma(&px(16)) >= DARK_BELOW);
}

#[test]
fn review_a_stuck_source_is_later_not_never() {
    let stuck = |_: &Path, _: &Path, _: &mut dyn FnMut(&[u8]) -> bool| true;
    assert!(matches!(
        best(&stuck, Path::new("f.mp4"), Path::new("s")),
        Found::Later
    ));
}
