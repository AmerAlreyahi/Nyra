// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ACT-2a: `snap` hangs a card from a corner of the content card, edges flush, mirrored in RTL.
use super::*;

/// The content card of a 1280 x 800 window with the sidebar open (the boards' numbers).
const OPEN: Rectangle = Rectangle {
    x: 281.0,
    y: 59.0,
    width: 986.0,
    height: 728.0,
};
/// The same with the sidebar collapsed: its start edge is 89 px from the window's.
const RAIL: Rectangle = Rectangle {
    x: 89.0,
    y: 59.0,
    width: 1178.0,
    height: 728.0,
};
const CARD: Size = Size::new(440.0, 300.0);

fn at(rtl: bool, content: Rectangle, corner: Corner) -> Point {
    let _scope = dir::scope(rtl);
    snap(content, corner, CARD)
}

#[test]
fn ac_act_2a_top_end_is_flush_with_the_content_cards_top_and_end() {
    assert_eq!(
        at(false, OPEN, Corner::TopEnd),
        Point::new(1267.0 - 440.0, 59.0)
    );
    // right-to-left: the end is the left
    assert_eq!(at(true, OPEN, Corner::TopEnd), Point::new(281.0, 59.0));
}

#[test]
fn ac_act_2a_bottom_start_is_flush_with_the_content_cards_bottom_and_start() {
    assert_eq!(
        at(false, OPEN, Corner::BottomStart),
        Point::new(281.0, 787.0 - 300.0)
    );
    assert_eq!(
        at(true, OPEN, Corner::BottomStart),
        Point::new(1267.0 - 440.0, 787.0 - 300.0)
    );
}

#[test]
fn ac_act_2a_collapsed_sidebar_puts_the_start_edge_89_px_in() {
    assert_eq!(at(false, RAIL, Corner::BottomStart).x, 89.0);
}

#[test]
fn ac_act_2a_the_other_two_corners_mirror_the_first_two() {
    assert_eq!(at(false, OPEN, Corner::TopStart), Point::new(281.0, 59.0));
    assert_eq!(
        at(false, OPEN, Corner::BottomEnd),
        Point::new(1267.0 - 440.0, 787.0 - 300.0)
    );
}
