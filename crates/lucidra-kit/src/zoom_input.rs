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

use super::wrap::{Hook, held, set_held, wrap};

/// Wheel lines for one step (a mouse notch is one line).
const LINES_PER_STEP: f32 = 1.0;
/// Wheel pixels for one step (a touchpad's smooth scroll).
const PIXELS_PER_STEP: f32 = 60.0;
/// The most steps one event asks for.
const MAX_STEPS: f32 = 5.0;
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
        if units == 0.0 || !units.is_finite() {
            return 0;
        }
        if self.acc != 0.0 && self.acc.signum() != units.signum() {
            self.acc = 0.0;
        }
        self.acc += units;
        let whole = self.acc.trunc();
        self.acc -= whole;
        // (a huge delta is a few steps, not a loop: the rest is dropped)
        whole.clamp(-MAX_STEPS, MAX_STEPS) as i32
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
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => set_held(*m),
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if held().command() => {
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
