// SPDX-License-Identifier: GPL-3.0-or-later
//! The slide of media chrome (`CHROME_SHIFT`, AC-ML-5): while the bars of a viewer or a player
//! show and hide they also travel a few px: the top bar down from above, the toolbar up from below,
//! the side arrows in from their own edges, all by the fader's opacity (so the two always agree
//! and reversing mid-way never jumps).
use iced::Vector;

use super::super::dir;
use super::super::fade::Shift;
use super::super::motion;

/// The edge a bar of chrome sits at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    /// The reading start (left in LTR, right in RTL) and end of the window.
    Start,
    End,
}

/// Where a bar drawn at opacity `alpha` sits: `CHROME_SHIFT` px toward its edge when clear, in
/// its place (`Shift::NONE`) when fully shown.
pub fn shift(alpha: f32, edge: Edge) -> Shift {
    let k = (1.0 - alpha.clamp(0.0, 1.0)) * motion::CHROME_SHIFT;
    let side = match dir::rtl() {
        true => -1.0,
        false => 1.0,
    };
    Shift::by(match edge {
        Edge::Top => Vector::new(0.0, -k),
        Edge::Bottom => Vector::new(0.0, k),
        Edge::Start => Vector::new(-k * side, 0.0),
        Edge::End => Vector::new(k * side, 0.0),
    })
}

/// `shift` (an offset toward the window's right) as a thing at the reading end of the window
/// rides it: mirrored in RTL (a panel coming in from its own edge).
pub fn from_end(shift: Shift) -> Shift {
    match dir::rtl() {
        true => Shift {
            offset: Vector::new(-shift.offset.x, shift.offset.y),
            ..shift
        },
        false => shift,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AC-ML-5 chrome: a bar is in its place when shown, and away toward its own edge by
    /// `CHROME_SHIFT` when clear; the sides follow the reading direction.
    #[test]
    fn ac_ml_5_chrome_bars_travel_toward_their_edge() {
        assert_eq!(shift(1.0, Edge::Top), Shift::NONE);
        assert_eq!(shift(0.0, Edge::Top).offset.y, -motion::CHROME_SHIFT);
        assert_eq!(shift(0.0, Edge::Bottom).offset.y, motion::CHROME_SHIFT);
        let half = shift(0.5, Edge::Bottom).offset.y;
        assert!(half > 0.0 && half < motion::CHROME_SHIFT);
        dir::set_default(false);
        assert!(shift(0.0, Edge::Start).offset.x < 0.0);
        assert!(shift(0.0, Edge::End).offset.x > 0.0);
        dir::set_default(true);
        assert!(shift(0.0, Edge::Start).offset.x > 0.0, "mirrored in RTL");
        assert!(shift(0.0, Edge::End).offset.x < 0.0);
        dir::set_default(false);
    }
}
