// SPDX-License-Identifier: GPL-3.0-or-later
//! The rectangle dragged over a grid's empty space (AC-SEL-2). It lives in content coordinates
//! (scroll offset + pointer), and what it touches is found with the grid's maths (`Grid::visible`
//! for the rows, then a row's widths), never from the built widgets, so it reaches rows that were
//! never built. Near the top or bottom edge the grid scrolls while it is held.
use std::collections::HashSet;
use std::time::Instant;

use iced::Point;

use super::state::Key;
use crate::grid::{Grid, Kind};

/// Within this many px of the grid's top or bottom edge the grid scrolls.
pub const EDGE: f32 = 40.0;
/// The scroll speed at the very edge (px per second).
pub const SPEED: f32 = 900.0;

/// A rectangle being dragged.
#[derive(Debug, Clone)]
pub struct Sweeping {
    /// Where the press was: x from the start edge, y from the content's top.
    pub from: Point,
    /// The pointer now, in the same coordinates.
    pub to: Point,
    /// What was selected before (a Ctrl drag adds to it; a plain one starts from nothing).
    pub(super) base: HashSet<Key>,
    /// What the rectangle holds now (on top of `base`; `None` before its first frame): a frame changes the selection by the
    /// difference to this, not by copying `base` (100k items on every mouse move).
    pub(super) swept: Option<HashSet<Key>>,
    /// The pointer in the area's own coordinates (the auto-scroll's input), and the area's height.
    pub(super) view: Point,
    pub(super) height: f32,
    /// The last frame, for the scroll's speed.
    pub(super) last: Option<Instant>,
}

impl Sweeping {
    pub(super) fn new(from: Point, view: Point, base: HashSet<Key>, height: f32) -> Sweeping {
        Sweeping {
            from,
            to: from,
            base,
            swept: None,
            view,
            height,
            last: None,
        }
    }
}

/// The order indexes of the tiles `a`..`b` (two corners, content coordinates) touch.
pub fn touched(grid: &Grid, a: Point, b: Point) -> Vec<u32> {
    let (x0, x1) = (a.x.min(b.x), a.x.max(b.x));
    let (y0, y1) = (a.y.min(b.y), a.y.max(b.y));
    let mut out = Vec::new();
    for i in grid.visible(y0, y1.max(y0 + 0.01)) {
        let row = grid.rows[i];
        let Kind::Tiles { items } = row.kind else {
            continue;
        };
        if row.y >= y1 || row.y + row.h <= y0 {
            continue;
        }
        let Some((mut x, ..)) = grid.place(items.0) else {
            continue;
        };
        for k in items.0..items.1 {
            let w = grid.widths[k as usize];
            if x < x1 && x + w > x0 {
                out.push(k);
            }
            x += w + grid.gap();
            if x >= x1 {
                break;
            }
        }
    }
    out
}

/// How fast and which way the grid scrolls for a pointer `y` px from the area's top in an area
/// `height` tall (px per second, negative up; 0 away from the edges).
pub fn scroll_speed(y: f32, height: f32) -> f32 {
    let near = |d: f32| (1.0 - d / EDGE).clamp(0.0, 1.0);
    match y {
        y if y < EDGE => -SPEED * near(y.max(0.0)),
        y if y > height - EDGE => SPEED * near((height - y).max(0.0)),
        _ => 0.0,
    }
}
