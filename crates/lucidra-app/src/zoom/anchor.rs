// SPDX-License-Identifier: GPL-3.0-or-later
//! What stays put across a zoom step (docs/specs/timeline-zoom.md AC-TZ-3): the photo under the
//! pointer (with the keys: the top-left visible one), as a place in the full day order, so it can
//! be found again in a layout of another level. A month or a year that is clicked is anchored by
//! its heading.
use crate::grid::Grid;
use crate::library::Ordered;

/// A step from a row's middle that lands in the next row (a gap or a heading in between only
/// makes `item_at` pick the tile below, which is no worse).
const ROW_PROBE: f32 = 8.0;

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
    /// The pointer's distance from the start edge of the grid, when there is a pointer: the
    /// new level keeps the spot within one tile of it sideways, too.
    pub x: Option<f32>,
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
            x: Some(x),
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
            x: None,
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
            x: None,
        })
    }

    /// Where the spot is in `grid` (of another level): its absolute y. A year card shows covers
    /// only, so a spot it does not show is found at its section's heading.
    pub fn place(&self, grid: &Grid, ord: &Ordered) -> Option<f32> {
        if !self.heading
            && let Some(k) = ord.index_of(self.pos)
            && let Some((x, y, w, h)) = grid.place(k)
        {
            // sideways: the tile may land far from the pointer in the new rows (a row of 14
            // tiles against a row of 2). Then the tile under the pointer in the row above, the
            // same row or the row below, whichever is nearest to it in the day order, takes its
            // place: the picture under the pointer is a neighbour, in the same stretch of days.
            if let Some(px) = self.x
                && (x + w / 2.0 - px).abs() > w
            {
                let near = [-(h + ROW_PROBE), 0.0, h + ROW_PROBE]
                    .into_iter()
                    .filter_map(|d| grid.item_at(px, y + h / 2.0 + d))
                    .map(|(n, _)| n)
                    .min_by_key(|&n| ord.pos_of(n).abs_diff(self.pos));
                if let Some((_, ny, _, nh)) = near.and_then(|n| grid.place(n)) {
                    return Some(ny + self.frac * nh);
                }
            }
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
