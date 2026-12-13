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
use crate::library::{Ordered, Which};

/// A reflow in progress: the layout the tiles leave, the width they go to, and the glide (0 at the
/// old places, 1 at the new ones).
#[derive(Clone)]
pub struct Reflow {
    pub which: Which,
    from: Rc<Grid>,
    to_w: f32,
    k: Glide<1>,
    /// A zoom step (`zoom::update`): how far the scroll offset moved, new less old. The tiles
    /// glide from where they were drawn to where they are, the content riding the offset's move.
    shift: f32,
    /// The sections changed too (day to month): their headings do not glide, they come at the end.
    regrouped: bool,
    /// The sections of the layout the tiles leave, when a zoom step cut them differently (a tile is
    /// then found in both layouts by its place in the full day order).
    from_ord: Option<Rc<Ordered>>,
    /// A zoom step made while another still glided: the tiles leave from where that one had
    /// drawn them, not from the layout it was heading to.
    frozen: Option<Rc<Frozen>>,
}

/// An interrupted glide, as it stood at `at`.
#[derive(Clone)]
struct Frozen {
    reflow: Reflow,
    /// The sections of the layout it was heading to (this reflow's `from`).
    ord: Rc<Ordered>,
    at: Instant,
    /// How many glides are chained behind this one.
    depth: u8,
}

/// Interrupted glides kept behind the newest one.
const CHAIN: u8 = 3;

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
            shift: 0.0,
            regrouped: false,
            from_ord: None,
            frozen: None,
        }
    }

    /// This reflow starts while `prev` still glides: from where `prev` had drawn its tiles at
    /// `at`. `ord` are the sections of the layout `prev` was heading to (this one's `from`).
    // ponytail: the chain is cut after `CHAIN` interrupted glides (the oldest then starts from
    // its layout); the rows built for the screen are still those of the two layouts, so a tile
    // drawn far from both is not built for a frame; widen `reflow_rows` if that is ever seen.
    pub fn after(mut self, mut prev: Reflow, ord: Rc<Ordered>, at: Instant) -> Reflow {
        let depth = prev.frozen.as_ref().map_or(0, |f| f.depth + 1);
        if depth >= CHAIN {
            prev.frozen = None;
        }
        self.frozen = Some(Rc::new(Frozen {
            reflow: prev,
            ord,
            at,
            depth: depth.min(CHAIN),
        }));
        self
    }

    /// Where old-layout tile `k` was drawn when this reflow began: `(x from the start edge, y,
    /// width, row height)` in the old content's frame.
    pub fn from_place(&self, k: u32) -> Option<(f32, f32, f32, f32)> {
        match &self.frozen {
            Some(f) => {
                let (x, y, w, h) = f.reflow.tile(&self.from, &f.ord, k, f.at)?;
                Some((x, y + f.reflow.lag(f.at), w, h))
            }
            None => self.from.place(k),
        }
    }

    /// This reflow is a zoom step that moved the scroll offset by `shift` (new less old) and cut
    /// the sections anew when `regrouped`.
    pub fn zoomed(mut self, shift: f32, from_ord: Rc<Ordered>, regrouped: bool) -> Reflow {
        self.shift = shift;
        self.regrouped = regrouped;
        self.from_ord = Some(from_ord);
        self
    }

    /// Where item `k` of the new layout (sections `to_ord`) is in the old one.
    pub fn old_of(&self, to_ord: &Ordered, k: u32) -> Option<u32> {
        match &self.from_ord {
            Some(f) => f.index_of(to_ord.pos_of(k)),
            None => Some(k),
        }
    }

    /// Where item `k` of the old layout is in the new one (sections `to_ord`).
    pub fn new_of(&self, to_ord: &Ordered, k: u32) -> Option<u32> {
        match &self.from_ord {
            Some(f) => to_ord.index_of(f.pos_of(k)),
            None => Some(k),
        }
    }

    /// The old layout's sections, if a zoom step changed them.
    pub fn from_ord(&self) -> Option<&Ordered> {
        self.from_ord.as_deref()
    }

    /// Whether this reflow is a zoom step (its headings wait for the end).
    pub fn is_zoom(&self) -> bool {
        self.shift != 0.0 || self.regrouped
    }

    /// The old layout's scroll offset when the new one is at `y`.
    pub fn from_y(&self, y: f32) -> f32 {
        (y - self.shift).max(0.0)
    }

    /// How far a tile is still to ride at `now` (a zoom step: the offset moved at once, the tiles
    /// catch up).
    pub fn lag(&self, now: Instant) -> f32 {
        (1.0 - self.k(now)) * self.shift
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

    /// Tile `k` of the new layout (sections `to_ord`) at `now`: `(x from the start edge, y, width,
    /// row height)` between its place in the old layout and in `to`.
    pub fn tile(
        &self,
        to: &Grid,
        to_ord: &Ordered,
        k: u32,
        now: Instant,
    ) -> Option<(f32, f32, f32, f32)> {
        let (a, b) = (self.from_place(self.old_of(to_ord, k)?)?, to.place(k)?);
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
        if self.regrouped {
            return None;
        }
        let row = |g: &Grid| g.rows.get(*g.heads.get(si as usize)? as usize).copied();
        let (a, b) = (row(&self.from)?, row(to)?);
        let k = self.k(now);
        Some((motion::lerp(a.y, b.y, k), motion::lerp(a.h, b.h, k)))
    }

    /// The content's height at `now`.
    pub fn height(&self, to: &Grid, now: Instant) -> f32 {
        match self.is_zoom() {
            // (the offset is already at its new place: the content stays tall enough for it)
            true => self.from.height.max(to.height),
            false => motion::lerp(self.from.height, to.height, self.k(now)),
        }
    }
}

impl Moving for Reflow {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now)
    }
}
