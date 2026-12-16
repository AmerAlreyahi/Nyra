// SPDX-License-Identifier: GPL-3.0-or-later
//! The film card's ✕ shows where it is drawn and nowhere else (owner, 2026-12-16: the pointer
//! 100 px left of the ✕ showed it, the pointer on it did not). Measured on the real view: the
//! ✕'s drawn bounds (the pixels that change when it fades in) against the pointer's hot zone
//! (where the app hears "the pointer is in the corner"), for every card shape, corner and
//! direction.
use std::time::Instant;

use iced::advanced::clipboard;
use iced::{Event, Point, Size, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};
use lucidra_app::app::{Message, State};
use lucidra_app::current::Msg as C;
use lucidra_core::settings::Corner;
use lucidra_kit::float_player::Press;
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_kit::testing::{self, Direction, ThemeId};

mod common;
use common::floating::{film_in_card, settle};
use common::mock_library::state;

fn film(size: Size, shape: (u32, u32), corner: Corner, rtl: bool) -> State {
    let mut s = state(ThemeId::Sapphire);
    s.window_size = size;
    if rtl {
        s.settings.appearance.language = "ar".into();
    }
    s.settings.player.corner = corner;
    film_in_card(&mut s);
    s.video.still = Some(mock::handle(Scene::Sunset, shape.0, shape.1, 11));
    settle(&mut s);
    s
}

/// The ✕'s drawn box: the pixels that differ between the card without and with it.
fn drawn(s: &mut State, size: Size, rtl: bool) -> (f32, f32, f32, f32) {
    let dir = if rtl { Direction::Rtl } else { Direction::Ltr };
    let paint = |s: &State| {
        testing::render_rgba(
            || lucidra_app::view::view(s),
            size,
            1.0,
            ThemeId::Sapphire,
            dir,
        )
    };
    let (w, _, off) = paint(s);
    s.fades.float_close.jump(true, Instant::now());
    let (_, _, on) = paint(s);
    s.fades.float_close.jump(false, Instant::now());
    let w = w as usize;
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
    for (i, (a, b)) in off.chunks(4).zip(on.chunks(4)).enumerate() {
        if a != b {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    (x0 as f32, y0 as f32, x1 as f32 + 1.0, y1 as f32 + 1.0)
}

/// Where the app hears "in the ✕ corner", sweeping `around` (x0, y0, x1, y1) in 2 px steps.
fn zone(s: &State, size: Size, rtl: bool, around: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let mut r = testing::shot::renderer();
    let _dir = lucidra_kit::dir::scope(rtl);
    let mut ui = UserInterface::build(lucidra_app::view::view(s), size, Cache::default(), &mut r);
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    let mut inside = false;
    for y in ((around.1 - 70.0).max(0.0) as u32..(around.3 + 70.0) as u32).step_by(2) {
        for x in ((around.0 - 70.0).max(0.0) as u32..(around.2 + 70.0) as u32).step_by(2) {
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
                (x0, y0, x1, y1) = (x0.min(at.x), y0.min(at.y), x1.max(at.x), y1.max(at.y));
            }
        }
    }
    (x0, y0, x1 + 2.0, y1 + 2.0)
}

/// AC-OF-3: the hot zone is where the ✕ is drawn: it covers the ✕'s drawn box and reaches at
/// most `MARGIN` px beyond it, for every film shape, corner and direction.
#[test]
fn ac_of_3_the_hot_zone_is_where_the_x_is_drawn() {
    const MARGIN: f32 = 10.0;
    let size = Size::new(1280.0, 800.0);
    for shape in [(1600, 900), (1200, 900), (900, 900), (540, 960)] {
        for corner in [Corner::End, Corner::Start] {
            for rtl in [false, true] {
                let mut s = film(size, shape, corner, rtl);
                let d = drawn(&mut s, size, rtl);
                let z = zone(&s, size, rtl, d);
                let what = format!("{shape:?} {corner:?} rtl={rtl}: drawn {d:?} zone {z:?}");
                assert!(
                    z.0 <= d.0 && z.1 <= d.1 && z.2 >= d.2 && z.3 >= d.3,
                    "the zone covers the x: {what}"
                );
                let beyond = [d.0 - z.0, d.1 - z.1, z.2 - d.2, z.3 - d.3];
                assert!(
                    beyond.iter().all(|b| *b <= MARGIN),
                    "the zone is the x and a margin: {what}"
                );
            }
        }
    }
}

/// AC-OF-4: with the fades animating (a GPU renderer: not the CPU one's instant jumps), the ✕
/// follows the pointer through the app's real update and frame clock: it comes in while the
/// pointer is on the corner and goes while it is away. The film card's fader was never stepped
/// by `Fades::tick`, so it showed its value from the moment of the last change: the ✕ came
/// late (with the pointer 100 px away) and not while the pointer was on it.
#[test]
fn ac_of_4_the_x_fades_in_on_the_corner_and_out_when_the_pointer_is_away() {
    use std::time::Duration;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = film(Size::new(1280.0, 800.0), (1600, 900), Corner::End, false);
    let t0 = Instant::now();
    let tick = |s: &mut State, ms: u64| {
        let _ = s.update(Message::Tick(t0 + Duration::from_millis(ms)));
        s.fades.float_close.alpha()
    };
    assert_eq!(tick(&mut s, 50), 0.0, "pointer not near it");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(true))));
    assert!(s.fades.float_close.moving(), "the frame clock is wanted");
    let on = tick(&mut s, 5_000);
    assert!(on > 0.99, "pointer on the corner, a while later: {on}");
    let _ = s.update(Message::Current(C::Press(Press::CloseZone(false))));
    let off = tick(&mut s, 10_000);
    assert!(off < 0.01, "pointer away, a while later: {off}");
}
