// SPDX-License-Identifier: GPL-3.0-or-later
//! The grid's reflow (AC-ML-4 `LIST`): when the card the grid sits in changes width (the window is
//! resized, the sidebar is toggled) the tiles glide from their places in the old layout to their
//! places in the new one instead of jumping. Only the tiles near the screen are built, so a frame
//! costs what a plain frame costs; `State::follow_reflow` starts it, the view draws it
//! (`view::library::reflow_rows`), `State::animating` keeps the clock on while it moves.
use std::rc::Rc;
use std::time::Instant;

use lucidra_kit::anim::Glide;
use lucidra_kit::motion::{self, Move, Moving};

use crate::grid::Grid;
use crate::library::Which;

/// A reflow in progress: the layout the tiles leave, the width they go to, and the glide (0 at the
/// old places, 1 at the new ones).
#[derive(Clone)]
pub struct Reflow {
    pub which: Which,
    from: Rc<Grid>,
    to_w: f32,
    k: Glide<1>,
}

impl Reflow {
    /// Starts from `from` (the layout on screen) toward the layout at width `to_w`.
    pub fn start(which: Which, from: Rc<Grid>, to_w: f32, now: Instant) -> Reflow {
        let mut k = Glide::with([0.0], Move::spring(motion::LIST_OPEN), now);
        k.set([1.0], now);
        Reflow {
            which,
            from,
            to_w,
            k,
        }
    }

    /// The width the tiles are going to.
    pub fn to_w(&self) -> f32 {
        self.to_w
    }

    /// The width changed again mid-glide: go to the new one from where the tiles are (the glide
    /// goes on, it is not restarted).
    // ponytail: the blend stays between the old layout and the newest, so a tile can step by the
    // width change times the glide's progress; blend three layouts when a drag looks jumpy.
    pub fn retarget(&mut self, to_w: f32) {
        self.to_w = to_w;
    }

    /// 0 at the old places, 1 at the new ones (a little past while the spring settles).
    pub fn k(&self, now: Instant) -> f32 {
        self.k.get(0, now)
    }

    /// The layout the tiles leave.
    pub fn from(&self) -> &Grid {
        &self.from
    }

    /// Tile `item` at `now`: `(x from the start edge, y, width, row height)` between its place in
    /// the old layout and in `to`.
    pub fn tile(&self, to: &Grid, item: u32, now: Instant) -> Option<(f32, f32, f32, f32)> {
        let (a, b) = (self.from.place(item)?, to.place(item)?);
        let k = self.k(now);
        Some((
            motion::lerp(a.0, b.0, k),
            motion::lerp(a.1, b.1, k),
            motion::lerp(a.2, b.2, k),
            motion::lerp(a.3, b.3, k),
        ))
    }

    /// Section `si`'s heading row at `now`: `(y, height)`.
    pub fn head(&self, to: &Grid, si: u32, now: Instant) -> Option<(f32, f32)> {
        let row = |g: &Grid| g.rows.get(*g.heads.get(si as usize)? as usize).copied();
        let (a, b) = (row(&self.from)?, row(to)?);
        let k = self.k(now);
        Some((motion::lerp(a.y, b.y, k), motion::lerp(a.h, b.h, k)))
    }

    /// The content's height at `now`.
    pub fn height(&self, to: &Grid, now: Instant) -> f32 {
        motion::lerp(self.from.height, to.height, self.k(now))
    }
}

impl Moving for Reflow {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}
