// SPDX-License-Identifier: GPL-3.0-or-later
//! The part of a film to keep (docs/specs/cut-convert.md): laid over a row of the film's pictures, it dims what
//! is left out, frames what stays with two ends to drag, and marks the place on screen. The thin line under it
//! says which stretch of the whole film the pictures show. Media time: left to right in every language.
//!
//! Drawn with quads only, as the scrubber; the look is data, the host holds the state.
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, renderer};
use iced::{Border, Color, Element, Event, Length, Point, Rectangle, Size, mouse, touch};

use super::button::faded;
use super::scale::{half, len};
use super::themes::{c, on};
use super::tokens::trim as k;

type R = iced::Renderer;
type T = iced::Theme;

/// What the pointer did (times in seconds).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Touch {
    /// An end is dragged here (`true`: the later one).
    End(bool, f32),
    /// It was let go.
    Let,
    /// A press or a drag on the pictures: this place.
    At(f32),
    /// The thin line: this place of the whole film.
    Far(f32),
}

pub struct Trim<'a, M> {
    /// The stretch the pictures show, the film's length, the place on screen.
    window: (f32, f32),
    total: f32,
    at: f32,
    /// What stays; without `ends` all of it does and nothing can be dragged.
    part: (f32, f32),
    ends: bool,
    on: Box<dyn Fn(Touch) -> M + 'a>,
}

impl<'a, M> Trim<'a, M> {
    pub fn new(window: (f32, f32), total: f32, at: f32, on: impl Fn(Touch) -> M + 'a) -> Self {
        Trim {
            window,
            total,
            at,
            part: window,
            ends: false,
            on: Box::new(on),
        }
    }

    pub fn part(mut self, from: f32, to: f32) -> Self {
        self.part = (from, to);
        self.ends = true;
        self
    }

    /// The pictures' place inside the widget.
    fn strip(b: Rectangle) -> Rectangle {
        let (x, y) = (b.x + len(k::HANDLE), b.y + len(k::OVER));
        let w = (b.width - 2.0 * len(k::HANDLE)).max(1.0);
        Rectangle::new(Point::new(x, y), Size::new(w, len(k::STRIP_H)))
    }

    fn x(&self, strip: Rectangle, t: f32) -> f32 {
        let (a, z) = self.window;
        let share = (t - a) / (z - a).max(0.001);
        strip.x + share.clamp(0.0, 1.0) * strip.width
    }

    fn time(&self, strip: Rectangle, x: f32) -> f32 {
        let (a, z) = self.window;
        a + ((x - strip.x) / strip.width).clamp(0.0, 1.0) * (z - a)
    }

    /// What a press at `p` takes hold of, and how far its end's edge is from it.
    fn hold(&self, b: Rectangle, p: Point) -> (Hold, f32) {
        let strip = Self::strip(b);
        if p.y > strip.y + strip.height + len(k::OVER) {
            return (Hold::Line, 0.0);
        }
        if !self.ends {
            return (Hold::Place, 0.0);
        }
        // (the handles lie outside the part: each is taken from its outer side and a little inside)
        let (x0, x1) = (self.x(strip, self.part.0), self.x(strip, self.part.1));
        let (wide, near) = (len(k::HANDLE), len(k::NEAR));
        let inner = near.min((x1 - x0) / 3.0);
        let first = p.x >= x0 - wide - near && p.x <= x0 + inner;
        let last = p.x >= x1 - inner && p.x <= x1 + wide + near;
        match (first, last) {
            // (both, when the part is a hair wide: the one on the pointer's side)
            (true, true) if p.x > f32::midpoint(x0, x1) => (Hold::Last, x1 - p.x),
            (true, _) => (Hold::First, x0 - p.x),
            (_, true) => (Hold::Last, x1 - p.x),
            _ => (Hold::Place, 0.0),
        }
    }

