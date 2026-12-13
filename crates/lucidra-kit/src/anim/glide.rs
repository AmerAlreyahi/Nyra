// SPDX-License-Identifier: GPL-3.0-or-later
//! `Glide<N>`: N numbers that glide to new values (a toggle knob's x, a segmented thumb's x and
//! width, an indicator's y, a slider handle, a scroll offset): each is a spring that keeps its
//! position and velocity when retargeted. `Morph` is four of them, a rect turning into another.
use std::time::Instant;

use iced::{Element, Length, Padding, Rectangle, widget::container};

use super::super::motion::{self, Move, Moving, Spring};
use super::go;

/// One state field: `glide.set([x, w], now)`, then `glide.get(0, now)` in the view.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide<const N: usize> {
    springs: [Spring; N],
    mv: Move,
}

impl<const N: usize> Glide<N> {
    /// At rest on `values`; `mv` is how it moves (`GLIDE`: [`Glide::new`]).
    pub fn with(values: [f32; N], mv: Move, now: Instant) -> Glide<N> {
        Glide {
            springs: values.map(|v| Spring::at_rest(v, now)),
            mv,
        }
    }

    /// At rest on `values`, gliding by `GLIDE` (260 ms spring).
    pub fn new(values: [f32; N], now: Instant) -> Glide<N> {
        Glide::with(values, Move::spring(motion::GLIDE), now)
    }

    /// Glides to `values` from where each is and how fast it goes.
    pub fn set(&mut self, values: [f32; N], now: Instant) {
        for (s, v) in self.springs.iter_mut().zip(values) {
            go(s, v, self.mv, now);
        }
    }

    /// Value `i` at `now` (a spring may be past its target a moment).
    pub fn get(&self, i: usize, now: Instant) -> f32 {
        self.springs[i].at(now)
    }

    /// Every value at `now`.
    pub fn all(&self, now: Instant) -> [f32; N] {
        self.springs.map(|s| s.at(now))
    }

    /// Where each is going.
    pub fn target(&self) -> [f32; N] {
        self.springs.map(|s| s.target())
    }
}

impl<const N: usize> Moving for Glide<N> {
    fn moving(&self, now: Instant) -> bool {
        self.springs.iter().any(|s| s.moving(now))
    }
}

/// A segmented control's thumb: it glides from the old choice to the new (`GLIDE`), as the
/// progress `segmented` takes (`from`, `chosen`, `progress`). Choices are indices into the
/// control's options.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    from: usize,
    to: usize,
    k: Glide<1>,
}

impl Thumb {
    pub fn new(choice: usize, now: Instant) -> Thumb {
        Thumb {
            from: choice,
            to: choice,
            k: Glide::new([1.0], now),
        }
    }

    /// Glides to `choice` (`false` when it is the one it is on).
    // ponytail: a choice made mid-glide starts from the old choice, not from where the thumb
    // is; carry the thumb's position when a control is flipped faster than 260 ms matters.
    pub fn choose(&mut self, choice: usize, now: Instant) -> bool {
        if choice == self.to {
            return false;
        }
        self.from = self.to;
        self.to = choice;
        self.k = Glide::new([0.0], now);
        self.k.set([1.0], now);
        true
    }

    /// The choice the thumb leaves and the one it goes to.
    pub fn from(&self) -> usize {
        self.from
    }
    pub fn to(&self) -> usize {
        self.to
    }

    /// 0 at the old choice, 1 at the new one (a little past while the spring settles).
    pub fn progress(&self, now: Instant) -> f32 {
        self.k.get(0, now)
    }
}

impl Moving for Thumb {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}

/// A rect that turns into another (grid tile -> viewer, mini player -> stage): `[x, y, w, h]`
/// glide by `HERO`. In the view, `morph.view(now, content)` places the content in the animated
/// rect (window coordinates) inside a parent that fills the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Morph(Glide<4>);

impl Morph {
    pub fn new(rect: Rectangle, now: Instant) -> Morph {
        Morph(Glide::with(
            Self::of(rect),
            Move::spring(motion::HERO_OPEN),
            now,
        ))
    }

    fn of(r: Rectangle) -> [f32; 4] {
        [r.x, r.y, r.width, r.height]
    }

    /// Turns into `rect`: coming in (bigger) springs, going back is the shorter exit.
    pub fn to(&mut self, rect: Rectangle, now: Instant) {
        let t = self.0.target();
        let grows = rect.width * rect.height >= t[2] * t[3];
        self.0.mv = match grows {
            true => Move::spring(motion::HERO_OPEN),
            false => Move::exit(motion::HERO_CLOSE),
        };
        self.0.set(Self::of(rect), now);
    }

    /// The rect at `now` (width and height never negative).
    pub fn rect(&self, now: Instant) -> Rectangle {
        let [x, y, w, h] = self.0.all(now);
        Rectangle {
            x,
            y,
            width: w.max(0.0),
            height: h.max(0.0),
        }
    }

    /// `content` in the rect at `now`, laid out for real (its size is the rect's).
    pub fn view<'a, M: 'a>(&self, now: Instant, content: Element<'a, M>) -> Element<'a, M> {
        let r = self.rect(now);
        container(
            container(content)
                .width(Length::Fixed(r.width))
                .height(Length::Fixed(r.height)),
        )
        // (a spring may pass a negative x or y for a moment: no negative padding)
        .padding(Padding {
            top: r.y.max(0.0),
            left: r.x.max(0.0),
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

impl Moving for Morph {
    fn moving(&self, now: Instant) -> bool {
        self.0.moving(now)
    }
}

#[cfg(test)]
#[path = "glide_tests.rs"]
mod tests;
