// SPDX-License-Identifier: GPL-3.0-or-later
//! The library grid's layout (docs/specs/library-1.md AC-LIB-10, AC-LIB-11; spike C's math,
//! `spikes/grid/RESULTS.md`): day sections, each a heading row then its tiles, **justified**
//! (items keep their aspect, each row scaled to fill the width; a section's last row keeps the
//! target height, not stretched, except at the small zoom levels, AC-TZ-9) or **square** (fixed columns stretched to the width). O(n) for
//! 100k items (spike: 0.25–0.58 ms); the visible rows are a binary search. The view builds only
//! those rows (virtualised); the rest of the height is empty space.
use std::ops::Range;

use lucidra_core::settings::GridLayout;

/// A row's place and what it holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Row {
    pub y: f32,
    pub h: f32,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A section's heading (the section's index).
    Header(u32),
    /// Tiles `items` (indexes into the order) with their widths at `widths` (same range).
    Tiles { items: (u32, u32) },
}

/// A run of the order under one heading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub start: u32,
    pub len: u32,
}

/// Sizes the layout uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub mode: GridLayout,
    /// Justified: the target row height; square: the least cell side.
    pub target: f32,
    pub gap: f32,
    /// A heading row's height (0: no headings).
    pub header: f32,
    /// Below a tile: its name's line (Folders), 0 for none.
    pub label: f32,
    /// Square mode: a cell's width over its height (1: square).
    pub cell: f32,
    /// Justified: a section's short last row is stretched to fill the width, when that keeps its
    /// height within [`FILL_LAST`] times the target (the Small and Tiny zoom levels, AC-TZ-9).
    pub fill_last: bool,
}

/// A computed layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Grid {
    pub rows: Vec<Row>,
    /// Per item of the order: its tile's width (height: its row's, less the label).
    pub widths: Vec<f32>,
    pub height: f32,
    pub width: f32,
    /// Per section: the index of its heading row (the year rail's lookups, O(1)).
    pub heads: Vec<u32>,
    /// The indexes (into `rows`) of the tile rows, in order (a tile's row is a binary search).
    tile_rows: Vec<u32>,
    /// The gap between tiles of a row.
    gap: f32,
}

/// The most a justified row may grow past its target (a row of few items).
const MAX_GROW: f32 = 1.6;

/// The most a section's last row may grow to fill the width, times the target height (AC-TZ-9).
pub const FILL_LAST: f32 = 1.5;

impl Grid {
    /// Lays out `n` items (`aspect(i)`: width over height of item `i` of the order) in `sections`
    /// (empty: one section without a heading) at `width`.
    pub fn build(
        n: usize,
        aspect: impl Fn(usize) -> f32,
        sections: &[Section],
        width: f32,
        m: Metrics,
    ) -> Grid {
        let width = width.max(1.0);
        let mut g = Grid {
            rows: Vec::new(),
            widths: vec![0.0; n],
            height: 0.0,
            width,
            heads: Vec::new(),
            tile_rows: Vec::new(),
            gap: m.gap,
        };
        let whole = [Section {
            start: 0,
            len: n as u32,
        }];
        let (sections, headed) = match sections.is_empty() {
            true => (&whole[..], false),
            false => (sections, m.header > 0.0),
        };
        let mut y = 0.0f32;
        for (si, s) in sections.iter().enumerate() {
            if headed {
                g.heads.push(g.rows.len() as u32);
                g.rows.push(Row {
                    y,
                    h: m.header,
                    kind: Kind::Header(si as u32),
                });
                y += m.header;
            }
            let range = s.start as usize..(s.start + s.len).min(n as u32) as usize;
            y = match m.mode {
                GridLayout::Justified => g.justified(range, &aspect, y, m),
                GridLayout::Square => g.square(range, y, m),
            };
        }
        g.height = y.max(0.0);
        g
    }

    fn justified(
        &mut self,
        items: Range<usize>,
        aspect: &impl Fn(usize) -> f32,
        mut y: f32,
        m: Metrics,
    ) -> f32 {
        let (w, gap) = (self.width, m.gap);
        let mut start = items.start;
        let mut sum = 0.0f32;
        for i in items.clone() {
            sum += aspect(i).clamp(0.2, 8.0);
            let k = (i + 1 - start) as f32;
            if sum * m.target + gap * (k - 1.0) >= w {
                let h = ((w - gap * (k - 1.0)) / sum).min(m.target * MAX_GROW);
                self.emit(start..i + 1, aspect, y, h, m);
                y += h + m.label + gap;
                start = i + 1;
                sum = 0.0;
            }
        }
        if start < items.end {
            // the short last row: the target height, or (AC-TZ-9) the height that makes it span
            // the width when that is no more than FILL_LAST x the target
            let h = match m.fill_last {
                true => {
                    let sum: f32 = (start..items.end).map(|i| aspect(i).clamp(0.2, 8.0)).sum();
                    let k = (items.end - start) as f32;
                    let fill = (w - gap * (k - 1.0)) / sum;
                    if fill <= m.target * FILL_LAST {
                        fill.max(m.target)
                    } else {
                        m.target
                    }
                }
                false => m.target,
            };
            self.emit(start..items.end, aspect, y, h, m);
            y += h + m.label + gap;
        }
        y
    }

