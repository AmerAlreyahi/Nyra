// SPDX-License-Identifier: GPL-3.0-or-later
//! `Slide`: a step from one photo to the next (`SLIDE`, AC-ML-5). The new photo is current at
//! once (input and decode are never delayed) and fully opaque from the first frame (PLAN §2 "next
//! image instant"): it is drawn `SLIDE_SHIFT` px away on the travel side and glides to its place
//! on top of the old one, which drifts the other way and fades out underneath. Forward comes in from the end edge (the right; the left in RTL), back from the
//! start edge. Instant under reduced motion and on the CPU renderer.
use std::time::Instant;

use super::super::dir;
use super::super::fade;
use super::super::motion::{self, Moving, Shown};

/// Where each of the two photos is drawn: opacity 0..1 and a horizontal offset in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub alpha: f32,
    pub dx: f32,
}

/// The step in flight, if any (`Slide::idle` at rest).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slide {
    shown: Shown,
    /// Which edge the new photo comes from: `+1` the right of the window, `-1` the left.
    side: f32,
}

impl Slide {
    /// Nothing moving.
    pub fn idle(now: Instant) -> Slide {
        Slide {
            shown: Shown::at_rest(motion::SLIDE_PACE, true, now),
            side: 1.0,
        }
    }

    /// A step starts at `now`; `forward` is next (in RTL the screen sides swap). A step that
    /// finds one still moving is the caller's to skip (a held key shows photos, not motion).
    pub fn start(&mut self, forward: bool, now: Instant) {
        self.side = match forward != dir::rtl() {
            true => 1.0,
            false => -1.0,
        };
        self.shown = match fade::cpu() {
            true => Shown::at_rest(motion::SLIDE_PACE, true, now),
            false => Shown::opening(motion::SLIDE_PACE, now),
        };
    }

    /// Where the arriving photo is drawn at `now`: always opaque, only its place glides.
    pub fn entering(&self, now: Instant) -> Look {
        Look {
            alpha: 1.0,
            dx: self.side * self.shown.rest(now, motion::SLIDE_SHIFT),
        }
    }

    /// Where the leaving photo is drawn at `now` (nothing once `alpha` is 0).
    pub fn leaving(&self, now: Instant) -> Look {
        Look {
            alpha: 1.0 - self.shown.alpha(now),
            dx: -self.side * (motion::SLIDE_SHIFT - self.shown.rest(now, motion::SLIDE_SHIFT)),
        }
    }
}

impl Moving for Slide {
    fn moving(&self, now: Instant) -> bool {
        self.shown.moving(now)
    }
}

#[cfg(test)]
#[path = "slide_tests.rs"]
mod tests;
