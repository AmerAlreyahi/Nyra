// SPDX-License-Identifier: GPL-3.0-or-later
//! `Follow`: draws its content displaced by a spring that follows a number the view gives it
//! (a toggle's knob, a tick mark): when the number changes, the content starts where it was
//! and glides to its place. Layout and hit areas never move (only the drawing does), and it
//! keeps its own state in the widget tree, so the app needs no field for it. It asks for its
//! own frames only while it moves; instant on the CPU renderer and under reduced motion.
use std::cell::Cell;
use std::time::Instant;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Transformation, Vector, mouse, window};

use super::super::fade;
use super::super::motion::{self, Move, Spring};
use super::go;

pub struct Follow<'a, M> {
    content: Element<'a, M>,
    /// The value the content rests at (its drawn place is its laid-out place then).
    target: f32,
    /// The drawing's displacement for one unit of value, in px.
    per_unit: Vector,
    /// The scale's difference for one unit of value (about the content's centre): a tick that
    /// pops (grows from 0.75 to 1 with a little overshoot) is `0.25`.
    scale_per_unit: f32,
}

impl<'a, M: 'a> Follow<'a, M> {
    /// `content` as laid out is where `target` puts it; a value one unit lower draws it
    /// `per_unit` px back (so a knob at the end for 1.0 starts a move from the start edge).
    pub fn new(content: impl Into<Element<'a, M>>, target: f32, per_unit: Vector) -> Self {
        Follow {
            content: content.into(),
            target,
            per_unit,
            scale_per_unit: 0.0,
        }
    }

    /// Also scales by `k` per unit of value (about the content's centre).
    pub fn scaling(mut self, k: f32) -> Self {
        self.scale_per_unit = k;
        self
    }
}

impl<'a, M: 'a> From<Follow<'a, M>> for Element<'a, M> {
    fn from(f: Follow<'a, M>) -> Self {
        Element::new(f)
    }
}

struct State {
    spring: Spring,
    target: f32,
    now: Cell<Instant>,
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Follow<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(State {
            spring: Spring::at_rest(self.target, now),
            target: self.target,
            now: Cell::new(now),
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }
    fn diff(&self, tree: &mut Tree) {
        let st = tree.state.downcast_mut::<State>();
        if st.target != self.target {
            st.target = self.target;
            go(
                &mut st.spring,
                self.target,
                Move::spring(motion::GLIDE),
                Instant::now(),
            );
        }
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
        let st = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            st.now.set(*now);
            if st.spring.moving(*now) {
                shell.request_redraw_at(*now + motion::FRAME);
            }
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
        let gap = st.spring.at(st.now.get()) - st.target;
        let off = self.per_unit * gap;
        let scale = 1.0 + self.scale_per_unit * gap;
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
        if off == Vector::ZERO && scale == 1.0 {
            return draw(renderer);
        }
        use iced::advanced::Renderer as _;
        let c = layout.bounds().center();
        renderer.with_transformation(
            Transformation::translate(c.x + off.x, c.y + off.y)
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

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;
