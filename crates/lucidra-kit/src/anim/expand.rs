// SPDX-License-Identifier: GPL-3.0-or-later
//! `Expand`: a real animated size (a sidebar's width, a group's height, an error's details, a
//! side panel): the content is laid out in a box of the animated length, clipped, so **the
//! layout around it follows** (neighbours move), not only the drawing.
use std::time::Instant;

use iced::advanced::layout;
use iced::advanced::widget::Tree;
use iced::alignment::Horizontal;
use iced::widget::{Space, container};
use iced::{Element, Length, Size};

use super::super::dir;
use super::super::motion::{self, Moving, Spring};
use super::super::wrap::{Hook, wrap};
use super::go;

/// One state field: `expand.set(open, now)`; in the view `expand.height(now, full, content)` or
/// `expand.width(now, full, content)` with `full` the open size in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Expand {
    open: bool,
    k: Spring,
}

impl Expand {
    pub fn new(open: bool, now: Instant) -> Expand {
        Expand {
            open,
            k: Spring::at_rest(f32::from(u8::from(open)), now),
        }
    }

    /// Opens (a spring, `EXPAND_OPEN`) or closes (shorter, never past closed) from where it is.
    pub fn set(&mut self, open: bool, now: Instant) {
        self.open = open;
        let pace = motion::EXPAND;
        let mv = if open { pace.open } else { pace.close };
        go(&mut self.k, f32::from(u8::from(open)), mv, now);
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// How open at `now`, 0..1 (a little past 1 while the spring settles).
    pub fn at(&self, now: Instant) -> f32 {
        self.k.at(now).max(0.0)
    }

    /// The length at `now` for an open size of `full` px.
    pub fn length(&self, now: Instant, full: f32) -> f32 {
        full * self.at(now)
    }

    /// `content` in a box of `length` along the axis (`horizontal`), clipped, **laid out at its
    /// full size** (`full`, not the animated one: a text does not re-wrap and a `Fill` content
    /// does not re-lay out on every frame) and anchored at the start edge, which is the right one
    /// in RTL, so the side that is cut is the end side.
    fn wrap<'a, M: 'a>(
        &self,
        now: Instant,
        content: Element<'a, M>,
        horizontal: bool,
        full: f32,
    ) -> Element<'a, M> {
        // The same tree whenever the content is drawn (a container around it, clipped only while
        // it moves), so its state survives the start and the end; closed at rest it is dropped.
        let own = content.as_widget().size();
        match (self.k.moving(now), self.open) {
            (false, false) => Space::new().width(0).height(0).into(),
            (false, true) => container(content)
                .width(own.width)
                .height(own.height)
                .into(),
            (true, _) => boxed(content, horizontal, self.length(now, full), full),
        }
    }

    /// `content` in a box whose width goes from `floor` px (closed) to `full` (open): the box
    /// while it moves (the content laid out at `full`, clipped, start-aligned, as `width`), and
    /// the content itself, untouched, at rest: for a thing that is never gone (a sidebar that
    /// collapses to a rail).
    pub fn width_from<'a, M: 'a>(
        &self,
        now: Instant,
        floor: f32,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        match self.k.moving(now) {
            false => content,
            true => boxed(content, true, floor + (full - floor) * self.at(now), full),
        }
    }

    /// `content` in a box whose height is the animated length (its width is the parent's).
    pub fn height<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, false, full)
    }

    /// `content` in a box whose width is the animated length, anchored at the start edge.
    pub fn width<'a, M: 'a>(
        &self,
        now: Instant,
        full: f32,
        content: Element<'a, M>,
    ) -> Element<'a, M> {
        self.wrap(now, content, true, full)
    }
}

/// Draws its content in a layer of its own box, and gives it the pointer only inside that box.
/// (`container(..).clip(true)` only narrows the viewport the children are given: their quads
/// still draw outside.)
struct Clip;

impl<M> Hook<M> for Clip {
    fn update(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        event: &iced::Event,
        layout: layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn iced::advanced::Clipboard,
        shell: &mut iced::advanced::Shell<'_, M>,
        viewport: &iced::Rectangle,
    ) {
        let cursor = match cursor.is_over(layout.bounds()) {
            true => cursor,
            false => iced::mouse::Cursor::Unavailable,
        };
        content.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn draw(
        &self,
        content: &Element<'_, M>,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced::advanced::renderer::Style,
        layout: layout::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &iced::Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        if let Some(clip) = layout.bounds().intersection(viewport) {
            renderer.with_layer(clip, |r| {
                content
                    .as_widget()
                    .draw(tree, r, theme, style, layout, cursor, &clip)
            });
        }
    }
}

/// Lays its content out `full` px along the axis whatever room it is given (the box around it
/// is the animated, shorter one).
struct AtFull {
    horizontal: bool,
    full: f32,
}

impl<M> Hook<M> for AtFull {
    fn layout(
        &mut self,
        content: &mut Element<'_, M>,
        tree: &mut Tree,
        renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let max = limits.max();
        let max = match self.horizontal {
            true => Size::new(self.full, max.height),
            false => Size::new(max.width, self.full),
        };
        content
            .as_widget_mut()
            .layout(tree, renderer, &layout::Limits::new(Size::ZERO, max))
    }
}

/// `content` laid out at `full` along the axis in a clipped box of `length`, anchored at the
/// start edge (the right one in RTL).
fn boxed<'a, M: 'a>(
    content: Element<'a, M>,
    horizontal: bool,
    length: f32,
    full: f32,
) -> Element<'a, M> {
    let own = content.as_widget().size();
    let length = Length::Fixed(length);
    let boxed = container(wrap(content, AtFull { horizontal, full }));
    let boxed = match horizontal {
        true => boxed
            .width(length)
            .height(own.height)
            .align_x(match dir::rtl() {
                true => Horizontal::Right,
                false => Horizontal::Left,
            }),
        false => boxed.width(own.width).height(length),
    };
    wrap(boxed, Clip)
}

impl Moving for Expand {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}

#[cfg(test)]
#[path = "expand_tests.rs"]
mod tests;
