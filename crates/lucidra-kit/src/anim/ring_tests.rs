// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use iced::{Point, Size};

use super::super::super::fade;
use super::*;

fn rect(x: f32) -> Rectangle {
    Rectangle::new(Point::new(x, 10.0), Size::new(40.0, 20.0))
}

fn gpu() {
    fade::set_cpu(false);
    motion::set_reduced(false);
}

/// One frame of a window with the keyboard on `target`, as iced runs it: the root begins the
/// frame, the focused control's `update` places the ring, then it is drawn. Returns where the
/// ring is drawn and whether the frame asked for another.
fn frame_at(now: Instant, target: Rectangle) -> (Rectangle, bool) {
    let mut messages: Vec<()> = vec![];
    let mut shell = Shell::new(&mut messages);
    begin(now);
    frame(target, 4.0, &mut shell);
    let drawn = at(target, 4.0).0;
    (
        drawn,
        shell.redraw_request() != iced::window::RedrawRequest::Wait,
    )
}

/// AC-ML-6 (GLIDE): the first ring appears in place; a ring that moves to the next control
/// glides there (between the two mid-way, on it after), and its clock stops after.
#[test]
fn ac_ml_6_the_focus_ring_glides_between_controls() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    reset(t0);
    assert_eq!(frame_at(t0, rect(10.0)).0, rect(10.0), "appears in place");
    assert_eq!(frame_at(ms(100), rect(10.0)), (rect(10.0), false), "still");
    // focus moves: from where the ring is (at the frame the move was seen)
    let (at_move, asks) = frame_at(ms(120), rect(200.0));
    assert_eq!(at_move, rect(10.0));
    assert!(asks, "the frame asks for the next one");
    let mid = frame_at(ms(200), rect(200.0)).0.x;
    assert!(mid > 20.0 && mid < 200.0, "{mid}");
    assert_eq!(frame_at(ms(1500), rect(200.0)), (rect(200.0), false));
}

/// Break B3 / review R5: a human's pause (450 ms, the window draws nothing meanwhile) is no
/// gap: the ring was on screen, so the next Tab glides, and the very frame of the Tab asks
/// for the next one (nothing else does).
#[test]
fn ac_ml_6_the_ring_glides_after_a_human_pause_and_asks_for_frames() {
    gpu();
    let t0 = Instant::now();
    reset(t0);
    let _ = frame_at(t0, rect(0.0));
    let (drawn, asks) = frame_at(t0 + Duration::from_millis(450), rect(200.0));
    assert!(
        drawn.x < 199.0,
        "jumped to the next control: x = {}",
        drawn.x
    );
    assert!(asks, "the Tab's frame asks for the glide's frames");
}

/// AC-ML-6: a ring that was gone (a frame drew none) appears at its control, and reduced
/// motion (and the CPU renderer) jump to the next one.
#[test]
fn ac_ml_6_a_gone_ring_appears_in_place_and_reduced_motion_jumps() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    reset(t0);
    let _ = frame_at(t0, rect(10.0));
    // a frame with no ring drawn (the focus went to a text field), then another
    begin(ms(50));
    begin(ms(100));
    assert_eq!(frame_at(ms(150), rect(300.0)).0, rect(300.0), "was gone");
    motion::set_reduced(true);
    reset(t0);
    let _ = frame_at(t0, rect(10.0));
    assert_eq!(frame_at(ms(50), rect(300.0)).0, rect(300.0), "reduced");
    motion::set_reduced(false);
    fade::set_cpu(true);
    reset(t0);
    let _ = frame_at(t0, rect(10.0));
    assert_eq!(frame_at(ms(50), rect(300.0)).0, rect(300.0), "the CPU");
    fade::set_cpu(false);
    reset(t0);
}

/// Break B7: a target with no size or place (NaN, infinite) is drawn as it is and does not
/// poison the ring for the next control.
#[test]
fn ac_ml_6_a_target_that_is_not_a_number_does_not_poison_the_ring() {
    gpu();
    let t0 = Instant::now();
    reset(t0);
    let _ = frame_at(t0, rect(0.0));
    let bad = Rectangle::new(Point::new(f32::NAN, 0.0), Size::new(f32::INFINITY, 10.0));
    let _ = frame_at(t0 + Duration::from_millis(16), bad);
    let (b, _) = frame_at(t0 + Duration::from_millis(32), rect(100.0));
    assert!(b.x.is_finite() && b.x < 100.0, "poisoned: {b:?}");
}
