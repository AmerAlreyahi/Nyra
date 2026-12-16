// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/focus.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
/// AC-ML-3 / AC-CH-2: a kit press is still (no `Reactive` around it: it never lifts, grows or
/// shrinks); only one given a look of its own (a media tile's zoom) is wrapped. A disabled one and
/// a control the arrows move (a slider) never are.
#[test]
fn ac_ml_3_a_live_press_is_reactive_and_a_slider_or_disabled_one_is_not() {
    use iced::advanced::widget::tree::Tag;
    let stop_tag = Tag::of::<super::State>();
    let make = |press: Option<M>, steps: bool| -> Element<'static, M> {
        let b = iced::widget::button(text("x"));
        let s = super::press(b, 4.0, press);
        match steps {
            true => s.steps(|_| None).into(),
            false => s.into(),
        }
    };
    assert_eq!(
        make(Some(M::A), false).as_widget().tag(),
        stop_tag,
        "a live press is still"
    );
    let b = iced::widget::button(text("x"));
    let tile: Element<'static, M> = super::press(b, 4.0, Some(M::A))
        .look(crate::anim::Look::MEDIA)
        .into();
    assert_ne!(
        tile.as_widget().tag(),
        stop_tag,
        "a look of its own is wrapped"
    );
    assert_eq!(make(None, false).as_widget().tag(), stop_tag, "disabled");
    assert_eq!(
        make(Some(M::A), true).as_widget().tag(),
        stop_tag,
        "a slider"
    );
}

use iced::keyboard::key::Named;
use iced::widget::{column, text};
use iced::{Element, Event, Rectangle, Size, Vector};

use super::super::testing::shot;
use super::super::{button, dir, segmented};

#[derive(Debug, Clone, Copy, PartialEq)]
enum M {
    A,
    B,
    Pick(bool),
}

fn key(k: Named, shift: bool) -> Event {
    shot::named(k, shift)[1].clone()
}

/// Two buttons side by side, a dimmed one (no stop), then Off / On.
fn view(rtl: bool) -> Element<'static, M> {
    let _dir = dir::scope(rtl);
    let b = |s, m| button::button(text(s), button::Kind::Elevated, m);
    super::scope(column![
        crate::dir_row![b("A", Some(M::A)), b("B", Some(M::B))].spacing(20),
        b("dimmed", None),
        segmented::boolean("Switch", ["Off", "On"], false, M::Pick),
    ])
}

const SIZE: Size = Size::new(400.0, 200.0);

fn walk(rtl: bool, events: &[Event]) -> (Vec<M>, Vec<Option<Rectangle>>) {
    shot::focus_walk(|| view(rtl), SIZE, events)
}

/// Tab walks in reading order and wraps; right to left the row's first
/// stop is at the right; Shift+Tab from nothing goes to the last.
#[test]
fn tab_walks_in_reading_order_both_ways() {
    let tab = key(Named::Tab, false);
    for rtl in [false, true] {
        let (_, at) = walk(rtl, &[tab.clone(), tab.clone(), tab.clone(), tab.clone()]);
        let at: Vec<_> = at.into_iter().map(Option::unwrap).collect();
        let (a, b, track) = (at[0], at[1], at[2]);
        assert_eq!(at[3], a, "it wraps to the first");
        match rtl {
            false => assert!(a.x < b.x, "{a:?} {b:?}"),
            true => assert!(a.x > b.x, "right to left: A at the right {a:?} {b:?}"),
        }
        assert!(track.y > a.y, "the dimmed button is skipped: {track:?}");
    }
    let (_, at) = walk(false, &[key(Named::Tab, true)]);
    let (_, all) = walk(
        false,
        &[
            key(Named::Tab, false),
            key(Named::Tab, false),
            key(Named::Tab, false),
        ],
    );
    assert_eq!(at[0], all[2], "Shift+Tab from nothing: the last");
}

