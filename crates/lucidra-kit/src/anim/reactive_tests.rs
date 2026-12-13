// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use iced::advanced::clipboard;
use iced::widget::{Space, container};
use iced_runtime::user_interface::{Cache, UserInterface};

use super::*;

fn gpu() {
    fade::set_cpu(false);
    motion::set_reduced(false);
}

/// AC-ML-1: hover springs a tile up 4 px and to 1.02, the press shrinks it to 0.96 in 90 ms
/// and springs back past 1 a little; the pose is the rest pose again when the pointer leaves.
#[test]
fn ac_ml_1_hover_lifts_and_press_shrinks_then_springs_back() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let look = Look::TILE;
    let mut t = Track::new(t0);
    assert!(!t.moving(t0) && look.pose(0.0, 0.0) == (1.0, 0.0));
    assert!(t.pointer(true, false, t0));
    assert!(!t.pointer(true, false, ms(5)), "no change, no frame wanted");
    assert!(t.moving(ms(50)) && !t.moving(ms(200)));
    let (h, p) = t.at(ms(200));
    let (scale, dy) = look.pose(h, p);
    assert!(
        (scale - motion::HOVER_SCALE_TILE).abs() < 1e-5
            && (dy + motion::HOVER_LIFT_TILE).abs() < 1e-5
    );
    // pressed: 0.96 of the hover scale within 90 ms
    t.pointer(true, true, ms(300));
    let (h, p) = t.at(ms(390));
    assert_eq!(p, 1.0);
    let (down, _) = look.pose(h, p);
    assert!((down - motion::HOVER_SCALE_TILE * motion::PRESS_SCALE).abs() < 1e-5);
    // released: springs back, passing rest a little (lively), then settles
    t.pointer(true, false, ms(400));
    let past = (400..620).any(|n| t.at(ms(n)).1 < -0.005);
    assert!(past, "springs back past its place");
    assert!(t.at(ms(400 + 220)).1 == 0.0 && !t.moving(ms(400 + 220)));
    // the pointer leaves: back to rest
    t.pointer(false, false, ms(1000));
    assert_eq!(t.at(ms(1200)), (0.0, 0.0));
}

/// AC-ML-8: reduced motion and the CPU renderer: the pose is there at once.
#[test]
fn ac_ml_8_reactive_is_instant_when_reduced_or_on_the_cpu() {
    let t0 = Instant::now();
    gpu();
    motion::set_reduced(true);
    let mut t = Track::new(t0);
    t.pointer(true, true, t0);
    assert_eq!((t.at(t0), t.moving(t0)), ((1.0, 1.0), false));
    motion::set_reduced(false);
    fade::set_cpu(true);
    let mut t = Track::new(t0);
    t.pointer(true, false, t0);
    assert_eq!((t.at(t0).0, t.moving(t0)), (1.0, false));
    gpu();
}

/// AC-ML-7: the widget asks for frames only while it moves: a pointer coming over it wants a
/// frame, a frame while it moves wants the next one 16 ms on, and once settled nothing is
/// asked (idle costs nothing). Events pass through to the content.
#[test]
fn ac_ml_7_reactive_asks_for_frames_only_while_it_moves() {
    gpu();
    let view = || -> Element<'static, ()> {
        Reactive::new(container(Space::new()).width(100).height(40), Look::TILE).into()
    };
    let mut r = crate::testing::shot::renderer();
    let mut ui = UserInterface::build(view(), Size::new(200.0, 100.0), Cache::default(), &mut r);
    let send = |ui: &mut UserInterface<'_, (), iced::Theme, iced::Renderer>,
                r: &mut iced::Renderer,
                e: Event,
                at: Point| {
        let mut out = Vec::new();
        let (state, _) = ui.update(
            &[e],
            mouse::Cursor::Available(at),
            r,
            &mut clipboard::Null,
            &mut out,
        );
        match state {
            iced_runtime::user_interface::State::Updated { redraw_request, .. } => redraw_request,
            _ => window::RedrawRequest::Wait,
        }
    };
    let inside = Point::new(20.0, 20.0);
    let outside = Point::new(180.0, 90.0);
    let now = Instant::now();
    // nothing moves at rest
    let rest = send(
        &mut ui,
        &mut r,
        Event::Mouse(mouse::Event::CursorMoved { position: outside }),
        outside,
    );
    assert_eq!(rest, window::RedrawRequest::Wait);
    // the pointer comes over it: a frame is wanted at once
    let over = send(
        &mut ui,
        &mut r,
        Event::Mouse(mouse::Event::CursorMoved { position: inside }),
        inside,
    );
    assert_eq!(over, window::RedrawRequest::NextFrame);
    // a frame while it moves asks for the next one on the 16 ms beat
    let frame = send(
        &mut ui,
        &mut r,
        Event::Window(window::Event::RedrawRequested(now)),
        inside,
    );
    assert_eq!(frame, window::RedrawRequest::At(now + motion::FRAME));
    // settled: a frame asks for nothing
    let later = now + Duration::from_millis(600);
    let done = send(
        &mut ui,
        &mut r,
        Event::Window(window::Event::RedrawRequested(later)),
        inside,
    );
    assert_eq!(
        done,
        window::RedrawRequest::Wait,
        "idle: no frame requested"
    );
}
