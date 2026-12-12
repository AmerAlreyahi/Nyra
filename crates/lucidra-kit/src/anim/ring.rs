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
mod tests {
    use std::time::Duration;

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

    /// One frame of a window with the keyboard on `target`, as iced runs it: the root begins the
    /// frame, the focused control's `update` places the ring, then it is drawn. Returns where the
    /// ring is drawn and whether the frame asked for another.
    fn frame_at(now: Instant, target: Rectangle) -> (Rectangle, bool) {
        let mut messages: Vec<()> = vec![];
        let mut shell = Shell::new(&mut messages);
        begin(now);
        frame(target, 4.0, &mut shell);
        let drawn = at(target, 4.0).0;
        (
            drawn,
            shell.redraw_request() != iced::window::RedrawRequest::Wait,
        )
    }

    /// AC-ML-6 (GLIDE): the first ring appears in place; a ring that moves to the next control
    /// glides there (between the two mid-way, on it after), and its clock stops after.
    #[test]
    fn ac_ml_6_the_focus_ring_glides_between_controls() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        reset(t0);
        assert_eq!(frame_at(t0, rect(10.0)).0, rect(10.0), "appears in place");
        assert_eq!(frame_at(ms(100), rect(10.0)), (rect(10.0), false), "still");
        // focus moves: from where the ring is (at the frame the move was seen)
        let (at_move, asks) = frame_at(ms(120), rect(200.0));
        assert_eq!(at_move, rect(10.0));
        assert!(asks, "the frame asks for the next one");
        let mid = frame_at(ms(200), rect(200.0)).0.x;
        assert!(mid > 20.0 && mid < 200.0, "{mid}");
        assert_eq!(frame_at(ms(1500), rect(200.0)), (rect(200.0), false));
    }

    /// Break B3 / review R5: a human's pause (450 ms, the window draws nothing meanwhile) is no
    /// gap: the ring was on screen, so the next Tab glides, and the very frame of the Tab asks
    /// for the next one (nothing else does).
    #[test]
    fn ac_ml_6_the_ring_glides_after_a_human_pause_and_asks_for_frames() {
        gpu();
        let t0 = Instant::now();
        reset(t0);
        let _ = frame_at(t0, rect(0.0));
        let (drawn, asks) = frame_at(t0 + Duration::from_millis(450), rect(200.0));
        assert!(
            drawn.x < 199.0,
            "jumped to the next control: x = {}",
            drawn.x
        );
        assert!(asks, "the Tab's frame asks for the glide's frames");
    }

    /// AC-ML-6: a ring that was gone (a frame drew none) appears at its control, and reduced
    /// motion (and the CPU renderer) jump to the next one.
    #[test]
    fn ac_ml_6_a_gone_ring_appears_in_place_and_reduced_motion_jumps() {
        gpu();
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        reset(t0);
        let _ = frame_at(t0, rect(10.0));
        // a frame with no ring drawn (the focus went to a text field), then another
        begin(ms(50));
        begin(ms(100));
        assert_eq!(frame_at(ms(150), rect(300.0)).0, rect(300.0), "was gone");
        motion::set_reduced(true);
        reset(t0);
        let _ = frame_at(t0, rect(10.0));
        assert_eq!(frame_at(ms(50), rect(300.0)).0, rect(300.0), "reduced");
        motion::set_reduced(false);
        fade::set_cpu(true);
        reset(t0);
        let _ = frame_at(t0, rect(10.0));
        assert_eq!(frame_at(ms(50), rect(300.0)).0, rect(300.0), "the CPU");
        fade::set_cpu(false);
        reset(t0);
    }

    /// Break B7: a target with no size or place (NaN, infinite) is drawn as it is and does not
    /// poison the ring for the next control.
    #[test]
    fn ac_ml_6_a_target_that_is_not_a_number_does_not_poison_the_ring() {
        gpu();
        let t0 = Instant::now();
        reset(t0);
        let _ = frame_at(t0, rect(0.0));
        let bad = Rectangle::new(Point::new(f32::NAN, 0.0), Size::new(f32::INFINITY, 10.0));
        let _ = frame_at(t0 + Duration::from_millis(16), bad);
        let (b, _) = frame_at(t0 + Duration::from_millis(32), rect(100.0));
        assert!(b.x.is_finite() && b.x < 100.0, "poisoned: {b:?}");
    }
}
