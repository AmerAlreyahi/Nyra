// SPDX-License-Identifier: GPL-3.0-or-later
//! The search pill's accent edge fades in when it gets the keyboard and out when it loses it
//! (`WIDGET` pace, AC-ML-3 / AC-ML-6). A text input's look is a function of its status at draw
//! time, so the fade is a clock the style asks ([`level`]) while [`host`], around the pill, keeps
//! the frame time and asks for frames while it moves (and one more after a press or a key, the
//! events that move focus, so the draw that sees the change is followed by a frame).
//! One glow for the window: the title bar's pill is the only user.
use std::cell::Cell;
use std::time::Instant;

use iced::advanced::Shell;
use iced::advanced::layout::Layout;
use iced::advanced::widget::Tree;
use iced::{Element, Event, Rectangle, keyboard, mouse};

use super::super::fade;
use super::super::motion::{self, Shown};
use super::super::wrap;

thread_local! {
    static GLOW: Cell<Shown> = Cell::new(Shown::at_rest(motion::WIDGET, false, Instant::now()));
    static FRAME: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// How lit the edge is (0..1) at the last frame, the pill being `focused` as drawn.
pub fn level(focused: bool) -> f32 {
    let now = FRAME.get().unwrap_or_else(Instant::now);
    let mut s = GLOW.get();
    if s.is_open() != focused {
        s = match (fade::cpu(), focused) {
            (true, _) => Shown::at_rest(motion::WIDGET, focused, now),
            (false, true) => {
                s.open(now);
                s
            }
            (false, false) => {
                s.close(now);
                s
            }
        };
        GLOW.set(s);
    }
    s.alpha(now)
}

/// The pill's host: keeps the frame time and the frames coming while the edge moves.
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
        match event {
            Event::Window(iced::window::Event::RedrawRequested(now)) => {
                FRAME.set(Some(*now));
                if GLOW.get().moving(*now) {
                    shell.request_redraw_at(*now + motion::FRAME);
                }
            }
            // (focus moves on these: the next frame draws it, and a frame must follow that one)
            // ponytail: one extra frame per press or key anywhere, not only where focus moves
            // (the host cannot see the pill's focus); narrow it when the pill exposes its state.
            Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Keyboard(keyboard::Event::KeyPressed { .. }) => {
                shell.request_redraw_at(Instant::now() + motion::FRAME);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// AC-ML-6 (GLIDE): the edge is dark at rest, comes up over the frames after the pill gets
    /// focus, goes back down when it loses it, and is instant on the CPU renderer.
    #[test]
    fn ac_ml_6_the_search_pills_edge_fades_in_and_out() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        FRAME.set(Some(t0));
        GLOW.set(Shown::at_rest(motion::WIDGET, false, t0));
        assert_eq!(level(false), 0.0);
        assert_eq!(level(true), 0.0, "focus just came: it starts dark");
        FRAME.set(Some(ms(60)));
        let mid = level(true);
        assert!(mid > 0.05 && mid < 1.0, "{mid}");
        FRAME.set(Some(ms(800)));
        assert_eq!(level(true), 1.0);
        assert!(!GLOW.get().moving(ms(800)));
        level(false);
        FRAME.set(Some(ms(840)));
        let down = level(false);
        assert!(down > 0.0 && down < 1.0, "{down}");
        FRAME.set(Some(ms(2000)));
        assert_eq!(level(false), 0.0);
        fade::set_cpu(true);
        assert_eq!(level(true), 1.0, "the CPU renderer");
        FRAME.set(None);
    }

    /// AC-ML-8: under reduced motion the edge is lit at once and nothing is left moving.
    #[test]
    fn ac_ml_8_the_edge_is_instant_when_motion_is_reduced() {
        fade::set_cpu(false);
        motion::set_reduced(true);
        let t0 = Instant::now();
        FRAME.set(Some(t0));
        GLOW.set(Shown::at_rest(motion::WIDGET, false, t0));
        assert_eq!(level(true), 1.0);
        assert!(!GLOW.get().moving(t0));
        assert_eq!(level(false), 0.0);
        assert!(!GLOW.get().moving(t0));
        motion::set_reduced(false);
        FRAME.set(None);
    }
}
