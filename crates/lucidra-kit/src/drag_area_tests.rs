// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-SEL-2: the rectangle drag over empty space.
use iced::mouse::{Button, Event as M};
use iced::widget::{Space, button};
use iced::{Element, Event, Fill, Point, Size};

use super::{Sweep, area};
use crate::testing::shot;

const SIZE: Size = Size::new(300.0, 300.0);

/// A 300 x 300 area with one 100 x 100 button at its top start corner.
fn grid() -> Element<'static, Sweep> {
    let tile = button(Space::new().width(100).height(100)).on_press(Sweep::End);
    area(
        iced::widget::column![tile, Space::new().width(Fill).height(Fill)],
        None,
        |s| s,
    )
}

fn at(x: f32, y: f32) -> Event {
    Event::Mouse(M::CursorMoved {
        position: Point::new(x, y),
    })
}

fn press() -> Event {
    Event::Mouse(M::ButtonPressed(Button::Left))
}

fn release() -> Event {
    Event::Mouse(M::ButtonReleased(Button::Left))
}

/// AC-SEL-2: a press on empty space and a move past 4 px starts the sweep at the press, then
/// follows the pointer, and the release anywhere ends it.
#[test]
fn ac_sel_2_a_drag_on_empty_space_reports_start_move_end() {
    let got = shot::events(
        grid(),
        SIZE,
        Point::new(150.0, 150.0),
        &[press(), at(160.0, 170.0), at(200.0, 250.0), release()],
    );
    assert_eq!(
        got,
        vec![
            Sweep::Start(Point::new(150.0, 150.0)),
            Sweep::Move(Point::new(160.0, 170.0)),
            Sweep::Move(Point::new(200.0, 250.0)),
            Sweep::End,
        ]
    );
}

/// AC-SEL-2: under the 4 px slop it is a click, not a drag.
#[test]
fn ac_sel_2_a_move_under_the_slop_is_not_a_drag() {
    let got = shot::events(
        grid(),
        SIZE,
        Point::new(150.0, 150.0),
        &[press(), at(152.0, 152.0), release()],
    );
    assert!(got.is_empty());
}

/// AC-SEL-2: a press on a tile is the tile's (it never starts a sweep).
#[test]
fn ac_sel_2_a_press_on_a_tile_does_not_start_a_sweep() {
    let got = shot::events(
        grid(),
        SIZE,
        Point::new(50.0, 50.0),
        &[press(), at(80.0, 200.0)],
    );
    assert!(!got.contains(&Sweep::Start(Point::new(50.0, 50.0))));
}

/// AC-SEL-7: right to left the points count from the end edge (the reading direction).
#[test]
fn ac_sel_7_points_are_mirrored_in_right_to_left() {
    let rtl = crate::dir::scope(true);
    let got = shot::events(
        grid(),
        SIZE,
        Point::new(250.0, 150.0),
        &[press(), at(240.0, 170.0)],
    );
    drop(rtl);
    assert_eq!(
        got,
        vec![
            Sweep::Start(Point::new(50.0, 150.0)),
            Sweep::Move(Point::new(60.0, 170.0)),
        ]
    );
}
