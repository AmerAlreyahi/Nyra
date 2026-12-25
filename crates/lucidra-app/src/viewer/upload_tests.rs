// SPDX-License-Identifier: GPL-3.0-or-later
//! The upload scheduler (docs/specs/open-lag.md): AC-OL-1 (no uploads while moving, the photo
//! first, one neighbour a frame), AC-OL-5 (never fewer pixels).
use super::*;
use crate::library::Cover;
use crate::viewer::tests::serial;

const WINDOW: Size = Size::new(800.0, 600.0);

fn paths() -> Vec<PathBuf> {
    (0..5)
        .map(|i| PathBuf::from(format!("/photos/IMG_{i}.jpg")))
        .collect()
}

fn pixels(w: u32, h: u32) -> (u32, u32, Vec<u8>) {
    (w, h, vec![90; (w * h * 4) as usize])
}

/// The Viewer open on photo 2 of 5 (so ±2 are all there), with a 640 px cover when asked.
fn open(cover: bool) -> Viewer {
    let mut v = Viewer::default();
    let cover = cover.then(|| Cover {
        handle: lucidra_kit::upload::handle(640, 427, vec![0; 640 * 427 * 4]),
        w: 640,
        h: 427,
    });
    let _ = v.open_list(paths(), 2, WINDOW, cover);
    v
}

fn level(v: &Viewer, i: usize, stage: Stage, w: u32, h: u32) -> Done {
    v.decoded_level(&paths()[i], stage, pixels(w, h))
        .expect("the slot exists")
}

fn parked(v: &Viewer) -> Vec<PathBuf> {
    v.hold
        .parked
        .iter()
        .filter_map(|d| match d {
            Done::Level { path, .. } => Some(path.clone()),
            _ => None,
        })
        .collect()
}

/// AC-OL-1: a level that decodes while the page grows in or the photo slides is held, not handed
/// to the renderer (its task has no upload in it); the cover keeps showing.
#[test]
fn ac_ol_1_a_level_that_lands_while_moving_is_held() {
    let _one = serial();
    let mut v = open(true);
    v.set_moving(true);
    for i in 0..5 {
        let d = level(&v, i, Stage::Screen, 64, 48);
        assert_eq!(v.done(d).units(), 0, "photo {i}: no upload while moving");
    }
    assert!(v.holding());
    assert_eq!(parked(&v).len(), 5);
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Thumb
    );
    // (not moving: it goes at once, as before)
    let mut v = open(true);
    let d = level(&v, 2, Stage::Screen, 64, 48);
    assert_eq!(v.done(d).units(), 1);
    assert!(!v.holding());
}

/// AC-OL-1: when the motion settles the photo on screen is let go first, then one neighbour a
/// frame, nearest first.
#[test]
fn ac_ol_1_the_photo_first_then_one_neighbour_per_frame() {
    let _one = serial();
    let mut v = open(true);
    v.set_moving(true);
    // (they land far side first: the order they were let go in is not the order they came)
    for i in [4, 0, 3, 1, 2] {
        let d = level(&v, i, Stage::Screen, 64, 48);
        let _ = v.done(d);
    }
    assert_eq!(v.pump(true).units(), 0, "still moving: nothing is let go");
    assert_eq!(parked(&v).len(), 5);
    let mut left = Vec::new();
    for frame in 0..5 {
        let task = v.pump(false);
        assert_eq!(task.units(), 1, "frame {frame}: exactly one upload");
        left.push(parked(&v).len());
        assert!(
            !parked(&v).contains(&paths()[2]),
            "frame {frame}: the photo on screen went first"
        );
    }
    assert_eq!(left, [4, 3, 2, 1, 0]);
    assert!(!v.holding());
    assert_eq!(v.pump(false).units(), 0, "nothing left");
}

