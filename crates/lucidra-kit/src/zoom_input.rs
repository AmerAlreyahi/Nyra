// SPDX-License-Identifier: GPL-3.0-or-later
//! Zoom gestures over a scroll area (docs/specs/timeline-zoom.md AC-TZ-1): Ctrl + wheel, which is
//! also how Windows delivers a touchpad pinch (the driver holds a synthetic Ctrl and sends wheel
//! lines), becomes whole zoom steps and is kept from scrolling the area under it. A plain wheel
//! goes through untouched.
//!
//! Pinch as a gesture event (macOS's `PinchGesture`) is [`Pinch::magnify`]: winit sends it, but
//! iced 0.14's `iced_winit` has no arm for it, so no `iced::Event` carries it on any OS yet;
//! Linux (X11, Wayland) has no pinch in winit at all. The accumulator is ready for the day iced
//! forwards it; until then the macOS and Linux touchpad zoom with Ctrl + two-finger scroll.
use std::cell::Cell;

use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::advanced::{Clipboard, Shell};
use iced::{Element, Event, Point, Rectangle, Size, keyboard, mouse};

use super::wrap::{Hook, wrap};

/// Wheel lines for one step (a mouse notch is one line).
const LINES_PER_STEP: f32 = 1.0;
/// Wheel pixels for one step (a touchpad's smooth scroll).
const PIXELS_PER_STEP: f32 = 60.0;
/// Pinch magnification (a full pinch is about 1.0) for one step.
const MAGNIFY_PER_STEP: f32 = 0.25;

/// Gathers small wheel and pinch deltas into whole steps.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pinch {
    acc: f32,
}

impl Pinch {
    /// Adds `units` (steps, fractions allowed; positive: bigger) and returns the whole steps now
    /// due, signed. A turn the other way drops what was gathered.
    pub fn push(&mut self, units: f32) -> i32 {
        if units == 0.0 || units.is_nan() {
            return 0;
        }
        if self.acc != 0.0 && self.acc.signum() != units.signum() {
            self.acc = 0.0;
        }
        self.acc += units;
        let whole = self.acc.trunc();
        self.acc -= whole;
        whole as i32
    }

    /// A mouse wheel or touchpad scroll delta, as the steps it completes.
    pub fn wheel(&mut self, delta: mouse::ScrollDelta) -> i32 {
        match delta {
            mouse::ScrollDelta::Lines { y, .. } => self.push(y / LINES_PER_STEP),
            mouse::ScrollDelta::Pixels { y, .. } => self.push(y / PIXELS_PER_STEP),
        }
    }

    /// A pinch gesture's magnification delta (positive: fingers apart).
    pub fn magnify(&mut self, delta: f64) -> i32 {
        self.push(delta as f32 / MAGNIFY_PER_STEP)
    }
}

/// What the area reports: whole steps (positive: bigger) with the pointer inside the area.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoomed {
    pub steps: i32,
    pub at: Point,
    pub area: Size,
}

thread_local! {
    /// The keys held, as the window last reported them (the wheel event carries none).
    static MODS: Cell<keyboard::Modifiers> = const { Cell::new(keyboard::Modifiers::empty()) };
    static GATHERED: Cell<Pinch> = const { Cell::new(Pinch { acc: 0.0 }) };
}

struct Zoomer<M>(Box<dyn Fn(Zoomed) -> M>);

impl<M> Hook<M> for Zoomer<M> {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => MODS.set(*m),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if MODS.get().command() => {
                if let Some(at) = cursor.position_in(layout.bounds()) {
                    let mut gathered = GATHERED.get();
                    let steps = gathered.wheel(*delta);
                    GATHERED.set(gathered);
                    if steps != 0 {
                        let area = layout.bounds().size();
                        shell.publish((self.0)(Zoomed { steps, at, area }));
                    }
                    // (Ctrl + wheel zooms; the scroll area under it must not also scroll)
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }
}

/// `content` with Ctrl + wheel turned into `on_zoom` messages instead of scrolling it.
pub fn zoomable<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    on_zoom: impl Fn(Zoomed) -> M + 'static,
) -> Element<'a, M> {
    wrap(content, Zoomer(Box::new(on_zoom)))
}

/// Tests: the steps a stream of wheel and pinch deltas completes (AC-TZ-1, AC-TZ-8).
#[cfg(test)]
mod tests {
    use super::*;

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
        Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL))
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
}
