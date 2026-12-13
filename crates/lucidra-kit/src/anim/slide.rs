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
mod tests {
    use std::time::Duration;

    use super::*;

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        dir::set_default(false);
    }

    /// AC-ML-5 SLIDE: the arriving photo starts `SLIDE_SHIFT` px out on the travel side, fully
    /// opaque (+16 ms after a step too), and ends in place; the leaving one is the mirror (fades out, drifts away); back
    /// travels the other way; RTL swaps the sides; at rest nothing moves.
    #[test]
    fn ac_ml_5_a_step_slides_in_from_the_travel_side() {
        gpu();
        let t0 = Instant::now();
        let mut s = Slide::idle(t0);
        assert!(!s.moving(t0));
        s.start(true, t0);
        assert!(s.moving(t0));
        let (e, l) = (s.entering(t0), s.leaving(t0));
        assert_eq!(
            (e.alpha, e.dx),
            (1.0, motion::SLIDE_SHIFT),
            "forward: from the right, opaque at once"
        );
        assert_eq!((l.alpha, l.dx), (1.0, 0.0), "the old one starts in place");
        let first = s.entering(t0 + Duration::from_millis(16));
        assert_eq!(first.alpha, 1.0, "the new photo is never faint");
        let mid = t0 + Duration::from_millis(80);
        let (e, l) = (s.entering(mid), s.leaving(mid));
        assert!(e.alpha == 1.0 && e.dx > 0.0 && e.dx < motion::SLIDE_SHIFT);
        assert!(
            l.alpha > 0.0 && l.alpha < 1.0 && l.dx < 0.0,
            "the old one drifts left"
        );
        let end = t0 + Duration::from_secs(2);
        assert!(!s.moving(end));
        assert_eq!((s.entering(end).alpha, s.entering(end).dx), (1.0, 0.0));
        assert_eq!(s.leaving(end).alpha, 0.0);
        s.start(false, end);
        assert_eq!(
            s.entering(end).dx,
            -motion::SLIDE_SHIFT,
            "back: from the left"
        );
        dir::set_default(true);
        s.start(true, end);
        assert_eq!(
            s.entering(end).dx,
            -motion::SLIDE_SHIFT,
            "RTL forward: from the left"
        );
        dir::set_default(false);
    }

    /// AC-ML-8: no step moves under reduced motion or on the CPU renderer.
    #[test]
    fn ac_ml_8_a_step_is_instant_when_reduced_or_on_the_cpu() {
        gpu();
        let t0 = Instant::now();
        motion::set_reduced(true);
        let mut s = Slide::idle(t0);
        s.start(true, t0);
        assert!(!s.moving(t0), "reduced");
        assert_eq!(s.entering(t0).dx, 0.0);
        motion::set_reduced(false);
        fade::set_cpu(true);
        s.start(true, t0);
        assert!(!s.moving(t0), "cpu");
        fade::set_cpu(false);
    }
}
