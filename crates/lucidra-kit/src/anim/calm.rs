// SPDX-License-Identifier: GPL-3.0-or-later
//! The calm hover of a picture tile (owner 2026-12-15, "Hover (replaces bounce)"): nothing
//! moves. The frame stays where it is; the picture inside zooms 3 % over 200 ms on a plain ease
//! (no spring, no overshoot), a soft outline appears and a play badge fades in. Like `Reactive`
//! it needs no state in the app: it reads the pointer itself and asks for its own frames only
//! while it eases, so at rest it is free. Only the drawing changes (the hit area stays put).
//! A press on the badge is the badge's own message (`play`), anything else goes to the content.
//! [`Ease`] is its pure state, tested without a window.
use std::cell::Cell;
use std::time::{Duration, Instant};

use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{self, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, overlay};
use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Size, Transformation,
    Vector, alignment, mouse, window,
};

use super::super::fade;
use super::super::icon::{FONT, Icon};
use super::super::motion::FRAME;
use super::super::tokens::media;

/// How much the picture grows at full hover (3 %).
pub const ZOOM: f32 = 0.03;
/// How long the ease takes, in and out.
pub const LEN: Duration = Duration::from_millis(200);
/// The outline's width, px.
const OUTLINE: f32 = 2.0;

/// A value that eases between 0 and 1 over [`LEN`] on a plain cubic ease-out: never past either.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ease {
    from: f32,
    to: f32,
    at: Instant,
}

impl Ease {
    pub fn new(now: Instant) -> Ease {
        Ease {
            from: 0.0,
            to: 0.0,
            at: now,
        }
    }

    /// Where it is at `now` (0..=1).
    pub fn at(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.at).as_secs_f32() / LEN.as_secs_f32()).min(1.0);
        let out = 1.0 - (1.0 - t).powi(3);
        (self.from + (self.to - self.from) * out).clamp(0.0, 1.0)
    }

    /// Heads for `on` (1) or off (0) from where it is; `true` when that is a new direction.
    pub fn set(&mut self, on: bool, now: Instant) -> bool {
        let to = f32::from(u8::from(on));
        if self.to == to {
            return false;
        }
        *self = Ease {
            from: self.at(now),
            to,
            at: now,
        };
        true
    }

    /// Jumps to `on` at once (the CPU renderer has no frame to spare).
    pub fn jump(&mut self, on: bool, now: Instant) {
        let v = f32::from(u8::from(on));
        *self = Ease {
            from: v,
            to: v,
            at: now,
        };
    }

    /// Still on its way at `now`.
    pub fn moving(&self, now: Instant) -> bool {
        self.from != self.to && now.saturating_duration_since(self.at) < LEN
    }
}

/// A picture tile with the calm hover.
pub struct Calm<'a, M> {
    content: Element<'a, M>,
    corner: f32,
    /// The play badge's diameter, px (0: none) and what a press on it says.
    badge: f32,
    play: Option<M>,
    /// Gallery and goldens: draw at this hover (0..1) whatever the pointer does.
    fixed: Option<f32>,
}

impl<'a, M: Clone + 'a> Calm<'a, M> {
    /// `content` (the picture) with rounded `corner`s.
    pub fn new(content: impl Into<Element<'a, M>>, corner: f32) -> Self {
        Calm {
            content: content.into(),
            corner,
            badge: 0.0,
            play: None,
            fixed: None,
        }
    }

    /// A play badge of `size` px that sends `msg` when pressed.
    pub fn badge(mut self, size: f32, msg: M) -> Self {
        self.badge = size;
        self.play = Some(msg);
        self
    }

    /// Draws at this hover (0..1) whatever the pointer does.
    pub fn posed(mut self, hover: f32) -> Self {
        self.fixed = Some(hover);
        self
    }

    fn badge_at(&self, b: Rectangle) -> Rectangle {
        Rectangle::new(
            Point::new(
                b.center_x() - self.badge / 2.0,
                b.center_y() - self.badge / 2.0,
            ),
            Size::new(self.badge, self.badge),
        )
    }
}

impl<'a, M: Clone + 'a> From<Calm<'a, M>> for Element<'a, M> {
    fn from(c: Calm<'a, M>) -> Self {
        Element::new(c)
    }
}

struct State {
    ease: Ease,
    over: bool,
    /// The time of the last frame (what `draw` reads: it has no clock of its own).
    now: Cell<Instant>,
}

impl<M: Clone> Widget<M, iced::Theme, iced::Renderer> for Calm<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(State {
            ease: Ease::new(now),
            over: false,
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
        let bounds = layout.bounds();
        // (a press on the badge is the badge's: the picture under it never sees it)
        if let (Some(msg), Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))) =
            (&self.play, event)
            && cursor.is_over(self.badge_at(bounds))
            && cursor.is_over(bounds)
        {
            shell.publish(msg.clone());
            shell.capture_event();
            return;
        }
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
                if st.ease.moving(*now) {
                    shell.request_redraw_at(*now + FRAME);
                }
            }
            Event::Mouse(_) => {
                let over = cursor.is_over(bounds);
                if over != st.over {
                    st.over = over;
                    let now = Instant::now();
                    match fade::cpu() {
                        true => st.ease.jump(over, now),
                        false => {
                            st.ease.set(over, now);
                        }
                    }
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
        let h = self.fixed.unwrap_or_else(|| st.ease.at(st.now.get()));
        let bounds = layout.bounds();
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
        if h <= 0.0 {
            return draw(renderer);
        }
        // the picture grows inside its frame: the frame's rectangle clips it
        let c = bounds.center();
        let scale = 1.0 + ZOOM * h;
        if let Some(clip) = bounds.intersection(viewport) {
            renderer.with_layer(clip, |r| {
                r.with_transformation(
                    Transformation::translate(c.x, c.y)
                        * Transformation::scale(scale)
                        * Transformation::translate(-c.x, -c.y),
                    draw,
                );
            });
        }
        let accent = super::super::themes::c().accent;
        renderer.fill_quad(
            Quad {
                bounds,
                border: Border {
                    color: Color {
                        a: 0.55 * h,
                        ..accent
                    },
                    width: OUTLINE,
                    radius: self.corner.into(),
                },
                ..Quad::default()
            },
            Background::Color(Color::TRANSPARENT),
        );
        if self.badge > 0.0 {
            let b = self.badge_at(bounds);
            renderer.fill_quad(
                Quad {
                    bounds: b,
                    border: Border::default().rounded(self.badge / 2.0),
                    ..Quad::default()
                },
                Background::Color(Color {
                    a: 0.55 * h,
                    ..media::SCRIM
                }),
            );
            renderer.fill_text(
                text::Text {
                    content: Icon::Play.glyph().to_string(),
                    bounds: b.size(),
                    size: (self.badge * 0.42).into(),
                    line_height: text::LineHeight::default(),
                    font: FONT,
                    align_x: text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    shaping: text::Shaping::Basic,
                    wrapping: text::Wrapping::None,
                },
                b.center(),
                Color {
                    a: h,
                    ..media::ON_GLASS
                },
                b,
            );
        }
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
#[path = "calm_tests.rs"]
mod tests;
