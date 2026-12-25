// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

const ROOM: Size = Size::new(1000.0, 700.0);

/// AC-FADE-5 (review): a dismissed menu fading out takes no click (it reaches the page under
/// it at once) and shows no pointer of its own, where the live menu takes both.
#[test]
fn ac_fade_5_a_fading_out_menu_lets_the_page_have_the_pointer() {
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::{Cache, UserInterface};
    #[derive(Debug, Clone, PartialEq)]
    enum M {
        Page,
        Row,
        Dismiss,
    }
    let mut r = crate::testing::shot::renderer();
    let card = || -> Vec<(Element<'static, M>, Point)> {
        let rows = vec![row(Row {
            icon: Icon::Check,
            label: "Open",
            hint: None,
            submenu: false,
            note: None,
            checked: false,
            focused: false,
            on_press: Some(M::Row),
            on_enter: None,
        })];
        vec![(
            card(Face::Flat, 200.0, (60.0, 400.0), rows),
            Point::new(100.0, 100.0),
        )]
    };
    let page = || -> Element<'static, M> {
        mouse_area(Space::new().width(Fill).height(Fill))
            .on_press(M::Page) // mouse only: a test's page under the menu
            .interaction(mouse::Interaction::Crosshair)
            .into()
    };
    let over_row = mouse::Cursor::Available(Point::new(150.0, 120.0));
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let run = |view: Element<'static, M>, r: &mut iced::Renderer| {
        let mut ui = UserInterface::build(view, ROOM, Cache::default(), r);
        let mut out = Vec::new();
        let (state, _) = ui.update(
            &[press.clone(), release.clone()],
            over_row,
            r,
            &mut clipboard::Null,
            &mut out,
        );
        let pointer = match state {
            iced_runtime::user_interface::State::Updated {
                mouse_interaction, ..
            } => mouse_interaction,
            iced_runtime::user_interface::State::Outdated => mouse::Interaction::None,
        };
        (out, pointer)
    };
    // the live menu: its row is pressed, the page gets nothing
    let live = stack![page(), layer(card(), M::Dismiss, |_| M::Dismiss)].into();
    let (out, _) = run(live, &mut r);
    assert!(out.contains(&M::Row) && !out.contains(&M::Page), "{out:?}");
    // the ghost: the page is pressed and its pointer shows
    let ghosted = stack![page(), ghost(card())].into();
    let (out, pointer) = run(ghosted, &mut r);
    assert_eq!(out, vec![M::Page]);
    assert_eq!(pointer, mouse::Interaction::Crosshair);
}
const MENU: Size = Size::new(250.0, 300.0);

#[test]
fn ac_ctx_5_a_menu_opens_from_the_pointer_toward_the_inside() {
    assert_eq!(
        place(Point::new(100.0, 100.0), MENU, ROOM, false),
        Point::new(100.0, 100.0)
    );
    // RTL: its top-right corner at the pointer, growing left
    assert_eq!(
        place(Point::new(500.0, 100.0), MENU, ROOM, true),
        Point::new(250.0, 100.0)
    );
}

#[test]
fn ac_ctx_5_at_the_edges_it_flips_and_never_squashes() {
    // the end edge: flipped to the start side of the pointer
    assert_eq!(
        place(Point::new(900.0, 100.0), MENU, ROOM, false),
        Point::new(650.0, 100.0)
    );
    // the bottom: flipped upward
    assert_eq!(
        place(Point::new(100.0, 600.0), MENU, ROOM, false),
        Point::new(100.0, 300.0)
    );
    // RTL near the left edge: flipped to grow right
    assert_eq!(
        place(Point::new(100.0, 100.0), MENU, ROOM, true),
        Point::new(100.0, 100.0)
    );
    // neither way fits: clamped 8 px inside
    let tall = Size::new(250.0, 680.0);
    let p = place(Point::new(100.0, 350.0), tall, ROOM, false);
    assert_eq!(p.y, 12.0);
    assert!(p.y >= MARGIN - 0.01 && p.y + tall.height <= ROOM.height - MARGIN + 0.01);
}

