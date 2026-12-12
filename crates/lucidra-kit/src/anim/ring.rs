// SPDX-License-Identifier: GPL-3.0-or-later
//! The keyboard focus ring glides from one control to the next (`GLIDE`, AC-ML-6): a focused
//! control draws its ring with [`at`], which answers where the ring is now (the control's own
//! bounds once it has arrived), and asks for frames with [`frame`] from its `update` while the
//! ring moves. One ring for the whole window (a thread-local: the UI runs on one thread); a
//! ring that has not been drawn for a moment (focus came from nowhere) appears in place.
use std::cell::RefCell;
use std::time::{Duration, Instant};

use iced::Rectangle;
use iced::advanced::Shell;

use super::Glide;
use crate::motion::{self, Moving};

/// A ring not drawn for this long is gone: the next one appears where its control is.
const GONE_AFTER: Duration = Duration::from_millis(400);

/// Where the ring is: `[x, y, width, height, radius]` gliding, and when it was last drawn.
struct Ring {
    glide: Glide<5>,
    to: [f32; 5],
    /// The time of the last frame (`RedrawRequested`) a focused control saw.
    now: Instant,
    /// When a focused control last drew it (the wall clock: `draw` has no frame time).
    drawn: Option<Instant>,
}

impl Ring {
    fn new(now: Instant) -> Ring {
        Ring {
            glide: Glide::new([0.0; 5], now),
            to: [0.0; 5],
            now,
            drawn: None,
        }
    }

    /// The ring for a control at `target` (radius `radius`): where it is drawn now. A new target
    /// is glided to from where the ring is, or jumped to when the ring was gone (`gone`).
    fn at(&mut self, target: Rectangle, radius: f32, gone: bool) -> (Rectangle, f32) {
        let to = [target.x, target.y, target.width, target.height, radius];
        if self.to != to {
            self.to = to;
            match gone {
                true => self.glide = Glide::new(to, self.now),
                false => self.glide.set(to, self.now),
            }
        }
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
    let wall = Instant::now();
    RING.with(|r| {
        let mut r = r.borrow_mut();
        let gone = r.drawn.is_none_or(|d| wall.duration_since(d) > GONE_AFTER);
        r.drawn = Some(wall);
        r.at(bounds, radius, gone)
    })
}

/// A focused control's `update` on a frame: the ring's clock is this frame's, and the next frame
/// is asked for while the ring still moves.
pub fn frame<M>(now: Instant, shell: &mut Shell<'_, M>) {
    RING.with(|r| {
        let mut r = r.borrow_mut();
        r.now = now;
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
mod tests {
    use iced::{Point, Size};

    use super::super::super::fade;
    use super::*;

    fn rect(x: f32) -> Rectangle {
        Rectangle::new(Point::new(x, 10.0), Size::new(40.0, 20.0))
    }

    fn gpu() {
        fade::set_cpu(false);
        motion::set_reduced(false);
    }

    /// AC-ML-6 (GLIDE): the first ring appears in place; a ring that moves to the next control
    /// glides there (between the two mid-way, on it after), and its clock stops after.
    #[test]
    fn ac_ml_6_the_focus_ring_glides_between_controls() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut r = Ring::new(t0);
        assert_eq!(
            r.at(rect(10.0), 4.0, true).0,
            rect(10.0),
            "appears in place"
        );
        r.now = ms(100);
        assert_eq!(r.at(rect(10.0), 4.0, false).0, rect(10.0), "still there");
        assert!(!r.glide.moving(ms(100)));
        // focus moves: from where the ring is (at the frame the move was seen)
        assert_eq!(r.at(rect(200.0), 4.0, false).0, rect(10.0));
        assert!(r.glide.moving(ms(100)));
        r.now = ms(180);
        let mid = r.at(rect(200.0), 4.0, false).0.x;
        assert!(mid > 20.0 && mid < 200.0, "{mid}");
        r.now = ms(1500);
        assert_eq!(r.at(rect(200.0), 4.0, false).0, rect(200.0));
        assert!(!r.glide.moving(ms(1500)), "the frame clock stops after");
    }

    /// AC-ML-6: a ring that was gone (nothing drew it for a moment) appears at its control, and
    /// reduced motion (and the CPU renderer) jump to the next one.
    #[test]
    fn ac_ml_6_a_gone_ring_appears_in_place_and_reduced_motion_jumps() {
        gpu();
        let t0 = Instant::now();
        let mut r = Ring::new(t0);
        let _ = r.at(rect(10.0), 4.0, true);
        assert_eq!(r.at(rect(300.0), 4.0, true).0, rect(300.0), "was gone");
        motion::set_reduced(true);
        let mut r = Ring::new(t0);
        let _ = r.at(rect(10.0), 4.0, true);
        assert_eq!(
            r.at(rect(300.0), 4.0, false).0,
            rect(300.0),
            "reduced motion"
        );
        motion::set_reduced(false);
        fade::set_cpu(true);
        let mut r = Ring::new(t0);
        let _ = r.at(rect(10.0), 4.0, true);
        assert_eq!(
            r.at(rect(300.0), 4.0, false).0,
            rect(300.0),
            "the CPU renderer"
        );
        fade::set_cpu(false);
        reset(t0);
    }
}
