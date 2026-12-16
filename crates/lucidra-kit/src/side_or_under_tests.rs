// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::testing::shot;
use iced::widget::{Space, container};

/// (start, end) boxes of a 100-high text stand-in and a 300 x 30 control in `w` px.
fn boxes(w: f32, rtl: bool) -> (Rectangle, Rectangle) {
    let _dir = crate::dir::scope(rtl);
    let v = || -> Element<'_, ()> {
        side_or_under(
            container(Space::new().width(Length::Fill).height(100)).id("s"),
            container(Space::new().width(300).height(30)).id("e"),
            16.0,
            160.0,
        )
    };
    let at = Size::new(w, 400.0);
    (
        shot::containers(v(), at, "s")[0],
        shot::containers(v(), at, "e")[0],
    )
}

#[test]
fn side_by_side_when_the_start_keeps_its_floor() {
    let (s, e) = boxes(600.0, false);
    assert_eq!((s.x, s.width), (0.0, 284.0));
    assert_eq!((e.x, e.y), (300.0, 35.0));
    let (s, e) = boxes(600.0, true);
    assert_eq!((s.x, e.x), (316.0, 0.0));
}

#[test]
fn under_the_start_when_narrow_and_the_start_keeps_the_whole_width() {
    // (300 + 16 + 160 > 470: the start would get 154)
    let (s, e) = boxes(470.0, false);
    assert_eq!((s.x, s.width), (0.0, 470.0));
    assert_eq!((e.x, e.y), (0.0, 116.0));
    let (_, e) = boxes(470.0, true);
    assert_eq!(e.x, 170.0, "RTL: under it at the right");
}