/// AC-OL-1: the neighbours leave in window order: ±1 before ±2.
#[test]
fn ac_ol_1_neighbours_leave_nearest_first() {
    let _one = serial();
    let mut v = open(true);
    v.set_moving(true);
    for i in [0, 4, 1, 3] {
        let d = level(&v, i, Stage::Screen, 64, 48);
        let _ = v.done(d);
    }
    let order: Vec<usize> = (0..4)
        .map(|_| {
            let before = parked(&v);
            let _ = v.pump(false);
            let after = parked(&v);
            let gone = before.iter().find(|p| !after.contains(p)).unwrap();
            paths().iter().position(|p| p == gone).unwrap()
        })
        .collect();
    assert!(
        order[..2].iter().all(|i| *i == 1 || *i == 3)
            && order[2..].iter().all(|i| *i == 0 || *i == 4),
        "±1 first, then ±2: {order:?}"
    );
}

/// AC-OL-1: a better level of a held photo replaces the one held (its upload is saved), and a
/// worse one arriving late is dropped.
#[test]
fn ac_ol_1_one_held_level_per_photo_the_best() {
    let _one = serial();
    let mut v = open(true);
    v.set_moving(true);
    let d = level(&v, 3, Stage::Preview, 800, 533);
    let _ = v.done(d);
    let d = level(&v, 3, Stage::Screen, 64, 48);
    let _ = v.done(d);
    assert_eq!(parked(&v).len(), 1);
    let d = level(&v, 3, Stage::Preview, 800, 533);
    let _ = v.done(d);
    let Some(Done::Level { level, .. }) = v.hold.parked.first() else {
        panic!("held");
    };
    assert_eq!(level.stage, Stage::Screen, "the better one is kept");
}

/// AC-OL-1: with nothing on screen yet (no cover, nothing decoded) the photo's first level is not
/// held: a blank stage for the length of the grow is worse than one upload, and a held photo that
/// becomes the current one with nothing to show is let go at once.
#[test]
fn ac_ol_1_a_blank_stage_does_not_wait_for_the_motion() {
    let _one = serial();
    let mut v = open(false);
    v.set_moving(true);
    let d = level(&v, 2, Stage::Preview, 64, 48);
    assert_eq!(v.done(d).units(), 1, "the photo on screen has nothing yet");
    let d = level(&v, 3, Stage::Screen, 64, 48);
    assert_eq!(v.done(d).units(), 0, "a neighbour waits");
    // (a step makes the neighbour current while it slides; its held level comes out at once)
    let mut v = open(false);
    v.set_moving(true);
    let d = level(&v, 3, Stage::Screen, 64, 48);
    let _ = v.done(d);
    v.index = 3;
    assert_eq!(v.pump(true).units(), 1, "blank and current: not held");
}

/// AC-OL-1: closing the Viewer lets go of what was held.
#[test]
fn ac_ol_1_closing_drops_what_was_held() {
    let _one = serial();
    let mut v = open(true);
    v.set_moving(true);
    let d = level(&v, 3, Stage::Screen, 64, 48);
    let _ = v.done(d);
    assert!(v.holding());
    let _ = v.close();
    assert!(!v.holding());
}

/// AC-OL-5: a picture is never replaced by one with fewer pixels: a 160 px embedded preview does
/// not replace the 640 px thumbnail the grid held; a screen level (sized to the window) does.
#[test]
fn ac_ol_5_a_small_preview_never_replaces_a_sharper_thumbnail() {
    let _one = serial();
    let mut v = open(true);
    let preview = level(&v, 2, Stage::Preview, 160, 107);
    let Done::Level { level: small, .. } = &preview else {
        panic!("a level");
    };
    let small = small.clone();
    assert!(!better(v.slot().unwrap().level.as_ref(), &small, false));
    assert_eq!(v.done(preview).units(), 0, "not even uploaded");
    assert!(!v.holding());
    // (a landed one is refused too: the shown level stays)
    let path = paths()[2].clone();
    let generation = v.images.peek(&path).unwrap().generation;
    v.allocated(&path, generation, small);
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Thumb
    );
    // a preview with as many pixels, and any screen level, do replace it
    let big = level(&v, 2, Stage::Preview, 800, 533);
    let Done::Level { level: big, .. } = &big else {
        panic!("a level");
    };
    assert!(better(v.slot().unwrap().level.as_ref(), big, false));
    let screen = level(&v, 2, Stage::Screen, 400, 267);
    let Done::Level { level: screen, .. } = &screen else {
        panic!("a level");
    };
    assert!(better(v.slot().unwrap().level.as_ref(), screen, false));
}
