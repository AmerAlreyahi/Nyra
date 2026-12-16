// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/scroll.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use iced::mouse::{Button, Event as M, ScrollDelta};
use iced::{Element, Event, Point, Size};

use crate::testing::shot;

const SIZE: Size = Size::new(200.0, 200.0);

/// 40 rows in a 200 px area, built right to left or not.
fn area(rtl: bool) -> Element<'static, ()> {
    let _dir = super::super::dir::scope(rtl);
    let rows = (0..40).map(|i| {
        crate::text::text(super::super::tokens::Role::ROW_DESC, format!("row {i}")).into()
    });
    let column = iced::widget::column(rows)
        .width(iced::Fill)
        .padding([0, 20]);
    super::scroll(column).height(iced::Fill).into()
}

/// The rows of column `x` where the scroller is drawn (unlike the bare
/// background at x = 150, right of every row's text): (top, bottom).
fn scroller(rgba: &[u8], x: usize) -> Option<(usize, usize)> {
    let w = SIZE.width as usize;
    let at = |x: usize, y: usize| &rgba[(y * w + x) * 4..][..3];
    let rows: Vec<usize> = (0..SIZE.height as usize)
        .filter(|&y| (0..3).any(|k| at(x, y)[k].abs_diff(at(150, y)[k]) > 8))
        .collect();
    Some((*rows.first()?, *rows.last()?))
}

/// Right to left the scroller is on the left edge (none on the right); a
/// press on it and a drag move the page, and so does the wheel. Left to
/// right it is iced's, on the right.
#[test]
fn right_to_left_the_scroller_is_on_the_left_and_drags_and_wheels() {
    let still = shot::render(area(true), 200, 200);
    let (top, bottom) = scroller(&still, 8).expect("a scroller on the left");
    assert_eq!(top, 0);
    assert!(scroller(&still, 197).is_none(), "and none on the right");
    let ltr = shot::render(area(false), 200, 200);
    assert!(scroller(&ltr, 197).is_some() && scroller(&ltr, 8).is_none());
    // grab it in its middle and drag 60 px down
    let grab = Point::new(8.0, (bottom / 2) as f32);
    let events = [
        Event::Mouse(M::ButtonPressed(Button::Left)),
        Event::Mouse(M::CursorMoved {
            position: Point::new(8.0, grab.y + 60.0),
        }),
        Event::Mouse(M::ButtonReleased(Button::Left)),
    ];
    let dragged = shot::render_with(area(true), SIZE, Some(grab), &events);
    let (moved, _) = scroller(&dragged, 8).unwrap();
    assert!((58..=62).contains(&moved), "dragged to {moved}");
    assert_ne!(dragged, still, "the page moved");
    // the wheel
    let wheel = [Event::Mouse(M::WheelScrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -100.0 },
    })];
    let wheeled = shot::render_with(area(true), SIZE, Some(Point::new(100.0, 100.0)), &wheel);
    assert!(scroller(&wheeled, 8).unwrap().0 > 0, "the wheel moved it");
}

/// A page card scrolled by `quiet` inside `floating`, 240 wide: the card takes `240 - LANE`.
fn floating_area(rtl: bool) -> Element<'static, ()> {
    let _dir = super::super::dir::scope(rtl);
    let rows = (0..40).map(|i| {
        crate::text::text(super::super::tokens::Role::ROW_DESC, format!("row {i}")).into()
    });
    let column = iced::widget::column(rows)
        .width(iced::Fill)
        .padding([0, 20]);
    super::floating(
        iced::widget::container(super::quiet(column).height(iced::Fill))
            .width(iced::Fill)
            .height(iced::Fill),
    )
}

/// The columns of a 240 x 200 shot where the bar is drawn (the margin lane beside the card),
/// after one wheel step; `hover`: with the cursor over the lane.
fn bar_columns(rtl: bool, hover: bool) -> Vec<usize> {
    use iced::mouse::ScrollDelta;
    let wheel = [Event::Mouse(M::WheelScrolled {
        delta: ScrollDelta::Pixels { x: 0.0, y: -60.0 },
    })];
    let size = Size::new(240.0, 200.0);
    let at = match (hover, rtl) {
        (false, _) => iced::Point::new(120.0, 100.0),
        (true, false) => iced::Point::new(238.0, 100.0),
        (true, true) => iced::Point::new(2.0, 100.0),
    };
    let img = shot::render_with(floating_area(rtl), size, Some(at), &wheel);
    let px = |x: usize, y: usize| img[(y * 240 + x) * 4..][..3].to_vec();
    let lane = super::LANE as usize;
    let lane = if rtl { 0..lane } else { 240 - lane..240 };
    lane.filter(|&x| (0..200).any(|y| px(x, y) != px(x, 0)))
        .collect()
}

/// C-02 AC-5: the bar floats in the window margin, outside the card: on the end side, `GAP` px
/// off the card's edge and `THIN` px wide (Arabic: the left margin), none inside the card.
#[test]
fn the_floating_bar_sits_in_the_margin_beside_the_card_ltr_and_rtl() {
    let (lane, gap, thin) = (
        super::LANE as usize,
        super::GAP as usize,
        super::THIN as usize,
    );
    let ltr = bar_columns(false, false);
    let card_end = 240 - lane;
    assert_eq!(
        ltr,
        (card_end + gap..card_end + gap + thin).collect::<Vec<_>>()
    );
    let rtl = bar_columns(true, false);
    assert_eq!(rtl, (lane - gap - thin..lane - gap).collect::<Vec<_>>());
}

/// C-02 review 6: under the cursor the bar grows AWAY from the card, to `HOVER` px, and still
/// keeps at least 4 px from the window edge (LTR and RTL).
#[test]
fn the_hovered_bar_grows_away_from_the_card_and_keeps_clear_of_the_window_edge() {
    let (lane, gap, hover) = (
        super::LANE as usize,
        super::GAP as usize,
        super::HOVER as usize,
    );
    let ltr = bar_columns(false, true);
    let card_end = 240 - lane;
    assert_eq!(
        ltr,
        (card_end + gap..card_end + gap + hover).collect::<Vec<_>>()
    );
    assert!(
        240 - ltr.last().unwrap() > 4,
        "{ltr:?} touches the window edge"
    );
    let rtl = bar_columns(true, true);
    assert_eq!(rtl, (lane - gap - hover..lane - gap).collect::<Vec<_>>());
    assert!(
        *rtl.first().unwrap() >= 4,
        "{rtl:?} touches the window edge"
    );
}
