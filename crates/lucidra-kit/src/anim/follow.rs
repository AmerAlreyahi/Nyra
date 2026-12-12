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
mod tests {
    use std::time::Duration;

    use iced::advanced::{clipboard, graphics::Viewport, mouse, renderer};
    use iced::widget::{Space, container};
    use iced::{Color, Theme};
    use iced_runtime::user_interface::{Cache, UserInterface};

    use super::*;
    use crate::testing::shot;

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
    }

    /// A red square, 50 px in, followed with `target` (one unit = 40 px to the right).
    fn view(target: f32) -> Element<'static, ()> {
        container(Follow::new(
            container(Space::new().width(10).height(10)).style(|_| container::Style {
                background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                ..container::Style::default()
            }),
            target,
            Vector::new(40.0, 0.0),
        ))
        .padding(iced::Padding::ZERO.left(50))
        .into()
    }

    /// The leftmost column holding red, after the pointer-less `events` ran on `ui`.
    fn red_x(ui: &mut UserInterface<'_, (), Theme, iced::Renderer>, r: &mut iced::Renderer) -> f32 {
        let size = Size::new(200.0, 40.0);
        let style = renderer::Style {
            text_color: Color::WHITE,
        };
        ui.draw(r, &Theme::Dark, &style, mouse::Cursor::Unavailable);
        let mut pixmap = tiny_skia::Pixmap::new(200, 40).unwrap();
        let mut mask = tiny_skia::Mask::new(200, 40).unwrap();
        shot::cpu(r).draw(
            &mut pixmap.as_mut(),
            &mut mask,
            &Viewport::with_physical_size(Size::new(200, 40), 1.0),
            &[Rectangle::with_size(size)],
            Color::BLACK,
        );
        let px = shot::bgra_to_rgba(&pixmap);
        (0..200)
            .find(|x| {
                (0..40).any(|y| px[(y * 200 + x) * 4] > 200 && px[(y * 200 + x) * 4 + 1] < 60)
            })
            .map_or(-1.0, |x| x as f32)
    }

    /// AC-ML-4 (tick): with a scale per unit, the content pops: it starts smaller (turning on) and
    /// settles at its own size.
    #[test]
    fn ac_ml_4_a_scaled_follow_pops_to_its_size() {
        gpu();
        let size = Size::new(200.0, 40.0);
        let mut r = shot::renderer();
        let view = |target: f32| -> Element<'static, ()> {
            container(
                Follow::new(
                    container(Space::new().width(20).height(20)).style(|_| container::Style {
                        background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                        ..container::Style::default()
                    }),
                    target,
                    Vector::ZERO,
                )
                .scaling(0.5),
            )
            .padding(iced::Padding::ZERO.left(50))
            .into()
        };
        let mut ui = UserInterface::build(view(0.0), size, Cache::default(), &mut r);
        let at_rest = red_x(&mut ui, &mut r);
        assert_eq!(at_rest, 50.0);
        gpu();
        let mut ui = UserInterface::build(view(1.0), size, ui.into_cache(), &mut r);
        // (turning on: it starts at half size about its centre: 5 px in from its left edge)
        let start = red_x(&mut ui, &mut r);
        assert!((start - 55.0).abs() < 2.0, "{start}");
        let mut out = Vec::new();
        let _ = ui.update(
            &[Event::Window(window::Event::RedrawRequested(
                Instant::now() + Duration::from_secs(3),
            ))],
            mouse::Cursor::Unavailable,
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
        assert_eq!(red_x(&mut ui, &mut r), 50.0, "settled at its own size");
    }

    /// AC-ML-6 (GLIDE): a changed target draws the content where it was and a spring brings it to
    /// its place (the toggle's knob); it asks for frames while it moves and not after.
    #[test]
    fn ac_ml_6_a_followed_value_glides_by_its_distance() {
        gpu();
        let size = Size::new(200.0, 40.0);
        let mut r = shot::renderer();
        let mut ui = UserInterface::build(view(0.0), size, Cache::default(), &mut r);
        assert_eq!(red_x(&mut ui, &mut r), 50.0, "at rest in its place");
        // the target goes to 1: laid out 50 px in still, drawn 40 px back at the start
        // (drawing noted the CPU renderer: say "GPU" again, as the window does)
        gpu();
        let mut ui = UserInterface::build(view(1.0), size, ui.into_cache(), &mut r);
        let start = red_x(&mut ui, &mut r);
        assert!((start - 10.0).abs() < 2.0, "starts where it was: {start}");
        let frame = |ui: &mut UserInterface<'_, (), Theme, iced::Renderer>,
                     r: &mut iced::Renderer,
                     at: Instant| {
            let mut out = Vec::new();
            let (state, _) = ui.update(
                &[Event::Window(window::Event::RedrawRequested(at))],
                mouse::Cursor::Unavailable,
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
        let t = Instant::now();
        let ask = frame(&mut ui, &mut r, t + Duration::from_millis(70));
        assert_eq!(
            ask,
            window::RedrawRequest::At(t + Duration::from_millis(70) + motion::FRAME)
        );
        let mid = red_x(&mut ui, &mut r);
        assert!(mid > start + 4.0 && mid < 52.0, "moving: {mid}");
        let done = frame(&mut ui, &mut r, t + Duration::from_secs(3));
        assert_eq!(done, window::RedrawRequest::Wait, "settled: no more frames");
        assert_eq!(red_x(&mut ui, &mut r), 50.0, "back in its place");
    }

    /// AC-ML-8: under reduced motion a followed value (the toggle's knob, the tick's pop) is in its
    /// place at once and asks for no frame.
    #[test]
    fn ac_ml_8_a_followed_value_is_in_place_when_motion_is_reduced() {
        gpu();
        let size = Size::new(200.0, 40.0);
        let mut r = shot::renderer();
        let mut ui = UserInterface::build(view(0.0), size, Cache::default(), &mut r);
        assert_eq!(red_x(&mut ui, &mut r), 50.0);
        gpu();
        motion::set_reduced(true);
        let mut ui = UserInterface::build(view(1.0), size, ui.into_cache(), &mut r);
        assert_eq!(red_x(&mut ui, &mut r), 50.0, "the knob is there at once");
        let mut out = Vec::new();
        let (state, _) = ui.update(
            &[Event::Window(
                window::Event::RedrawRequested(Instant::now()),
            )],
            mouse::Cursor::Unavailable,
            &mut r,
            &mut clipboard::Null,
            &mut out,
        );
        let ask = match state {
            iced_runtime::user_interface::State::Updated { redraw_request, .. } => redraw_request,
            _ => window::RedrawRequest::Wait,
        };
        assert_eq!(ask, window::RedrawRequest::Wait, "no frame asked");
        // (the tick's pop: a scaled follow turning on is full size at once)
        let pop = |target: f32| -> Element<'static, ()> {
            container(
                Follow::new(
                    container(Space::new().width(20).height(20)).style(|_| container::Style {
                        background: Some(Color::from_rgb(1.0, 0.0, 0.0).into()),
                        ..container::Style::default()
                    }),
                    target,
                    Vector::ZERO,
                )
                .scaling(0.5),
            )
            .padding(iced::Padding::ZERO.left(50))
            .into()
        };
        let mut ui = UserInterface::build(pop(0.0), size, Cache::default(), &mut r);
        let _ = red_x(&mut ui, &mut r);
        gpu();
        motion::set_reduced(true);
        let mut ui = UserInterface::build(pop(1.0), size, ui.into_cache(), &mut r);
        assert_eq!(
            red_x(&mut ui, &mut r),
            50.0,
            "the tick is full size at once"
        );
        motion::set_reduced(false);
    }
}
