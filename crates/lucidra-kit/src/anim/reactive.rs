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
#[path = "reactive_tests.rs"]
mod tests;
