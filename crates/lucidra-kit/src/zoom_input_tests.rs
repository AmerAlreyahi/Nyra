// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests of `zoom_input`: the steps a stream of wheel and pinch deltas completes (AC-TZ-1, AC-TZ-8).
use crate::zoom_input::*;
use iced::{Event, Point, Size, keyboard, mouse};

/// AC-TZ-8 (pinch as Ctrl + wheel lines, Windows): a notch is a step either way.
#[test]
fn ac_tz_8_a_wheel_notch_is_one_step_and_a_turn_drops_the_rest() {
    let mut p = Pinch::default();
    let up = mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let down = mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 };
    assert_eq!((p.wheel(up), p.wheel(up), p.wheel(down)), (1, 1, -1));
    // a touchpad's smooth scroll: pixels gather into a step
    let px = |y| mouse::ScrollDelta::Pixels { x: 0.0, y };
    let got: Vec<i32> = (0..6).map(|_| p.wheel(px(25.0))).collect();
    assert_eq!(
        got.iter().sum::<i32>(),
        2,
        "150 px is two 60 px steps: {got:?}"
    );
    // a half step up then a turn down starts again from nothing
    let mut p = Pinch::default();
    assert_eq!(p.push(0.6), 0);
    assert_eq!(p.push(-0.6), 0, "the turn dropped the 0.6");
    assert_eq!(p.push(-0.6), -1);
}

/// AC-TZ-8 (pinch as a magnification gesture, macOS): small deltas gather into a step.
#[test]
fn ac_tz_8_a_magnify_gesture_gathers_into_steps() {
    let mut p = Pinch::default();
    let total: i32 = (0..10).map(|_| p.magnify(0.05)).sum();
    assert_eq!(total, 2, "0.5 of magnification is two steps");
    assert_eq!(p.magnify(f64::NAN), 0);
    assert_eq!(p.magnify(-0.3), -1);
}

#[derive(Debug, PartialEq)]
enum Out {
    Zoom(i32),
    /// The scroll area's offset as it reported it.
    Scrolled(i32),
}

/// Runs `events` over a tall scroll area inside `zoomable`, the pointer at its middle.
fn run(events: &[Event]) -> Vec<Out> {
    use iced::Fill;
    use iced::widget::{Space, column, scrollable};
    use iced_runtime::user_interface::{Cache, UserInterface};
    let size = Size::new(300.0, 200.0);
    let tall = scrollable(column![Space::new().width(Fill).height(3000)])
        .width(Fill)
        .height(Fill)
        .on_scroll(|v| Out::Scrolled(v.absolute_offset().y as i32));
    let view = zoomable(tall, |z| Out::Zoom(z.steps));
    let mut renderer = crate::testing::shot::renderer();
    let mut ui = UserInterface::build(view, size, Cache::default(), &mut renderer);
    let at = mouse::Cursor::Available(Point::new(100.0, 100.0));
    let mut messages = Vec::new();
    let redraw = Event::Window(iced::window::Event::RedrawRequested(
        std::time::Instant::now(),
    ));
    let all: Vec<Event> = events.iter().cloned().chain([redraw]).collect();
    ui.update(
        &all,
        at,
        &mut renderer,
        &mut iced::advanced::clipboard::Null,
        &mut messages,
    );
    messages
}

fn ctrl() -> Event {
    Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::COMMAND))
}

fn wheel(delta: mouse::ScrollDelta) -> Event {
    Event::Mouse(mouse::Event::WheelScrolled { delta })
}

/// AC-TZ-1: a plain wheel scrolls the area and zooms nothing.
#[test]
fn ac_tz_1_a_plain_wheel_still_scrolls() {
    let out = run(&[wheel(mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 })]);
    assert!(
        out.iter().any(|o| matches!(o, Out::Scrolled(y) if *y > 0)),
        "{out:?}"
    );
    assert!(!out.iter().any(|o| matches!(o, Out::Zoom(_))), "{out:?}");
}

/// AC-TZ-8 (Windows: a touchpad pinch arrives as Ctrl + wheel lines): the step is reported
/// and the area under it does not scroll.
#[test]
fn ac_tz_8_ctrl_wheel_lines_zoom_and_do_not_scroll() {
    let out = run(&[ctrl(), wheel(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 })]);
    assert_eq!(out, [Out::Zoom(1), Out::Scrolled(0)]);
    let out = run(&[ctrl(), wheel(mouse::ScrollDelta::Lines { x: 0.0, y: -2.0 })]);
    assert_eq!(out, [Out::Zoom(-2), Out::Scrolled(0)]);
}

/// AC-TZ-8 (macOS and Linux touchpads: Ctrl + two-finger scroll in pixels): small deltas
/// gather, a step is reported once 60 px have passed, and none of it scrolls.
#[test]
fn ac_tz_8_ctrl_pixel_scroll_gathers_into_steps() {
    let px = |y| wheel(mouse::ScrollDelta::Pixels { x: 0.0, y });
    // (the area reports its offset once, at rest: it never moved)
    assert_eq!(run(&[ctrl(), px(30.0)]), [Out::Scrolled(0)]);
    assert_eq!(
        run(&[ctrl(), px(30.0), px(40.0)]),
        [Out::Zoom(1), Out::Scrolled(0)]
    );
}

/// AC-TZ-8 (command is Ctrl on Windows and Linux, Cmd on macOS): a wheel with only Shift held
/// is no zoom.
#[test]
fn ac_tz_8_shift_alone_does_not_zoom() {
    let shift = Event::Keyboard(keyboard::Event::ModifiersChanged(
        keyboard::Modifiers::SHIFT,
    ));
    let out = run(&[shift, wheel(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 })]);
    assert!(!out.iter().any(|o| matches!(o, Out::Zoom(_))), "{out:?}");
}

/// AC-TZ-8: the keys held come from the app's own tracking (`wrap::set_held`), which sees every
/// event: a Ctrl released while the grid was not on screen cannot stay "held" in the wheel hook.
#[test]
fn ac_tz_8_a_ctrl_released_while_the_grid_was_hidden_does_not_stick() {
    use crate::wrap::set_held;
    let out = run(&[
        ctrl(),
        wheel(mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 }),
    ]);
    assert_eq!(out, [Out::Zoom(1), Out::Scrolled(0)]);
    // (the same thread, a new frame: the app saw the release, the grid did not)
    set_held(keyboard::Modifiers::empty());
    let out = run(&[wheel(mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 })]);
    assert!(!out.iter().any(|o| matches!(o, Out::Zoom(_))), "{out:?}");
    assert!(
        out.iter().any(|o| matches!(o, Out::Scrolled(y) if *y > 0)),
        "{out:?}"
    );
}

/// AC-TZ-8: one event never asks for more than five steps (a huge delta must not loop).
#[test]
fn ac_tz_8_one_event_is_at_most_five_steps() {
    let mut p = Pinch::default();
    assert_eq!(p.push(1.0e9), 5);
    assert_eq!(p.push(-1.0e9), -5);
    assert_eq!(p.wheel(mouse::ScrollDelta::Lines { x: 0.0, y: 3.0e9 }), 5);
    assert_eq!(p.magnify(1.0e12), 5);
    assert_eq!(p.push(f32::INFINITY), 0, "not a number of steps");
}
