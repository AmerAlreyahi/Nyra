// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: "1 click hides the controls, move the cursor and they appear", for photos and
//! films alike.
use iced::Point;

use super::ByHand;

#[test]
fn a_real_move_brings_them_back_and_a_shaking_hand_does_not() {
    let mut h = ByHand::default();
    h.hid(Some(Point::new(600.0, 300.0)));
    // the click's own shake, however many small moves it is made of
    for x in [603.0, 608.0, 601.0, 612.0] {
        assert!(!h.moved(Point::new(x, 304.0)), "{x}");
    }
    // a slow move counts from the click, not from the last event
    assert!(!h.moved(Point::new(630.0, 300.0)));
    assert!(h.moved(Point::new(641.0, 300.0)));
}

#[test]
fn hidden_before_the_mouse_was_seen_it_counts_from_its_first_place() {
    let mut h = ByHand::default();
    h.hid(None);
    assert!(!h.moved(Point::new(600.0, 300.0)));
    assert!(h.moved(Point::new(600.0, 360.0)));
}
