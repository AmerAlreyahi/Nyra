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

/// AC-CH-3: hover zooms the picture to 1.03 over 200 ms, ease-out, never past it, and back on
/// leave; nothing else about the pose changes (no lift, no press shrink: AC-CH-2).
#[test]
fn ac_ch_3_hover_zooms_the_picture_without_overshoot() {
    gpu();
    let t0 = Instant::now();
    let ms = |n| t0 + Duration::from_millis(n);
    let look = Look::MEDIA;
    let mut t = Track::new(t0);
    assert!(!t.moving(t0) && look.zoom_at(t.at(t0)) == 1.0);
    assert!(t.pointer(true, t0));
    assert!(!t.pointer(true, ms(5)), "no change, no frame wanted");
    assert!(t.moving(ms(100)) && !t.moving(ms(200)));
    let zooms: Vec<f32> = (0..=240).map(|n| look.zoom_at(t.at(ms(n)))).collect();
    assert!(zooms.windows(2).all(|w| w[1] >= w[0]), "only ever grows");
    assert!(
        zooms.iter().all(|z| *z <= motion::HOVER_ZOOM),
        "no overshoot"
    );
    assert!(zooms[100] > 1.02, "ease-out: most of it is done half-way");
    assert!((zooms[200] - 1.03).abs() < 1e-6);
    // the pointer leaves: back to 1, never under it
    t.pointer(false, ms(1000));
    let back: Vec<f32> = (0..=240)
        .map(|n| look.zoom_at(t.at(ms(1000 + n))))
        .collect();
    assert!(back.iter().all(|z| *z >= 1.0) && back[200] == 1.0);
}

/// AC-CH-3: reduced motion has no zoom (the outline still shows); the CPU renderer is as at rest.
#[test]
fn ac_ch_3_reduced_motion_has_no_zoom() {
    let t0 = Instant::now();
    gpu();
    motion::set_reduced(true);
    let mut t = Track::new(t0);
    t.pointer(true, t0);
    assert_eq!(
        (t.at(t0), t.moving(t0)),
        (1.0, false),
        "the outline shows at once"
    );
    assert_eq!(
        Look::MEDIA.zoom_at(1.0),
        1.0,
        "but the picture does not zoom"
    );
    motion::set_reduced(false);
    assert!(Look::MEDIA.zoom_at(1.0) > 1.0);
}

/// AC-ML-7: the widget asks for frames only while it moves: a pointer coming over it wants a
/// frame, a frame while it moves wants the next one 16 ms on, and once settled nothing is
/// asked (idle costs nothing). Events pass through to the content.
#[test]
fn ac_ml_7_reactive_asks_for_frames_only_while_it_moves() {
    gpu();
    let view = || -> Element<'static, ()> {
        Reactive::new(container(Space::new()).width(100).height(40), Look::MEDIA).into()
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

/// AC-MV-5: at full hover the picture grows inside its frame, an outline and the play icon are
/// drawn, and not one pixel outside the frame changes: nothing moves.
#[test]
fn ac_mv_5_the_frame_stays_still_and_the_picture_zooms_inside_it() {
    use crate::testing::{mock, shot};
    use iced::widget::image;
    let draw = |h: f32| {
        let pic = image(mock::handle(mock::Scene::Abstract, 100, 100, 1))
            .width(100)
            .height(100);
        let r = Reactive::new(pic, Look::MEDIA).radius(10.0).play().posed(h);
        let view: Element<'_, ()> = container(Element::from(r)).padding(30).into();
        shot::render(view, 160, 160)
    };
    let (rest, hot) = (draw(0.0), draw(1.0));
    let (mut inside, mut outside) = (0, 0);
    for y in 0..160usize {
        for x in 0..160usize {
            let i = (y * 160 + x) * 4;
            if rest[i..i + 4] != hot[i..i + 4] {
                match (30..130).contains(&x) && (30..130).contains(&y) {
                    true => inside += 1,
                    false => outside += 1,
                }
            }
        }
    }
    assert_eq!(outside, 0, "{outside} pixels changed outside the frame");
    assert!(inside > 1000, "only {inside} pixels changed inside it");
}

/// AC-MV-2: a press on the play icon is the icon's own message; anywhere else it reaches the
/// picture (the tile opens).
#[test]
fn ac_mv_2_a_press_on_the_play_icon_is_the_icons_own() {
    use crate::testing::shot;
    use iced::widget::button;
    let make = || -> Element<'static, u8> {
        let under = button(Space::new().width(100).height(100)).on_press(1u8);
        Reactive::new(under, Look::MEDIA).on_play(2u8).into()
    };
    let size = iced::Size::new(100.0, 100.0);
    assert_eq!(shot::click(make(), size, Point::new(50.0, 50.0)), vec![2]);
    assert_eq!(shot::click(make(), size, Point::new(5.0, 5.0)), vec![1]);
}
