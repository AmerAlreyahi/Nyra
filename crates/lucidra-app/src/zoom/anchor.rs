// SPDX-License-Identifier: GPL-3.0-or-later
//! What stays put across a zoom step (docs/specs/timeline-zoom.md AC-TZ-3): the photo under the
//! pointer (with the keys: the top-left visible one), as a place in the full day order, so it can
//! be found again in a layout of another level. A month or a year that is clicked is anchored by
//! its heading.
use crate::grid::Grid;
use crate::library::Ordered;

/// A spot of the grid that a zoom step keeps where it is on screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    /// Position in the full day order.
    pub pos: u32,
    /// How far down its tile the spot is (0 to 1).
    pub frac: f32,
    /// Its distance from the top of the viewport, kept across the step.
    pub from_top: f32,
    /// Aim at the heading of the section that holds `pos` (a click on a month or a year) rather
    /// than the tile.
    pub heading: bool,
}

impl Anchor {
    /// The tile at `(x, y)` of the grid in a viewport scrolled to `scroll`, `y` below its top;
    /// `x` counts from the start edge.
    pub fn at_point(grid: &Grid, ord: &Ordered, x: f32, y: f32, scroll: f32) -> Option<Anchor> {
        let (k, frac) = grid.item_at(x, scroll + y)?;
        Some(Anchor {
            pos: ord.pos_of(k),
            frac,
            from_top: y,
            heading: false,
        })
    }

    /// The top-left tile of a viewport scrolled to `scroll` (the keys have no pointer).
    pub fn top_left(grid: &Grid, ord: &Ordered, scroll: f32) -> Option<Anchor> {
        let (k, _) = grid.item_at(0.0, scroll)?;
        let top = grid.place(k).map_or(scroll, |p| p.1);
        Some(Anchor {
            pos: ord.pos_of(k),
            frac: 0.0,
            from_top: top - scroll,
            heading: false,
        })
    }

    /// Section `group`'s heading (a click on a month or a year): the new level scrolls to it.
    pub fn of_group(ord: &Ordered, group: u32) -> Option<Anchor> {
        let pos = ord
            .starts
            .get(group as usize)
            .copied()
            .or_else(|| ord.sections.get(group as usize).map(|s| s.start))?;
        Some(Anchor {
            pos,
            frac: 0.0,
            from_top: 0.0,
            heading: true,
        })
    }

    /// Where the spot is in `grid` (of another level): its absolute y. A year card shows covers
    /// only, so a spot it does not show is found at its section's heading.
    pub fn place(&self, grid: &Grid, ord: &Ordered) -> Option<f32> {
        if !self.heading
            && let Some(k) = ord.index_of(self.pos)
            && let Some((_, y, _, h)) = grid.place(k)
        {
            return Some(y + self.frac * h);
        }
        grid.section_y(ord.group_of_pos(self.pos)?)
    }

    /// The scroll offset that puts the spot in `grid` where it was in the viewport, kept inside
    /// the content (`room`: the viewport's height less what the content adds under its end).
    pub fn scroll_in(&self, grid: &Grid, ord: &Ordered, viewport: f32, bottom: f32) -> Option<f32> {
        let target = self.place(grid, ord)? - self.from_top;
        let max = (grid.height + bottom - viewport).max(0.0);
        Some(target.clamp(0.0, max))
    }
}