    fn emit(
        &mut self,
        items: Range<usize>,
        aspect: &impl Fn(usize) -> f32,
        y: f32,
        h: f32,
        m: Metrics,
    ) {
        for i in items.clone() {
            self.widths[i] = (aspect(i).clamp(0.2, 8.0) * h).floor().max(1.0);
        }
        self.tile_rows.push(self.rows.len() as u32);
        self.rows.push(Row {
            y,
            h: h + m.label,
            kind: Kind::Tiles {
                items: (items.start as u32, items.end as u32),
            },
        });
    }

    fn square(&mut self, items: Range<usize>, mut y: f32, m: Metrics) -> f32 {
        let (w, gap) = (self.width, m.gap);
        let cols = (((w + gap) / (m.target + gap)).floor() as usize).max(1);
        let cell = ((w - gap * (cols - 1) as f32) / cols as f32)
            .floor()
            .max(1.0);
        let cell_h = (cell / m.cell.max(0.1)).floor().max(1.0);
        let mut first = items.start;
        while first < items.end {
            let last = (first + cols).min(items.end);
            self.widths[first..last].fill(cell);
            self.tile_rows.push(self.rows.len() as u32);
            self.rows.push(Row {
                y,
                h: cell_h + m.label,
                kind: Kind::Tiles {
                    items: (first as u32, last as u32),
                },
            });
            y += cell_h + m.label + gap;
            first = last;
        }
        y
    }

    /// The rows that intersect `[y0, y1)` (indexes into `rows`).
    pub fn visible(&self, y0: f32, y1: f32) -> Range<usize> {
        if self.rows.is_empty() || y1 <= y0 {
            return 0..0;
        }
        let a = self.rows.partition_point(|r| r.y + r.h <= y0);
        let b = self.rows.partition_point(|r| r.y < y1);
        a..b.max(a)
    }

    /// The items of the rows that intersect `[y0, y1)`.
    pub fn items_in(&self, y0: f32, y1: f32) -> Range<usize> {
        let rows = self.visible(y0, y1);
        let tiles = |r: &Row| match r.kind {
            Kind::Tiles { items } => Some(items),
            Kind::Header(_) => None,
        };
        let first = self.rows[rows.clone()].iter().find_map(tiles);
        let last = self.rows[rows].iter().rev().find_map(tiles);
        match (first, last) {
            (Some(a), Some(b)) => a.0 as usize..b.1 as usize,
            _ => 0..0,
        }
    }

    /// Where item `k` of the order sits: `(x from the start edge, y, width, row height)`, `None`
    /// past the last tile. O(log rows + a row's tiles).
    pub fn place(&self, k: u32) -> Option<(f32, f32, f32, f32)> {
        let at = self
            .tile_rows
            .partition_point(|&i| match self.rows[i as usize].kind {
                Kind::Tiles { items } => items.1 <= k,
                Kind::Header(_) => false,
            });
        let row = self.rows[*self.tile_rows.get(at)? as usize];
        let Kind::Tiles { items } = row.kind else {
            return None;
        };
        // (an item no row holds: a year card lays out a few covers of its items)
        if k < items.0 {
            return None;
        }
        let before = &self.widths[items.0 as usize..k as usize];
        let x = before.iter().sum::<f32>() + self.gap * before.len() as f32;
        Some((x, row.y, self.widths[k as usize], row.h))
    }

    /// The tile at `(x, y)` (`x` from the start edge): its index and how far down it `y` is
    /// (0 to 1). A heading, a gap or the margins give the nearest tile below, past the end the
    /// last one; `None` for a grid without tiles. O(log rows + a row's tiles).
    pub fn item_at(&self, x: f32, y: f32) -> Option<(u32, f32)> {
        let i = self.rows.partition_point(|r| r.y + r.h <= y);
        let first = i.min(self.rows.len().checked_sub(1)?);
        let (at, row) = self.rows[first..]
            .iter()
            .enumerate()
            .find(|(_, r)| matches!(r.kind, Kind::Tiles { .. }))
            .map(|(n, r)| (first + n, *r))
            .or_else(|| {
                // (past the last row: the last tile row)
                let r = self
                    .rows
                    .iter()
                    .rposition(|r| matches!(r.kind, Kind::Tiles { .. }))?;
                Some((r, self.rows[r]))
            })?;
        let Kind::Tiles { items } = row.kind else {
            return None;
        };
        let frac = match at == i && row.h > 0.0 {
            true => ((y - row.y) / row.h).clamp(0.0, 1.0),
            false => 0.0,
        };
        let mut edge = 0.0;
        for k in items.0..items.1 {
            edge += self.widths[k as usize] + self.gap;
            if x < edge {
                return Some((k, frac));
            }
        }
        Some((items.1 - 1, frac))
    }

    /// The top of section `s`'s heading (or its first row).
    pub fn section_y(&self, s: u32) -> Option<f32> {
        let row = *self.heads.get(s as usize)?;
        self.rows.get(row as usize).map(|r| r.y)
    }
}

