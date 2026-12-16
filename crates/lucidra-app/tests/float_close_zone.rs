// SPDX-License-Identifier: GPL-3.0-or-later
//! The film card's ✕ shows only while the pointer is in its corner (owner, 2026-12-16: "the x
//! btn should only appear when i hover above it, not when i hover the center"). Swept through
//! the app's real view: where the pointer says it is in the ✕ corner, and where it is not.
use iced::advanced::clipboard;
use iced::{Event, Point, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

mod common;
use common::floating::{film_in_card, settle};
use common::mock_library::{SIZE, state};
use lucidra_app::app::{Message, State};
use lucidra_app::current::Msg as C;
use lucidra_kit::float_player::{CLOSE_ZONE, Press};
use lucidra_kit::testing::{self, ThemeId};

fn film(rtl: bool) -> State {
    let mut s = state(ThemeId::Sapphire);
    if rtl {
        s.settings.appearance.language = "ar".into();
    }
    film_in_card(&mut s);
    settle(&mut s);
    s
}

/// The points (4 px apart, window bottom end) where the pointer is "in the ✕ corner", reading
/// the app's own enter / leave messages as the pointer sweeps rows.
fn corner_points(rtl: bool) -> Vec<Point> {
    let s = film(rtl);
    let mut r = testing::shot::renderer();
    let _dir = lucidra_kit::dir::scope(rtl);
    let mut ui = UserInterface::build(lucidra_app::view::view(&s), SIZE, Cache::default(), &mut r);
    let mut inside = false;
    let mut found = Vec::new();
    for y in (300..SIZE.height as u32).step_by(4) {
        for x in (0..SIZE.width as u32).step_by(4) {
            let at = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let mut out = Vec::new();
            let _ = ui.update(
                &[Event::Mouse(mouse::Event::CursorMoved { position: at })],
                mouse::Cursor::Available(at),
                &mut r,
                &mut clipboard::Null,
                &mut out,
            );
            for m in out {
                if let Message::Current(C::Press(Press::CloseZone(on))) = m {
                    inside = on;
                }
            }
            if inside {
                found.push(at);
            }
        }
    }
    found
}

/// AC-OF-2: the ✕'s hot zone is a small square (the ✕ and a margin) in the card's end corner:
/// nowhere near the card's centre.
#[test]
fn ac_of_2_the_x_zone_is_only_the_corner() {
    for rtl in [false, true] {
        let pts = corner_points(rtl);
        assert!(!pts.is_empty(), "rtl {rtl}: the corner exists");
        let (x0, x1) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
        let (y0, y1) = pts
            .iter()
            .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
        let (w, h) = (x1 - x0 + 4.0, y1 - y0 + 4.0);
        eprintln!("rtl {rtl}: zone {w} x {h} at ({x0}, {y0})");
        assert!(
            w <= CLOSE_ZONE + 4.0 && h <= CLOSE_ZONE + 4.0,
            "rtl {rtl}: {w} x {h}"
        );
        // the end side of the window: right in LTR, left in RTL
        assert_eq!(x0 > SIZE.width / 2.0, !rtl, "rtl {rtl}: zone at x {x0}");
    }
}

/// AC-OF-2: nothing shows the ✕ by itself, the pointer over the corner does, and leaving hides it
/// (the fade's target).
#[test]
fn ac_of_2_the_x_follows_the_corner_only() {
    let mut s = film(false);
    let alpha = |s: &mut State, later_ms: u64| {
        let t = std::time::Instant::now() + std::time::Duration::from_millis(later_ms);
        let _ = s.update(Message::Current(C::Frame(t)));
        s.fades.float_close.alpha()
    };
    assert_eq!(alpha(&mut s, 1000), 0.0, "the pointer is not near it");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(true))));
    assert!(alpha(&mut s, 2000) > 0.99, "over the corner: shown");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(false))));
    assert!(alpha(&mut s, 4000) < 0.01, "moved away: hidden");
}

/// The ✕ the keyboard holds up, after `tabs` Tab presses through the app's real view.
fn after_tabs(tabs: usize, then: &[iced::keyboard::key::Named]) -> (bool, bool) {
    use lucidra_kit::testing::shot;
    let s = film(false);
    let mut events = vec![shot::named(iced::keyboard::key::Named::Tab, false)[1].clone(); tabs];
    events.extend(then.iter().map(|k| shot::named(*k, false)[1].clone()));
    let _ = shot::focus_walk(|| lucidra_app::view::view(&s), SIZE, &events);
    (
        lucidra_kit::focus::holding(),
        lucidra_app::fades::Targets::of(&s).close,
    )
}

/// AC-OF-2b: a Tab (and a key) on another control, the pointer nowhere near the ✕, leaves it
/// hidden: the keyboard holds it up for the card or its ✕ only.
#[test]
fn ac_of_2b_a_key_on_another_control_does_not_show_the_x() {
    use iced::keyboard::key::Named;
    let (held, close) = after_tabs(1, &[]);
    assert!(held, "Tab focused a stop (not the card's)");
    assert!(!close, "first stop is not the card or its x");
    let (held, close) = after_tabs(1, &[Named::Enter]);
    assert!(held && !close, "a key acted on the other control");
}

/// AC-OF-2c: Tab onto the card or its ✕ shows the ✕.
#[test]
fn ac_of_2c_tab_onto_the_card_or_its_x_shows_it() {
    let shown: Vec<usize> = (1..80).filter(|&n| after_tabs(n, &[]).1).collect();
    assert!(!shown.is_empty(), "no Tab stop shows the x");
    assert!(shown.len() <= 3, "only the card and its x: {shown:?}");
}
