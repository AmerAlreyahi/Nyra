// SPDX-License-Identifier: GPL-3.0-or-later
//! The one way the controls over a photo and over a film hide and come back (owner 2026-12-23, as
//! VLC does it):
//!
//! - the mouse still for `motion::IDLE`: they hide by themselves (each stage's own `may_hide`);
//! - a click on the picture, or H: they hide at once, the pointer with them;
//! - the mouse moved, another click, or H: they come back.
//!
//! A hand shakes a little on a click: only a move of [`REAL_MOVE`] from where they were hidden
//! counts, or the click would seem to do nothing. The Viewer and the Player both hold a
//! [`ByHand`] and ask it on every move.
use iced::Point;

/// How far the mouse must go, from where it hid the controls, to bring them back (logical px).
const REAL_MOVE: f32 = 40.0;

/// Where the mouse was when the controls were hidden on purpose.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ByHand(Option<Point>);

impl ByHand {
    /// The controls were just hidden on purpose, the mouse at `at` (not seen yet: its next place).
    pub fn hid(&mut self, at: Option<Point>) {
        self.0 = at;
    }

    /// The mouse moved to `at` while the controls are hidden on purpose: whether they come back.
    pub fn moved(&mut self, at: Point) -> bool {
        self.0.get_or_insert(at).distance(at) >= REAL_MOVE
    }
}

#[cfg(test)]
#[path = "hide_tests.rs"]
mod tests;
