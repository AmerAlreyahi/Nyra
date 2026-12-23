// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-RL-1, AC-RL-2, AC-RL-4: the kit's one drag.
use iced::mouse::{Button, Event as M};
use iced::{Element, Event, Fill, Point, Size, mouse};

use super::{Step, step, vertical};
use crate::testing::shot;

const SIZE: Size = Size::new(100.0, 400.0);

/// A 44 px wide lane, its thumb 22 px tall at 28.
fn lane() -> Element<'static, f32> {
    vertical(
        iced::widget::Space::new().width(44).height(Fill),
        (28.0, 22.0),
        |top| top,
    )
}

fn pressed() -> Event {
    Event::Mouse(M::ButtonPressed(Button::Left))
}

/// AC-RL-1 / AC-RL-2: press, then a move, sends the wanted thumb top for each; a press beside
/// the thumb centres it (11 px) on the pointer, one on it holds it where it was grabbed.
#[test]
fn ac_rl_1_press_and_move_send_the_thumb_top() {
    let at = Point::new(20.0, 100.0);
    let moved = |y| {
        Event::Mouse(M::CursorMoved {
            position: Point::new(20.0, y),
        })
    };
    assert_eq!(
        shot::press_move(lane(), SIZE, at, Point::new(20.0, 150.0)),
        vec![89.0, 139.0]
    );
    // on the thumb (top 28, grabbed 5 px down): the grab stays
    let on = Point::new(20.0, 33.0);
    assert_eq!(
        shot::events(lane(), SIZE, on, &[pressed(), moved(60.0)]),
        vec![28.0, 55.0]
    );
}

/// AC-RL-1: the drag goes on outside the lane and stops on the release anywhere.
#[test]
fn ac_rl_1_the_drag_goes_on_outside_and_stops_on_release() {
    let at = Point::new(20.0, 100.0);
    let moved = |x, y| {
        Event::Mouse(M::CursorMoved {
            position: Point::new(x, y),
        })
    };
    let release = Event::Mouse(M::ButtonReleased(Button::Left));
    let got = shot::events(
        lane(),
        SIZE,
        at,
        &[pressed(), moved(90.0, 200.0), release, moved(90.0, 300.0)],
    );
    assert_eq!(
        got,
        vec![89.0, 189.0],
        "the outside move counts, the one after the release does not"
    );
}

/// AC-RL-1: a press outside the lane starts nothing.
#[test]
fn ac_rl_1_a_press_outside_does_nothing() {
    let at = Point::new(80.0, 100.0);
    assert!(shot::press_move(lane(), SIZE, at, Point::new(80.0, 150.0)).is_empty());
}

/// AC-RL-2: the shared step both scroll bars use.
#[test]
fn ac_rl_2_step_is_press_move_release() {
    let mut grab = None;
    let moved = |y| {
        Event::Mouse(M::CursorMoved {
            position: Point::new(0.0, y),
        })
    };
    assert_eq!(
        step(&mut grab, &moved(5.0), None, None, 10.0),
        None,
        "no grab, no move"
    );
    assert_eq!(
        step(&mut grab, &pressed(), None, None, 10.0),
        None,
        "not over the lane"
    );
    let over = Some(Point::new(1.0, 50.0));
    assert_eq!(
        step(&mut grab, &pressed(), over, None, 10.0),
        Some(Step::Start(45.0))
    );
    assert_eq!(
        step(&mut grab, &moved(70.0), None, None, 10.0),
        Some(Step::Move(65.0))
    );
    let up = Event::Mouse(M::ButtonReleased(Button::Left));
    assert_eq!(step(&mut grab, &up, None, None, 10.0), Some(Step::End));
    assert_eq!(step(&mut grab, &up, None, None, 10.0), None);
}

/// AC-RL-4: the grab cursor over the thumb, grabbing while held; the lane elsewhere is plain.
#[test]
fn ac_rl_4_cursor_is_grab_over_the_thumb_and_grabbing_when_held() {
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::{Cache, State, UserInterface};
    let mut renderer = shot::renderer();
    let mut ui = UserInterface::build(lane(), SIZE, Cache::default(), &mut renderer);
    let mut sink = Vec::new();
    let mut look = |events: &[Event], p: Point| {
        let cursor = mouse::Cursor::Available(p);
        match ui
            .update(
                events,
                cursor,
                &mut renderer,
                &mut clipboard::Null,
                &mut sink,
            )
            .0
        {
            State::Updated {
                mouse_interaction, ..
            } => mouse_interaction,
            State::Outdated => panic!("outdated"),
        }
    };
    let moved = |p: Point| Event::Mouse(M::CursorMoved { position: p });
    let (thumb, lane_at) = (Point::new(20.0, 35.0), Point::new(20.0, 200.0));
    assert_eq!(look(&[moved(thumb)], thumb), super::grab());
    assert_eq!(look(&[moved(lane_at)], lane_at), mouse::Interaction::None);
    let _ = look(&[pressed()], lane_at);
    let away = Point::new(90.0, 300.0);
    assert_eq!(look(&[moved(away)], away), super::grabbing());
}

/// Guard: every grab pointer goes through `grab` / `grabbing` (on Windows iced's own shows the
/// four-way arrow, owner 2026-12-23).
#[test]
fn owner_2026_12_23_no_raw_grab_pointer() {
    fn walk(dir: &std::path::Path, bad: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).expect("source folder") {
            let p = e.expect("entry").path();
            if p.is_dir() {
                walk(&p, bad);
            } else if p.extension().is_some_and(|x| x == "rs")
                && !p.ends_with("drag.rs")
                && !p.ends_with("drag_tests.rs")
                && std::fs::read_to_string(&p)
                    .expect("source")
                    .contains("Interaction::Grab")
            {
                bad.push(p.display().to_string());
            }
        }
    }
    let kit = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = Vec::new();
    walk(&kit.join("src"), &mut bad);
    walk(&kit.join("../lucidra-app/src"), &mut bad);
    assert!(bad.is_empty(), "use drag::grab(): {bad:?}");
}