/// Enter and Space press the focused control; the arrows step a track
/// (left goes on right to left); nothing happens without focus.
#[test]
fn enter_space_and_arrows_act_on_the_focused_control() {
    let tab = || key(Named::Tab, false);
    let (m, _) = walk(false, &[key(Named::Enter, false), key(Named::Space, false)]);
    assert!(m.is_empty(), "no focus, no press: {m:?}");
    let (m, _) = walk(
        false,
        &[
            tab(),
            key(Named::Enter, false),
            tab(),
            key(Named::Space, false),
        ],
    );
    assert_eq!(m, [M::A, M::B]);
    for (rtl, arrow, want) in [
        (false, Named::ArrowRight, vec![M::Pick(true)]),
        (false, Named::ArrowLeft, vec![]),
        (true, Named::ArrowLeft, vec![M::Pick(true)]),
        (false, Named::Space, vec![M::Pick(true)]),
    ] {
        let events = [tab(), tab(), tab(), key(arrow, false)];
        assert_eq!(walk(rtl, &events).0, want, "rtl {rtl} {arrow:?}");
    }
}

/// The focus shows after Tab, not after a click (and a click clears it).
#[test]
fn the_focus_shows_only_after_the_keyboard() {
    use iced::mouse;
    let size = Size::new(200.0, 120.0);
    let rest = shot::render_with(view(false), size, None, &[]);
    let tab = shot::render_with(view(false), size, None, &[key(Named::Tab, false)]);
    assert_ne!(rest, tab, "Tab shades the control");
    let click = [
        key(Named::Tab, false),
        Event::Mouse(mouse::Event::CursorMoved {
            position: iced::Point::new(190.0, 110.0),
        }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
    ];
    let clicked = shot::render_with(view(false), size, None, &click);
    assert_eq!(rest, clicked, "a click: no focus shown");
    let (_, at) = walk(false, &click);
    assert_eq!(at[2], None, "a click: no focus");
    let (_, at) = walk(false, &click[1..]);
    assert_eq!(at[1], None, "a click never focuses");
}

/// A window opened again (a new scope, a new tree) starts clean: nothing
/// focused, the mouse leading (Tab focus once carried over to the next
/// session).
#[test]
fn a_new_scope_starts_with_no_focus() {
    let (_, at) = walk(false, &[key(Named::Tab, false)]);
    assert!(at[0].is_some() && super::keyboard(), "Tab focused one");
    let (sent, at) = walk(false, &[key(Named::Enter, false)]);
    assert!(sent.is_empty(), "nothing pressed: {sent:?}");
    assert_eq!(at[0], None, "nothing focused");
    assert!(!super::keyboard(), "the mouse leads again");
}

/// AC-UXF-1 (review): the chrome holds still only for a stop the keyboard really focused: a
/// Tab that found nothing (the chrome hidden, another page) holds nothing, and a pointer
/// move lets go.
#[test]
fn a_tab_that_focuses_nothing_holds_nothing() {
    use iced::mouse;
    let none = || -> Element<'static, M> { super::scope(text("no stops here")) };
    let _ = shot::focus_walk(none, SIZE, &[key(Named::Tab, false)]);
    assert!(super::keyboard(), "the keyboard leads");
    assert!(
        !super::holding(),
        "but no stop is focused: nothing holds the chrome"
    );
    let _ = walk(false, &[key(Named::Tab, false)]);
    assert!(super::holding(), "Tab landed on a stop");
    let moved = Event::Mouse(mouse::Event::CursorMoved {
        position: iced::Point::new(5.0, 5.0),
    });
    let _ = walk(false, &[key(Named::Tab, false), moved]);
    assert!(!super::holding(), "a pointer move lets go");
    let _ = walk(false, &[key(Named::Tab, false)]);
    super::release();
    assert!(!super::holding(), "a screen opening lets go");
}

#[test]
fn a_focused_control_is_scrolled_into_view() {
    let view = Rectangle::new(iced::Point::new(0.0, 100.0), Size::new(300.0, 200.0));
    let at = |y| Rectangle::new(iced::Point::new(0.0, y), Size::new(100.0, 30.0));
    let none = Vector::ZERO;
    assert_eq!(super::reveal(at(150.0), view, none), 0.0);
    assert_eq!(
        super::reveal(at(290.0), view, none),
        32.0,
        "below: up by its overhang"
    );
    assert_eq!(super::reveal(at(400.0), view, Vector::new(0.0, 150.0)), 0.0);
    assert_eq!(super::reveal(at(90.0), view, none), -22.0, "above: back");
}
