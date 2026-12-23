// SPDX-License-Identifier: GPL-3.0-or-later
//! The one way the controls over a photo and over a film hide and come back (owner 2026-12-23):
//!
//! - the mouse still for `motion::IDLE`: they hide by themselves (each stage's own `may_hide`);
//! - a click on the picture, or H: they hide on purpose, and stay away while the mouse moves over
//!   the picture (the pointer still shows, so nothing looks frozen);
//! - the mouse near an edge, where the controls are, another click, or H: they come back.
//!
//! The Viewer and the Player both hold a [`ByHand`] and ask it on every move.
use std::time::Instant;

use iced::{Point, Size};
use lucidra_kit::motion::IDLE;

/// The strips along the window's edges where the controls are (logical px): the top bar, the
/// bar or toolbar at the bottom, and the Viewer's previous / next at the sides.
const TOP: f32 = 80.0;
const BOTTOM: f32 = 140.0;
const SIDES: f32 = 80.0;

/// `at` is where the controls are, in a stage of `size` (not measured yet: everywhere is).
pub fn near_controls(at: Point, size: Size) -> bool {
    if size.width <= 0.0 || size.height <= 0.0 {
        return true;
    }
    // (a small window keeps a middle: a strip is never over a quarter of it)
    let (top, bottom) = (TOP.min(size.height / 4.0), BOTTOM.min(size.height / 4.0));
    let side = SIDES.min(size.width / 8.0);
    at.y < top || at.y > size.height - bottom || at.x < side || at.x > size.width - side
}

/// The controls hidden on purpose, and whether the pointer shows meanwhile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ByHand {
    pointer: bool,
}

impl ByHand {
    /// The controls were just hidden on purpose: the pointer goes with them.
    pub fn hid(&mut self) {
        self.pointer = false;
    }

    /// The mouse moved to `at` while the controls are hidden on purpose: `true` brings them back,
    /// else only the pointer shows.
    pub fn moved(&mut self, at: Point, size: Size) -> bool {
        self.pointer = !near_controls(at, size);
        !self.pointer
    }

    /// The pointer shows over the bare picture (a beat is wanted, to hide it again).
    pub fn pointer(&self) -> bool {
        self.pointer
    }

    /// A beat at `now`: the pointer hides once the mouse has been still.
    pub fn beat(&mut self, now: Instant, last_move: Instant) {
        if now.saturating_duration_since(last_move) >= IDLE {
            self.pointer = false;
        }
    }
}

#[cfg(test)]
#[path = "hide_tests.rs"]
mod tests;
