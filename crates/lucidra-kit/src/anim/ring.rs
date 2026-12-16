// SPDX-License-Identifier: GPL-3.0-or-later
//! The keyboard focus ring glides from one control to the next (`GLIDE`, AC-ML-6): a focused
//! control draws its ring with [`at`], which answers where the ring is now (the control's own
//! bounds once it has arrived), and asks for frames with [`frame`] from its `update` while the
//! ring moves. One ring for the whole window (a thread-local: the UI runs on one thread); a
//! ring that has not been drawn for a moment (focus came from nowhere) appears in place.
use std::cell::RefCell;
use std::time::Instant;

use iced::Rectangle;
use iced::advanced::Shell;

use super::Glide;
use crate::motion::{self, Moving};

/// Where the ring is: `[x, y, width, height, radius]` gliding.
struct Ring {
    glide: Glide<5>,
    to: [f32; 5],
    /// The time of the frame being handled (`RedrawRequested`).
    now: Instant,
    /// A ring was drawn in the frame before this one (it is on screen: the next glides from it).
    /// Frames, not the clock: an idle window draws nothing, so a pause of any length is no gap.
    visible: bool,
    /// A ring was drawn in this frame.
    drawn: bool,
}

impl Ring {
    fn new(now: Instant) -> Ring {
        Ring {
            glide: Glide::new([0.0; 5], now),
            to: [0.0; 5],
            now,
            visible: false,
            drawn: false,
        }
    }

    /// A new frame: what was drawn in the last one is what is on screen.
    fn begin(&mut self, now: Instant) {
        self.now = now;
        self.visible = std::mem::take(&mut self.drawn);
    }

    /// The ring for a control at `target` (radius `radius`): where it is drawn now. A new target
    /// is glided to from where the ring is, or jumped to when no ring was on screen.
    fn at(&mut self, target: Rectangle, radius: f32) -> (Rectangle, f32) {
        let to = [target.x, target.y, target.width, target.height, radius];
        // (a control laid out in no space at all: no glide to or from it)
        if !to.iter().all(|v| v.is_finite()) {
            self.drawn = true;
            return (target, radius);
        }
        if self.to != to {
            self.to = to;
            match self.visible || self.drawn {
                true => self.glide.set(to, self.now),
                false => self.glide = Glide::new(to, self.now),
            }
        }
        self.drawn = true;
        let v = self.glide.all(self.now);
        (
            Rectangle::new(
                iced::Point::new(v[0], v[1]),
                iced::Size::new(v[2].max(0.0), v[3].max(0.0)),
            ),
            v[4].max(0.0),
        )
    }
}

thread_local! {
    static RING: RefCell<Ring> = RefCell::new(Ring::new(Instant::now()));
}

/// Where a focused control at `bounds` (corner `radius`) draws its ring right now.
pub fn at(bounds: Rectangle, radius: f32) -> (Rectangle, f32) {
    RING.with(|r| r.borrow_mut().at(bounds, radius))
}

/// A frame of the window begins (its root's `update` on `RedrawRequested`).
pub fn begin(now: Instant) {
    RING.with(|r| r.borrow_mut().begin(now));
}

/// A focused control's `update` on a frame: the ring is sent to the control's place now, before
/// the draw, and the next frame is asked for while it moves (nothing else asks: an idle window
/// draws nothing).
pub fn frame<M>(bounds: Rectangle, radius: f32, shell: &mut Shell<'_, M>) {
    RING.with(|r| {
        let mut r = r.borrow_mut();
        let (now, visible) = (r.now, r.visible);
        // (a ring that is not on screen is placed by the draw: it appears in place)
        if visible {
            let _ = r.at(bounds, radius);
            r.drawn = false;
        }
        if r.glide.moving(now) {
            shell.request_redraw_at(now + motion::FRAME);
        }
    });
}

/// Tests: forgets the ring (nothing was drawn yet).
#[cfg(test)]
fn reset(now: Instant) {
    RING.with(|r| *r.borrow_mut() = Ring::new(now));
}

#[cfg(test)]
#[path = "ring_tests.rs"]
mod tests;
