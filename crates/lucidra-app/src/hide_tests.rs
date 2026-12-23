// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: "i want something work for both": one hide rule for photos and films.
use std::time::{Duration, Instant};

use iced::{Point, Size};
use lucidra_kit::motion::IDLE;

use super::{ByHand, near_controls};

const STAGE: Size = Size::new(1280.0, 720.0);

#[test]
fn the_edges_bring_the_controls_back_and_the_middle_does_not() {
    for at in [
        (640.0, 10.0),
        (640.0, 700.0),
        (10.0, 360.0),
        (1270.0, 360.0),
    ] {
        assert!(near_controls(Point::new(at.0, at.1), STAGE), "{at:?}");
    }
    assert!(!near_controls(Point::new(640.0, 360.0), STAGE));
    // the smallest player window still has a middle
    assert!(!near_controls(
        Point::new(240.0, 135.0),
        Size::new(480.0, 270.0)
    ));
    // not measured yet: a move shows them, as it always did
    assert!(near_controls(Point::new(640.0, 360.0), Size::ZERO));
}

#[test]
fn the_pointer_shows_on_a_move_and_hides_when_still() {
    let mut h = ByHand::default();
    h.hid();
    let t = Instant::now();
    assert!(!h.moved(Point::new(640.0, 360.0), STAGE));
    assert!(h.pointer());
    h.beat(t + IDLE - Duration::from_millis(1), t);
    assert!(h.pointer());
    h.beat(t + IDLE, t);
    assert!(!h.pointer());
    assert!(h.moved(Point::new(640.0, 715.0), STAGE), "the bar's place");
}