#[test]
fn ac_ctx_5_a_submenu_opens_on_the_end_side_and_flips() {
    let parent = Rectangle::new(Point::new(100.0, 100.0), Size::new(250.0, 300.0));
    let sub = Size::new(180.0, 200.0);
    let p = place_sub(parent, 160.0, sub, ROOM, false);
    assert_eq!(p.x, 354.0);
    let p = place_sub(parent, 160.0, sub, ROOM, true);
    assert_eq!(
        p.x, 354.0,
        "RTL: the start side does not fit, it flips to the end"
    );
    let right = Rectangle::new(Point::new(700.0, 100.0), Size::new(250.0, 300.0));
    assert_eq!(
        place_sub(right, 160.0, sub, ROOM, false).x,
        700.0 - 4.0 - 180.0
    );
}

#[derive(Debug, Clone, PartialEq)]
enum T {
    Open(Point),
    Dismiss,
    Scrolled,
    Picked,
}

/// A page with a menu area under an open menu whose card is at (10, 10), 100 x 100.
fn page_with_menu() -> Element<'static, T> {
    let page = area(
        mouse_area(Space::new().width(Fill).height(Fill)).on_scroll(|_| T::Scrolled),
        false,
        |p, _| T::Open(p),
    );
    let card = mouse_area(Space::new().width(100.0).height(100.0)).on_release(T::Picked);
    root(stack![
        page,
        layer(
            vec![(card.into(), Point::new(10.0, 10.0))],
            T::Dismiss,
            |_| { T::Picked }
        )
    ])
}

const WINDOW: Size = Size::new(400.0, 300.0);

fn mouse(e: mouse::Event) -> Event {
    Event::Mouse(e)
}

/// AC-CTX-3 (review): a second right-click outside the open menu closes it AND reaches the
/// page, which opens its own menu at the pointer (the new target replaces the old menu).
#[test]
fn ac_ctx_3_a_right_click_outside_the_menu_replaces_it() {
    use crate::testing::shot;
    use mouse::{Button, Event as E};
    let at = Point::new(300.0, 200.0);
    let got = shot::events(
        page_with_menu(),
        WINDOW,
        at,
        &[
            mouse(E::ButtonPressed(Button::Right)),
            mouse(E::ButtonReleased(Button::Right)),
        ],
    );
    assert_eq!(got, [T::Dismiss, T::Open(at)]);
    // a left click outside only closes it
    let got = shot::events(
        page_with_menu(),
        WINDOW,
        at,
        &[
            mouse(E::ButtonPressed(Button::Left)),
            mouse(E::ButtonReleased(Button::Left)),
        ],
    );
    assert_eq!(got, [T::Dismiss]);
    // on the card: nothing reaches the page, the menu stays
    let got = shot::events(
        page_with_menu(),
        WINDOW,
        Point::new(50.0, 50.0),
        &[
            mouse(E::ButtonPressed(Button::Right)),
            mouse(E::ButtonReleased(Button::Right)),
        ],
    );
    assert!(
        !got.iter().any(|m| matches!(m, T::Open(_) | T::Dismiss)),
        "{got:?}"
    );
}

/// AC-CTX-3 (review): the wheel does not reach the page under an open menu (the Viewer's
/// photo zoomed under it).
#[test]
fn ac_ctx_3_the_wheel_stays_off_the_page_while_a_menu_is_open() {
    use crate::testing::shot;
    let wheel = mouse(mouse::Event::WheelScrolled {
        delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
    });
    let got = shot::events(page_with_menu(), WINDOW, Point::new(300.0, 200.0), &[wheel]);
    assert!(got.is_empty(), "{got:?}");
}

#[test]
fn ac_ctx_5_menu_keys_mirror_in_rtl_and_esc_is_the_hosts() {
    let press = |named: Named| {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    };
    assert_eq!(key(&press(Named::ArrowRight), false), Some(Key::Into));
    assert_eq!(key(&press(Named::ArrowRight), true), Some(Key::Out));
    assert_eq!(key(&press(Named::ArrowLeft), true), Some(Key::Into));
    assert_eq!(key(&press(Named::Enter), false), Some(Key::Activate));
    assert_eq!(key(&press(Named::Escape), false), None);
    assert!(is_menu_key(
        &keyboard::Key::Named(Named::F10),
        keyboard::Modifiers::SHIFT
    ));
    assert!(is_menu_key(
        &keyboard::Key::Named(Named::ContextMenu),
        keyboard::Modifiers::empty()
    ));
    assert!(!is_menu_key(
        &keyboard::Key::Named(Named::F10),
        keyboard::Modifiers::empty()
    ));
}
