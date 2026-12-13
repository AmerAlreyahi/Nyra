// SPDX-License-Identifier: GPL-3.0-or-later
//! `Stagger`: the items of a grid or list enter one after another (30 ms apart, the first 12
//! only, so the whole entrance is over within 360 ms + one item's spring): each scales 0.9 -> 1,
//! rises 10 px and fades. Started by a screen enter or a filter change, never by scrolling.
use std::time::Instant;

use iced::Element;

use super::super::fade;
use super::super::motion::{self, Moving, Shown};
use super::shift_of;

/// One state field: `stagger.restart(now)` on a screen enter / filter change; in the view
/// `stagger.view(now, index, || element)` for each item (`index`: its place on screen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stagger {
    start: Option<Instant>,
}

impl Stagger {
    /// Nothing entering (every item is where it is).
    pub fn new() -> Stagger {
        Stagger { start: None }
    }

    /// The items enter again from now (nothing on the CPU renderer or under reduced motion).
    pub fn restart(&mut self, now: Instant) {
        self.start = (!fade::cpu() && !motion::reduced()).then_some(now);
    }

    /// When item `index` starts, after the first `STAGGER_MAX` items all start with the last.
    fn delay(index: usize) -> std::time::Duration {
        motion::STAGGER_STEP * (index as u32).min(motion::STAGGER_MAX)
    }

    /// Item `index` at `now`: as it is when it has arrived, else at its pose.
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        index: usize,
        build: impl FnOnce() -> Element<'a, M>,
    ) -> Element<'a, M> {
        let Some(start) = self.start else {
            return build();
        };
        let at = start + Self::delay(index);
        let shown = Shown::opening(motion::LIST, at);
        // (the wrapper stays once it has arrived: a tile whose tree changed would lose its hover)
        let alpha = shown.alpha(now);
        let pose = shown.pose(now, motion::STAGGER_ENTER);
        fade::fade(alpha, shift_of(pose, None), build)
    }
}

impl Default for Stagger {
    fn default() -> Self {
        Stagger::new()
    }
}

impl Moving for Stagger {
    fn moving(&self, now: Instant) -> bool {
        self.start.is_some_and(|s| {
            !motion::reduced()
                && now < s + Self::delay(motion::STAGGER_MAX as usize) + motion::LIST_OPEN
        })
    }
}

#[cfg(test)]
#[path = "stagger_tests.rs"]
mod tests;
