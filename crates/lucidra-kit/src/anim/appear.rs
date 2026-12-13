// SPDX-License-Identifier: GPL-3.0-or-later
//! `Appear<T>`: a thing that enters and leaves (a dialog, a menu, a toast, a floating player, a
//! card): it comes in by its `Enter` pose and `Pace` and, when hidden, **stays drawn as a copy**
//! of the last `T` while it fades out (the leaving copy the app used to keep by hand).
use std::time::Instant;

use iced::{Element, Point};

use super::super::context_menu::inert;
use super::super::fade;
use super::super::motion::{Enter, Moving, Pace, Shown};
use super::shift_of;

/// One state field: `appear.show(value, now)` / `appear.hide(now)`, then in the view
/// `appear.view(now, origin, |value| element)` (`None` when nothing is drawn).
#[derive(Debug, Clone)]
pub struct Appear<T> {
    shown: Shown,
    enter: Enter,
    value: Option<T>,
}

impl<T> Appear<T> {
    /// Hidden, nothing moving.
    pub fn new(pace: Pace, enter: Enter, now: Instant) -> Appear<T> {
        Appear {
            shown: Shown::at_rest(pace, false, now),
            enter,
            value: None,
        }
    }

    /// Shows `value` (a new one while one is leaving replaces it and comes back from where it is).
    pub fn show(&mut self, value: T, now: Instant) {
        self.value = Some(value);
        match fade::cpu() {
            true => self.shown = Shown::at_rest(self.shown.pace(), true, now),
            false => self.shown.open(now),
        }
    }

    /// Replaces the value of what is shown, without restarting its entrance (a counter that
    /// ticks while its line is up).
    pub fn refresh(&mut self, value: T) {
        if self.on() {
            self.value = Some(value);
        }
    }

    /// Hides it: the last value fades out as a copy.
    pub fn hide(&mut self, now: Instant) {
        match fade::cpu() {
            true => {
                self.shown = Shown::at_rest(self.shown.pace(), false, now);
                self.value = None;
            }
            false => self.shown.close(now),
        }
    }

    /// Asked to be shown (opening or open).
    pub fn on(&self) -> bool {
        self.shown.is_open()
    }

    /// Drawn at all at `now`: shown, or still leaving.
    pub fn visible(&self, now: Instant) -> bool {
        self.value.is_some() && (self.on() || self.shown.alpha(now) > 0.0)
    }

    /// Its opacity at `now` (0..1).
    pub fn alpha(&self, now: Instant) -> f32 {
        self.shown.alpha(now)
    }

    /// The value shown or leaving.
    pub fn value(&self) -> Option<&T> {
        self.value.as_ref()
    }

    /// The value shown or leaving, to change a part of it in place.
    pub fn value_mut(&mut self) -> Option<&mut T> {
        self.value.as_mut()
    }

    /// Drops the leaving copy once it is gone (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        if !self.visible(now) {
            self.value = None;
        }
    }

    /// The element at `now`: `build(&value)` as it is when at rest (no wrapper, no cost), else
    /// at its opacity and pose (`origin`: the point it grows from; `None`: its own centre).
    /// A leaving copy is drawn, not live: it is wrapped in `context_menu::inert` (no event, no
    /// hover, no focus) while it fades, so it never takes a press meant for what is under it.
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        origin: Option<Point>,
        build: impl FnOnce(&T) -> Element<'a, M>,
    ) -> Option<Element<'a, M>> {
        let value = self.value.as_ref().filter(|_| self.visible(now))?;
        let alpha = self.shown.alpha(now);
        let pose = self.shown.pose(now, self.enter);
        let element = match (alpha >= 1.0, pose == (1.0, 0.0, 0.0)) {
            (true, true) => build(value),
            _ => fade::fade(alpha, shift_of(pose, origin), || build(value)),
        };
        Some(match self.on() {
            true => element,
            false => inert(element),
        })
    }
}

impl<T> Moving for Appear<T> {
    fn moving(&self, now: Instant) -> bool {
        self.shown.moving(now)
    }
}

#[cfg(test)]
#[path = "appear_tests.rs"]
mod tests;
