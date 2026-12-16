// SPDX-License-Identifier: GPL-3.0-or-later
//! Nothing under a floating card reacts to the pointer over it: no hover, no click, no wheel
//! (owner 2026-12-15: "my cursor is above the vid widget but the hover effect triggers under it").
//! iced's `stack` hides the pointer from the layers under one only when a layer above reports a
//! mouse interaction at that point; a card's padding and picture reported none.
use iced::advanced::clipboard;
use iced::widget::{Space, container, mouse_area, stack};
use iced::{Element, Event, Fill, Point, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

use crate::float_player::{self as fp, FloatPlayer, Words};
use crate::floating_toolbar::{self as ft, Action};
use crate::icon::Icon;
use crate::toast;

const ROOM: Size = Size::new(1000.0, 700.0);
/// The top-start corner of the card under test.
const AT: f32 = 100.0;

#[derive(Debug, Clone, PartialEq)]
enum M {
    /// The list row under the card was reached.
    Row,
    Card,
}

/// What reached the row when the pointer moved to `at`, pressed and released over `card` laid at
/// (`AT`, `AT`) on top of a full-window row; `None` for the pointer's own look.
fn reaches_row(card: Element<'static, M>, at: Point) -> Vec<M> {
    let mut r = crate::testing::shot::renderer();
    let row = mouse_area(Space::new().width(Fill).height(Fill))
        .on_enter(M::Row)
        .on_move(|_| M::Row)
        .on_press(M::Row) // mouse only: a test's list row under the card
        .on_release(M::Row)
        .on_scroll(|_| M::Row);
    let layer = container(card).padding(AT).width(Fill).height(Fill);
    let view: Element<'static, M> = stack![row, layer].width(Fill).height(Fill).into();
    let mut ui = UserInterface::build(view, ROOM, Cache::default(), &mut r);
    let cursor = mouse::Cursor::Available(at);
    let events = [
        Event::Mouse(mouse::Event::CursorMoved { position: at }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
        }),
    ];
    let mut out = Vec::new();
    ui.update(&events, cursor, &mut r, &mut clipboard::Null, &mut out);
    out
}

fn words() -> Words {
    Words {
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
        expand: "Open player",
        stop: "Stop",
    }
}

fn player() -> Element<'static, M> {
    fp::float_player(
        FloatPlayer {
            size: fp::Size::Card,
            art: None,
            picture: Some(Space::new().width(Fill).height(Fill).into()),
            title: "Glass Harbour",
            byline: "Media",
            playing: true,
            siblings: (false, false),
            scrub: crate::scrubber::Scrubber::new(1.0, 0.5),
            words: words(),
            width: fp::WIDTH,
            picture_h: crate::float_player::PICTURE.1,
            close: 0.0,
        },
        |_| M::Card,
    )
}

/// AC-FP-HT-1: over the floating player (its picture, its bar or its padding) the list under it
/// gets no hover, no press, no release and no wheel; off the card it does.
#[test]
fn ac_fp_ht_1_the_row_under_the_floating_player_gets_nothing() {
    // (the picture, the card's edge padding)
    for at in [
        Point::new(AT + 200.0, AT + 60.0),
        Point::new(AT + 3.0, AT + 3.0),
    ] {
        let got = reaches_row(player(), at);
        assert!(!got.contains(&M::Row), "{at:?}: {got:?}");
    }
    // off the card the row is live (the control)
    let got = reaches_row(player(), Point::new(AT + 600.0, AT + 400.0));
    assert!(got.contains(&M::Row), "{got:?}");
}

/// AC-FP-HT-2: the same for a toast.
#[test]
fn ac_fp_ht_2_the_row_under_a_toast_gets_nothing() {
    let toast = || toast::toast("Copied", toast::Tone::Ok, 12.0);
    let got = reaches_row(toast(), Point::new(AT + 3.0, AT + 12.0));
    assert!(!got.contains(&M::Row), "{got:?}");
    let got = reaches_row(toast(), Point::new(AT + 600.0, AT + 400.0));
    assert!(got.contains(&M::Row), "{got:?}");
}

/// AC-FP-HT-3: the same for the viewer's floating toolbar (its padding, not only its buttons).
#[test]
fn ac_fp_ht_3_the_row_under_the_viewer_toolbar_gets_nothing() {
    let bar = || {
        ft::toolbar(vec![ft::segment(vec![ft::action(Action::new(
            Icon::Close,
            "Close",
            "Esc",
            Some(M::Card),
        ))])])
    };
    let got = reaches_row(bar(), Point::new(AT + 3.0, AT + 22.0));
    assert!(!got.contains(&M::Row), "{got:?}");
    let got = reaches_row(bar(), Point::new(AT + 600.0, AT + 400.0));
    assert!(got.contains(&M::Row), "{got:?}");
}
