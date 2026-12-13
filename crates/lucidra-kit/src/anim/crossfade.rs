// SPDX-License-Identifier: GPL-3.0-or-later
//! `Crossfade<T>`: the old content stays while the new fades in over it (album art, the
//! now-playing text, a slideshow, a placeholder turning into the photo). No dip in between.
use std::time::Instant;

use iced::widget::{Space, stack};
use iced::{Element, Fill};

use super::super::context_menu::inert;
use super::super::fade::{self, Shift};
use super::super::motion::{self, Moving, Spring};
use super::go;

/// One state field: `crossfade.show(value, now)`; in the view `crossfade.view(now, |v| element)`.
#[derive(Debug, Clone)]
pub struct Crossfade<T> {
    cur: T,
    prev: Option<T>,
    /// 0 = the old, 1 = the new.
    k: Spring,
}

impl<T: Clone + PartialEq> Crossfade<T> {
    pub fn new(value: T, now: Instant) -> Crossfade<T> {
        Crossfade {
            cur: value,
            prev: None,
            k: Spring::at_rest(1.0, now),
        }
    }

    /// Fades to `value` (`CROSSFADE`, 250 ms); `false` when it is the current one.
    pub fn show(&mut self, value: T, now: Instant) -> bool {
        if value == self.cur {
            return false;
        }
        self.prev = Some(std::mem::replace(&mut self.cur, value));
        self.k = Spring::at_rest(0.0, now);
        go(&mut self.k, 1.0, motion::CROSSFADE_PACE.open, now);
        true
    }

    pub fn value(&self) -> &T {
        &self.cur
    }

    /// Drops the old content once it has left (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        if !self.k.moving(now) {
            self.prev = None;
        }
    }

    /// The element at `now`: the new content in a `Fill` stack above the old one (an empty
    /// `Space` at rest); the shape of the tree never changes (see `Switch::view`).
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        build: impl Fn(&T) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let moving = self.k.moving(now);
        let Some(prev) = self.prev.as_ref().filter(|_| moving) else {
            return stack![Space::new(), build(&self.cur)]
                .width(Fill)
                .height(Fill)
                .into();
        };
        let new = fade::fade(self.k.at(now).clamp(0.0, 1.0), Shift::NONE, || {
            build(&self.cur)
        });
        stack![inert(build(prev)), new]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

impl<T> Moving for Crossfade<T> {
    fn moving(&self, now: Instant) -> bool {
        self.prev.is_some() && self.k.moving(now)
    }
}

#[cfg(test)]
#[path = "crossfade_tests.rs"]
mod tests;
