//! Spike C — grid layout math (no dependencies, runs headless).
//!
//! Two layouts for a library grid:
//! - **Square**: fixed cells, O(1) everything.
//! - **Justified** (Flickr/Google Photos/Immich style): items keep their aspect ratio, each row is
//!   scaled so it exactly fills the width. Greedy, single pass, O(n).
//!
//! Both answer "which items intersect the viewport [y0, y1)" by binary search over row tops,
//! O(log rows). Throwaway spike code; the real version belongs in the app's library screen.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub y: f32,
    pub h: f32,
    /// Index of the first item in this row.
    pub first: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Square { cell: f32 },
    Justified { row_h: f32 },
}

#[derive(Clone, Debug)]
pub struct Layout {
    pub mode: Mode,
    pub width: f32,
    pub gap: f32,
    pub rects: Vec<Rect>,
    pub rows: Vec<Row>,
    pub height: f32,
}

impl Layout {
    /// Lay out items given their aspect ratios (w / h, already orientation-corrected).
    pub fn new(aspects: &[f32], mode: Mode, width: f32, gap: f32) -> Self {
        let mut l = Layout {
            mode,
            width,
            gap,
            rects: Vec::new(),
            rows: Vec::new(),
            height: 0.0,
        };
        l.relayout(aspects, width);
        l
    }

    /// Recompute for a new width, reusing allocations.
    pub fn relayout(&mut self, aspects: &[f32], width: f32) {
        self.width = width;
        self.rects.clear();
        self.rows.clear();
        self.rects.reserve(aspects.len());
        match self.mode {
            Mode::Square { cell } => self.square(aspects.len(), cell),
            Mode::Justified { row_h } => self.justified(aspects, row_h),
        }
    }

    fn square(&mut self, n: usize, cell: f32) {
        let g = self.gap;
        let cols = (((self.width + g) / (cell + g)).floor() as usize).max(1);
        // Stretch cells so the columns fill the width exactly.
        let c = (self.width - g * (cols - 1) as f32) / cols as f32;
        let mut y = 0.0;
        for first in (0..n).step_by(cols) {
            self.rows.push(Row {
                y,
                h: c,
                first: first as u32,
            });
            for k in 0..cols.min(n - first) {
                self.rects.push(Rect {
                    x: k as f32 * (c + g),
                    y,
                    w: c,
                    h: c,
                });
            }
            y += c + g;
        }
        self.height = (y - g).max(0.0);
    }

    fn justified(&mut self, aspects: &[f32], row_h: f32) {
        let (w, g) = (self.width, self.gap);
        let mut y = 0.0f32;
        let mut start = 0usize;
        let mut sum = 0.0f32; // sum of aspects in the current row
        let max_h = row_h * 1.6;
        let mut i = 0usize;
        while i < aspects.len() {
            // Clamp extreme panoramas/slivers so one item cannot make a row 2 px tall.
            let a = aspects[i].clamp(0.2, 8.0);
            sum += a;
            let n = i + 1 - start;
            let natural = sum * row_h + g * (n - 1) as f32;
            if natural >= w {
                let h = ((w - g * (n - 1) as f32) / sum).min(max_h);
                self.emit_row(aspects, start, i + 1, y, h);
                y += h + g;
                start = i + 1;
                sum = 0.0;
            }
            i += 1;
        }
        if start < aspects.len() {
            // Last row: target height, left aligned, not stretched.
            self.emit_row(aspects, start, aspects.len(), y, row_h);
            y += row_h + g;
        }
        self.height = (y - g).max(0.0);
    }

    fn emit_row(&mut self, aspects: &[f32], from: usize, to: usize, y: f32, h: f32) {
        self.rows.push(Row {
            y,
            h,
            first: from as u32,
        });
        let mut x = 0.0;
        for a in &aspects[from..to] {
            let w = a.clamp(0.2, 8.0) * h;
            self.rects.push(Rect { x, y, w, h });
            x += w + self.gap;
        }
    }

    /// Items whose row intersects [y0, y1). Returns an index range into `rects`.
    pub fn visible(&self, y0: f32, y1: f32) -> std::ops::Range<usize> {
        if self.rows.is_empty() || y1 <= y0 {
            return 0..0;
        }
        // First row whose bottom is below y0.
        let a = self.rows.partition_point(|r| r.y + r.h <= y0);
        // First row whose top is at/after y1.
        let b = self.rows.partition_point(|r| r.y < y1);
        if a >= b {
            return 0..0;
        }
        let start = self.rows[a].first as usize;
        let end = self
            .rows
            .get(b)
            .map(|r| r.first as usize)
            .unwrap_or(self.rects.len());
        start..end
    }
}

/// Deterministic, realistic aspect mix for benches: phones (3:4, 9:16), cameras (3:2),
/// screenshots/video (16:9), squares, ultrawide (21:9) and super-ultrawide (32:9), panoramas.
pub fn sample_aspects(n: usize, seed: u64) -> Vec<f32> {
    let mut s = seed | 1;
    let mut next = || {
        // xorshift64*
        s ^= s >> 12;
        s ^= s << 25;
        s ^= s >> 27;
        s.wrapping_mul(0x2545F4914F6CDD1D)
    };
    let table: [(f32, u32); 9] = [
        (4.0 / 3.0, 22),
        (3.0 / 4.0, 22),
        (3.0 / 2.0, 15),
        (2.0 / 3.0, 8),
        (16.0 / 9.0, 12),
        (9.0 / 16.0, 10),
        (1.0, 6),
        (21.0 / 9.0, 3),
        (32.0 / 9.0, 2),
    ];
    let total: u32 = table.iter().map(|t| t.1).sum();
    (0..n)
        .map(|_| {
            let mut r = (next() % total as u64) as u32;
            for (a, wgt) in table {
                if r < wgt {
                    return a;
                }
                r -= wgt;
            }
            1.0
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn justified_rows_fill_width() {
        let a = sample_aspects(10_000, 7);
        let l = Layout::new(&a, Mode::Justified { row_h: 200.0 }, 1920.0, 4.0);
        assert_eq!(l.rects.len(), a.len());
        for (ri, r) in l.rows.iter().enumerate().take(l.rows.len() - 1) {
            let end = l.rows[ri + 1].first as usize;
            let last = l.rects[end - 1];
            // Rows hit the right edge unless capped by max height (very wide single items).
            if r.h < 200.0 * 1.6 - 0.01 {
                assert!(
                    (last.x + last.w - 1920.0).abs() < 0.5,
                    "row {ri} ends at {}",
                    last.x + last.w
                );
            }
        }
    }

    #[test]
    fn visible_matches_brute_force() {
        let a = sample_aspects(5_000, 3);
        for mode in [
            Mode::Justified { row_h: 180.0 },
            Mode::Square { cell: 160.0 },
        ] {
            let l = Layout::new(&a, mode, 1600.0, 4.0);
            for k in 0..200 {
                let y0 = (k as f32) * l.height / 200.0;
                let y1 = y0 + 900.0;
                let r = l.visible(y0, y1);
                let brute: Vec<usize> = (0..l.rects.len())
                    .filter(|&i| l.rects[i].y < y1 && l.rects[i].y + l.rects[i].h > y0)
                    .collect();
                assert_eq!(brute.first().copied(), (!r.is_empty()).then_some(r.start));
                assert_eq!(
                    brute.last().map(|i| i + 1),
                    (!r.is_empty()).then_some(r.end)
                );
            }
        }
    }
}
