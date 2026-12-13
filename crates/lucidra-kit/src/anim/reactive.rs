// SPDX-License-Identifier: GPL-3.0-or-later
//! `Reactive` (`Lift` + `Press`): a wrapper that makes any element answer the pointer: hover
//! lifts it (2 px, tiles 4 px and scaled 1.02), a press shrinks it to 0.96 and springs back. It
//! needs no state in the app: it reads the pointer itself and asks for its own frames
//! (`Shell::request_redraw_at`, on the shared 16 ms beat) only while it moves, so at rest it is
//! free. Only the drawing moves (hit areas stay put). Instant on the CPU renderer and under
//! reduced motion. `Track` is its pure state, tested without a window.
// ponytail: the shadow growing under a lifted tile belongs to the tile's own style (it has no
// handle on this wrapper); add a `lift()` read-out for styles when the grid's tiles are migrated.
use std::cell::Cell;
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Transformation, Vector, mouse, window};

use super::super::fade;
use super::super::motion::{self, Moving, Spring};
use super::go;

/// How a `Reactive` answers: lift px, hover scale, press shrink.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub lift: f32,
    pub scale: f32,
    pub press: bool,
}

impl Look {
    /// A button or chip: lifts 2 px, shrinks when pressed.
    pub const BUTTON: Look = Look {
        lift: motion::HOVER_LIFT,
        scale: 1.0,
        press: true,
    };
    /// A tile or card: lifts 4 px, grows 1.02, shrinks when pressed.
    pub const TILE: Look = Look {
        lift: motion::HOVER_LIFT_TILE,
        scale: motion::HOVER_SCALE_TILE,
        press: true,
    };
    /// Only the press shrink (a control that must not move on hover).
    pub const PRESS: Look = Look {
        lift: 0.0,
        scale: 1.0,
        press: true,
    };
    /// Never moves: hover and press show only in the control's own fill (the sidebar's rows,
    /// owner 2026-12-13: "no jumping").
    pub const STILL: Look = Look {
        lift: 0.0,
        scale: 1.0,
        press: false,
    };

    /// (scale, dy px) for a hover of `h` and a press of `p` (0..1, a little past 1 while a
    /// spring settles).
    pub fn pose(&self, h: f32, p: f32) -> (f32, f32) {
        let press = if self.press {
            motion::lerp(1.0, motion::PRESS_SCALE, p)
        } else {
            1.0
        };
        (motion::lerp(1.0, self.scale, h) * press, -self.lift * h)
    }
}

/// The pure state of one `Reactive`: the pointer's two flags and the two springs they drive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Track {
    over: bool,
    down: bool,
    hover: Spring,
    press: Spring,
}

impl Track {
    pub fn new(now: Instant) -> Track {
        Track {
            over: false,
            down: false,
            hover: Spring::at_rest(0.0, now),
            press: Spring::at_rest(0.0, now),
        }
    }

    /// The pointer is (not) over it and the primary button is (not) down; `true` when that
    /// changed something (a frame is wanted).
    pub fn pointer(&mut self, over: bool, down: bool, now: Instant) -> bool {
        if (over, down) == (self.over, self.down) {
            return false;
        }
        self.over = over;
        self.down = down;
        let (h, p) = (f32::from(u8::from(over)), f32::from(u8::from(over && down)));
        let hover = motion::HOVER_PACE;
        go(
            &mut self.hover,
            h,
            if over { hover.open } else { hover.close },
            now,
        );
        let press = motion::PRESS;
        go(
            &mut self.press,
            p,
            if p > 0.0 { press.open } else { press.close },
            now,
        );
        true
    }

    /// (hover, press) at `now`.
    pub fn at(&self, now: Instant) -> (f32, f32) {
        (self.hover.at(now), self.press.at(now))
    }
}

impl Moving for Track {
    fn moving(&self, now: Instant) -> bool {
        self.hover.moving(now) || self.press.moving(now)
    }
}

pub struct Reactive<'a, M> {
    content: Element<'a, M>,
    look: Look,
    /// Gallery and goldens: draw at this (hover, press) instead of the pointer's.
    fixed: Option<(f32, f32)>,
}

impl<'a, M: 'a> Reactive<'a, M> {
    pub fn new(content: impl Into<Element<'a, M>>, look: Look) -> Self {
        Reactive {
            content: content.into(),
            look,
            fixed: None,
        }
    }

    /// Draws at this hover and press (0..1) whatever the pointer does.
    pub fn posed(mut self, hover: f32, press: f32) -> Self {
        self.fixed = Some((hover, press));
        self
    }
}

impl<'a, M: 'a> From<Reactive<'a, M>> for Element<'a, M> {
    fn from(r: Reactive<'a, M>) -> Self {
        Element::new(r)
    }
}

struct State {
    track: Track,
    /// The time of the last frame drawn (what `draw` reads: it has no clock of its own).
    now: Cell<Instant>,
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Reactive<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(State {
            track: Track::new(now),
            now: Cell::new(now),
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }
    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
        if self.fixed.is_some() {
            return;
        }
        let st = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                st.now.set(*now);
                if st.track.moving(*now) {
                    shell.request_redraw_at(*now + motion::FRAME);
                }
            }
            Event::Mouse(m) => {
                let over = cursor.is_over(layout.bounds());
                let down = match m {
                    mouse::Event::ButtonPressed(mouse::Button::Left) => over,
                    mouse::Event::ButtonReleased(mouse::Button::Left) => false,
                    _ => st.track.down && over,
                };
                if st.track.pointer(over, down, Instant::now()) {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        fade::note_renderer(renderer);
        let st = tree.state.downcast_ref::<State>();
        // (the CPU renderer has no frame to spare: no lift and no shrink there, the control as at rest)
        let (h, p) = match (self.fixed, fade::cpu()) {
            (Some(fixed), _) => fixed,
            (None, true) => (0.0, 0.0),
            (None, false) => st.track.at(st.now.get()),
        };
        let (scale, dy) = self.look.pose(h, p);
        let draw = |r: &mut iced::Renderer| {
            self.content.as_widget().draw(
                &tree.children[0],
                r,
                theme,
                style,
                layout,
                cursor,
                viewport,
            );
        };
        if scale == 1.0 && dy == 0.0 {
            return draw(renderer);
        }
        use iced::advanced::Renderer as _;
        let c: Point = layout.bounds().center();
        renderer.with_transformation(
            Transformation::translate(c.x, c.y + dy)
                * Transformation::scale(scale)
                * Transformation::translate(-c.x, -c.y),
            draw,
        );
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, iced::Theme, iced::Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// A tile or card that rises on hover and shrinks on press (`Look::TILE`); spare the import.
pub fn lift<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Reactive::new(content, Look::TILE).into()
}

/// A button's look: a small lift on hover, a shrink on press (`Look::BUTTON`).
pub fn button<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Reactive::new(content, Look::BUTTON).into()
}

/// Press shrink only.
pub fn press<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    Reactive::new(content, Look::PRESS).into()
}

#[cfg(test)]
mod tests {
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
        let mut ui =
            UserInterface::build(view(), Size::new(200.0, 100.0), Cache::default(), &mut r);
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
                iced_runtime::user_interface::State::Updated { redraw_request, .. } => {
                    redraw_request
                }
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
}