    fn touch(&self, b: Rectangle, hold: Hold, x: f32) -> Touch {
        let strip = Self::strip(b);
        match hold {
            Hold::First => Touch::End(false, self.time(strip, x)),
            Hold::Last => Touch::End(true, self.time(strip, x)),
            Hold::Place => Touch::At(self.time(strip, x)),
            Hold::Line => {
                let share = ((x - strip.x) / strip.width).clamp(0.0, 1.0);
                Touch::Far(share * self.total)
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    First,
    Last,
    Place,
    Line,
}

#[derive(Debug, Default)]
struct State {
    /// What is dragged, and how far from its edge it was taken.
    held: Option<(Hold, f32)>,
}

fn quad(r: &mut R, bounds: Rectangle, fill: Color, radius: f32, edge: Option<(f32, Color)>) {
    use iced::advanced::Renderer as _;
    let border = Border::default().rounded(radius);
    let border = match edge {
        Some((width, colour)) => border.width(width).color(colour),
        None => border,
    };
    r.fill_quad(
        renderer::Quad {
            bounds,
            border,
            ..renderer::Quad::default()
        },
        fill,
    );
}

fn span(x0: f32, x1: f32, y: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x0, y), Size::new((x1 - x0).max(0.0), h))
}

impl<M> Widget<M, T, R> for Trim<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(len(k::HEIGHT)))
    }
    fn layout(&mut self, _: &mut Tree, _: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, len(k::HEIGHT), Size::ZERO))
    }

    fn draw(
        &self,
        _: &Tree,
        r: &mut R,
        _: &T,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        let strip = Self::strip(b);
        let (top, h, right) = (strip.y, strip.height, strip.x + strip.width);
        let (x0, x1) = (self.x(strip, self.part.0), self.x(strip, self.part.1));
        if self.ends {
            let dim = faded(Color::BLACK, k::DIM);
            // (a picture's edge may be drawn a pixel further out)
            quad(r, span(strip.x - 1.0, x0, top, h), dim, 0.0, None);
            quad(r, span(x1, right + 1.0, top, h), dim, 0.0, None);
            let (wide, line) = (len(k::HANDLE), len(k::FRAME));
            let frame = span(x0 - wide, x1 + wide, top, h);
            let corner = half(k::CORNER);
            let edge = Some((line, c().accent));
            quad(r, frame, Color::TRANSPARENT, corner, edge);
            let [gw, gh] = k::GRIP.map(len);
            for (x, last) in [(x0 - wide, false), (x1, true)] {
                let round = match last {
                    false => iced::border::left(corner),
                    true => iced::border::right(corner),
                };
                let handle = renderer::Quad {
                    bounds: span(x, x + wide, top, h),
                    border: Border::default().rounded(round),
                    ..renderer::Quad::default()
                };
                use iced::advanced::Renderer as _;
                r.fill_quad(handle, c().accent);
                let middle = x + (wide - gw) / 2.0;
                let grip = span(middle, middle + gw, top + (h - gh) / 2.0, gh);
                quad(r, grip, on(c().accent), gw / 2.0, None);
            }
        }
        // the place on screen, a little taller than the pictures
        if self.at >= self.window.0 && self.at <= self.window.1 {
            let (w, over) = (len(k::PLACE), len(k::OVER));
            let x = self.x(strip, self.at) - w / 2.0;
            let line = span(x, x + w, top - over, h + 2.0 * over);
            quad(r, line, Color::WHITE, w / 2.0, None);
        }
        // the whole film under it: where the pictures are, and the part
        let (y, h) = (b.y + b.height - len(k::LINE_MID), len(k::LINE));
        let far = |t: f32| strip.x + (t / self.total.max(0.001)).clamp(0.0, 1.0) * strip.width;
        let line = |t0: f32, t1: f32, least: f32| {
            let (x0, x1) = (far(t0), far(t1));
            let more = (least - (x1 - x0)).max(0.0) / 2.0;
            let x0 = (x0 - more).clamp(strip.x, (right - least).max(strip.x));
            span(x0, (x1 + more).max(x0 + least).min(right), y - h / 2.0, h)
        };
        let round = h / 2.0;
        let whole = span(strip.x, right, y - h / 2.0, h);
        quad(r, whole, faded(c().text, k::LINE_ALPHA), round, None);
        let (a, z) = self.window;
        if z - a < self.total {
            let here = line(a, z, len(k::LEAST));
            quad(r, here, faded(c().text, k::HERE_ALPHA), round, None);
        }
        let kept = line(self.part.0, self.part.1, h);
        quad(r, kept, c().accent, round, None);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &R,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let b = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let Some(p) = cursor.position_over(b) else {
                    return;
                };
                let (hold, off) = self.hold(b, p);
                state.held = Some((hold, off));
                // (an end that is only pressed stays where it is)
                if matches!(hold, Hold::Place | Hold::Line) {
                    shell.publish((self.on)(self.touch(b, hold, p.x)));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if let (Some((hold, off)), Some(p)) = (state.held, cursor.position()) {
                    shell.publish((self.on)(self.touch(b, hold, p.x + off)));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.held.take().is_some() =>
            {
                shell.publish((self.on)(Touch::Let));
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &R,
    ) -> mouse::Interaction {
        let b = layout.bounds();
        let held = tree.state.downcast_ref::<State>().held.map(|h| h.0);
        let under = || cursor.position_over(b).map(|p| self.hold(b, p).0);
        match held.or_else(under) {
            Some(Hold::First | Hold::Last) => mouse::Interaction::ResizingHorizontally,
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }
}

impl<'a, M: 'a> From<Trim<'a, M>> for Element<'a, M> {
    fn from(trim: Trim<'a, M>) -> Self {
        Element::new(trim)
    }
}

#[cfg(test)]
#[path = "trim_tests.rs"]
mod tests;
