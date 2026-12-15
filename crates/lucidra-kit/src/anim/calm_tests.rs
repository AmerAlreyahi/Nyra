// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MV-5: the calm hover eases over 200 ms and never overshoots; the frame never moves.
use super::*;

/// AC-MV-5: ~3 % zoom over 200 ms: it starts at rest, ends at 1, and never leaves 0..=1.
#[test]
fn ac_mv_5_ease_runs_200_ms_and_never_overshoots() {
    let t0 = Instant::now();
    let mut e = Ease::new(t0);
    assert!(e.set(true, t0));
    let mut last = 0.0;
    for ms in 0..=200 {
        let v = e.at(t0 + Duration::from_millis(ms));
        assert!((0.0..=1.0).contains(&v), "no overshoot at {ms} ms: {v}");
        assert!(v >= last, "monotonic");
        last = v;
    }
    assert_eq!(last, 1.0);
    assert!(e.moving(t0 + Duration::from_millis(100)));
    assert!(!e.moving(t0 + Duration::from_millis(200)));
    assert!((ZOOM - 0.03).abs() < 1e-6);
}

/// AC-MV-5: leaving mid-way eases back from where it is (no jump), in the same time.
#[test]
fn ac_mv_5_leaving_mid_way_eases_back_from_there() {
    let t0 = Instant::now();
    let mut e = Ease::new(t0);
    e.set(true, t0);
    let mid = t0 + Duration::from_millis(80);
    let there = e.at(mid);
    assert!(e.set(false, mid));
    assert!((e.at(mid) - there).abs() < 1e-6, "starts where it was");
    assert_eq!(e.at(mid + LEN), 0.0);
    assert!(!e.set(false, mid), "already heading there");
}

/// AC-MV-5: the CPU renderer jumps (no frame to spare).
#[test]
fn ac_mv_5_jump_is_instant() {
    let t0 = Instant::now();
    let mut e = Ease::new(t0);
    e.jump(true, t0);
    assert_eq!(e.at(t0), 1.0);
    assert!(!e.moving(t0));
}

/// AC-MV-5: at full hover the picture grows inside its frame, an outline and the badge are drawn,
/// and not one pixel outside the frame changes: nothing moves.
#[test]
fn ac_mv_5_the_frame_stays_still_and_the_picture_zooms_inside_it() {
    use crate::testing::{mock, shot};
    use iced::widget::{container, image};
    let draw = |h: f32| {
        let pic = image(mock::handle(mock::Scene::Abstract, 100, 100, 1))
            .width(100)
            .height(100);
        let calm = Calm::new(pic, 10.0).badge(40.0, ()).posed(h);
        let view: Element<'_, ()> = container(Element::from(calm)).padding(30).into();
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

/// AC-MV-5: with no badge there is no badge to press: a press goes to the picture.
#[test]
fn ac_mv_5_a_press_on_the_badge_is_the_badges_own() {
    use crate::testing::shot;
    use iced::widget::{Space, button};
    let make = || -> Element<'static, u8> {
        let under = button(Space::new().width(100).height(100)).on_press(1u8);
        Calm::new(under, 10.0).badge(40.0, 2u8).into()
    };
    let size = iced::Size::new(100.0, 100.0);
    assert_eq!(shot::click(make(), size, Point::new(50.0, 50.0)), vec![2]);
    assert_eq!(shot::click(make(), size, Point::new(5.0, 5.0)), vec![1]);
}
