// SPDX-License-Identifier: GPL-3.0-or-later
//! A tooltip's pill rises into place (`POPOVER`, AC-ML-6): iced draws the pill in an overlay that
//! is told nothing of time, so the control the tooltip belongs to ([`host`]) keeps the clock: it
//! notes when the pointer came over it, asks for frames while the pill is still rising, and the
//! pill ([`pill`]) draws itself moved by how far it has risen. Opaque (the pill's text is
//! coloured when it is built, so it cannot fade at draw time), instant under reduced motion and
//! on the CPU renderer.
use std::cell::Cell;
use std::time::Instant;

use iced::advanced::Shell;
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::{Element, Event, Rectangle, mouse};

use super::super::fade::{self, Shift};
use super::super::motion::{self, Shown};
use super::super::wrap;
use super::shift_of;

thread_local! {
    /// The control the pointer is over (its bounds), since when, and the last frame's time.
    static TIP: Cell<Option<(Rectangle, Instant)>> = const { Cell::new(None) };
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// The pill's shift `since` the pointer came over its control, at frame `now`.
fn pose(since: Instant, now: Instant) -> Shift {
    if fade::cpu() {
        return Shift::NONE;
    }
    let shown = Shown::opening(motion::POPOVER, since);
    shift_of(shown.pose(now, motion::POPOVER_ENTER), None)
}

/// The pill of a tooltip: it rises into place after the pointer came over its host.
pub fn pill<'a, M: 'a>(content: Element<'a, M>) -> Element<'a, M> {
    fade::moved_by(content, || match (TIP.get(), FRAME.get()) {
        (Some((_, since)), Some(now)) => pose(since, now),
        _ => Shift::NONE,
    })
}

/// The control a tooltip belongs to: keeps the pill's clock.
pub fn host<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    wrap::wrap(content, Host)
}

struct Host;

impl<M> wrap::Hook<M> for Host {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
        let bounds = layout.bounds();
        let over = cursor.is_over(bounds);
        match (over, TIP.get()) {
            (true, Some((b, _))) if b == bounds => {}
            (true, _) => TIP.set(Some((bounds, Instant::now()))),
            (false, Some((b, _))) if b == bounds => TIP.set(None),
            _ => {}
        }
        if let Event::Window(iced::window::Event::RedrawRequested(now)) = event {
            FRAME.set(Some(*now));
            if let (true, Some((b, since))) = (over, TIP.get())
                && b == bounds
                && !fade::cpu()
                && Shown::opening(motion::POPOVER, since).moving(*now)
            {
                shell.request_redraw_at(*now + motion::FRAME);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// AC-ML-6 (POPOVER): the pill starts 6 px low, is between that and rest part-way, and rests
    /// after `POPOVER_OPEN`; reduced motion and the CPU renderer draw it in place.
    #[test]
    fn ac_ml_6_a_tooltip_pill_rises_into_place() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let at = |ms| pose(t0, t0 + Duration::from_millis(ms)).offset.y;
        assert_eq!(at(0), 6.0);
        let mid = at(60);
        assert!(mid > 0.0 && mid < 6.0, "{mid}");
        assert_eq!(at(400), 0.0);
        motion::set_reduced(true);
        assert_eq!(at(0), 0.0, "reduced motion");
        motion::set_reduced(false);
        fade::set_cpu(true);
        assert_eq!(at(0), 0.0, "the CPU renderer");
        fade::set_cpu(false);
    }
}