#[cfg(test)]
#[path = "grid_fill_tests.rs"]
mod fill_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const J: Metrics = Metrics {
        mode: GridLayout::Justified,
        target: 168.0,
        gap: 6.0,
        header: 44.0,
        label: 0.0,
        cell: 1.0,
        fill_last: false,
    };

    fn aspects(n: usize) -> Vec<f32> {
        let mix = [1.5, 0.75, 1.0, 1.777, 0.5625, 2.33, 3.55];
        (0..n).map(|i| mix[i * 7 % mix.len()]).collect()
    }

    /// AC-ML-4 (LIST): a tile's place is where its row puts it (the grid's reflow glides between
    /// two layouts by tile): x after the tiles before it and the gaps, the row's y and height.
    #[test]
    fn ac_ml_4_a_tiles_place_is_where_its_row_puts_it() {
        let a = aspects(60);
        let g = Grid::build(60, |i| a[i], &[Section { start: 0, len: 60 }], 700.0, J);
        for r in &g.rows {
            if let Kind::Tiles { items } = r.kind {
                let mut x = 0.0;
                for k in items.0..items.1 {
                    let (px, py, pw, ph) = g.place(k).unwrap();
                    assert_eq!((px, py, pw, ph), (x, r.y, g.widths[k as usize], r.h), "{k}");
                    x += pw + J.gap;
                }
            }
        }
        assert_eq!(g.place(60), None);
    }

    #[test]
    fn ac_lib_10_justified_rows_fill_the_width_and_the_last_keeps_its_height() {
        let a = aspects(200);
        let g = Grid::build(200, |i| a[i], &[Section { start: 0, len: 200 }], 1100.0, J);
        let tiles: Vec<_> = g
            .rows
            .iter()
            .filter_map(|r| match r.kind {
                Kind::Tiles { items } => Some((r, items)),
                _ => None,
            })
            .collect();
        assert_eq!(g.rows[0].kind, Kind::Header(0));
        for (r, (a0, b0)) in &tiles[..tiles.len() - 1] {
            let used: f32 = g.widths[*a0 as usize..*b0 as usize].iter().sum::<f32>()
                + J.gap * (b0 - a0 - 1) as f32;
            assert!(
                (used - 1100.0).abs() <= (b0 - a0) as f32 + 0.5,
                "row fills: {used}"
            );
            assert!(r.h <= 168.0 * MAX_GROW + 0.01);
        }
        // the last row: full (it filled exactly) or at the target height, never stretched past
        let (last, (a0, b0)) = tiles.last().unwrap();
        let used: f32 =
            g.widths[*a0 as usize..*b0 as usize].iter().sum::<f32>() + J.gap * (b0 - a0 - 1) as f32;
        assert!(last.h == 168.0 || (used - 1100.0).abs() <= (b0 - a0) as f32 + 0.5);
        let a = aspects(7);
        let g = Grid::build(7, |i| a[i] * 0.1, &[], 1100.0, J);
        assert_eq!(
            g.rows.last().unwrap().h,
            168.0,
            "a short last row keeps the target"
        );
        // every item has a tile
        assert!(g.widths.iter().all(|w| *w >= 1.0));
    }

    #[test]
    fn ac_lib_10_sections_get_a_heading_each_and_square_cells_are_equal() {
        let sec = [Section { start: 0, len: 3 }, Section { start: 3, len: 10 }];
        let m = Metrics {
            mode: GridLayout::Square,
            ..J
        };
        let g = Grid::build(13, |_| 1.5, &sec, 700.0, m);
        let heads: Vec<_> = g
            .rows
            .iter()
            .filter(|r| matches!(r.kind, Kind::Header(_)))
            .collect();
        assert_eq!(heads.len(), 2);
        assert_eq!(g.section_y(1), Some(heads[1].y));
        let cell = g.widths[0];
        assert!(g.widths.iter().all(|w| *w == cell));
        assert!(cell >= 168.0);
    }

    #[test]
    fn ac_lib_10_100k_items_lay_out_in_well_under_a_frame_and_the_query_matches() {
        let a = aspects(100_000);
        let mut sections = Vec::new();
        let mut s = 0;
        while s < 100_000 {
            let len = (s % 13 + 1).min(100_000 - s);
            sections.push(Section {
                start: s as u32,
                len: len as u32,
            });
            s += len;
        }
        let t = std::time::Instant::now();
        let g = Grid::build(100_000, |i| a[i], &sections, 1600.0, J);
        let took = t.elapsed();
        // (debug build, shared CI runner: generous; release numbers in docs/perf.md)
        assert!(took.as_millis() < 500, "layout took {took:?}");
        for y in [0.0, g.height / 3.0, g.height - 900.0] {
            let rows = g.visible(y, y + 900.0);
            let brute: Vec<usize> = (0..g.rows.len())
                .filter(|&i| g.rows[i].y < y + 900.0 && g.rows[i].y + g.rows[i].h > y)
                .collect();
            assert_eq!(rows.clone().collect::<Vec<_>>(), brute);
        }
        assert_eq!(g.visible(10.0, 10.0), 0..0);
    }
}
