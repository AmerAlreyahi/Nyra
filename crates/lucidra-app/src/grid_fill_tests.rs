// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-9: at the Small and Tiny levels a day's short last row fills the width edge to edge when
//! that keeps its tiles within 1.5x of the target height; otherwise it stays as the usual
//! justified rule leaves it (the target height, ending early).
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;

use crate::grid::{Grid, Kind, Metrics, Section};
use crate::zoom::shape::Shape;

const W: f32 = 958.0;

/// Small's metrics (112 px rows, 4 px gap).
fn small() -> Metrics {
    Shape {
        mode: GridLayout::Justified,
        zoom: Zoom::Small,
    }
    .metrics()
}

/// One section of `aspects`; the last tile row's height and the width its tiles and gaps use.
fn last_row(aspects: &[f32], m: Metrics) -> (f32, f32) {
    let n = aspects.len();
    let g = Grid::build(
        n,
        |i| aspects[i],
        &[Section {
            start: 0,
            len: n as u32,
        }],
        W,
        m,
    );
    let row = g.rows.last().unwrap();
    let Kind::Tiles { items: (a, b) } = row.kind else {
        panic!("a tile row last")
    };
    let used: f32 =
        g.widths[a as usize..b as usize].iter().sum::<f32>() + m.gap * (b - a - 1) as f32;
    (row.h, used)
}

/// AC-TZ-9: five 3:2 tiles are a short row (they would end at 856 of 958 px): stretched to the
/// width, a little taller than the target and well within 1.5x.
#[test]
fn ac_tz_9_a_short_last_row_fills_the_width_when_it_stays_within_one_and_a_half_times() {
    let m = small();
    let (h, used) = last_row(&[1.5; 5], m);
    assert!((used - W).abs() <= 5.0, "edge to edge: {used} of {W}");
    assert!(
        h > m.target && h <= m.target * 1.5,
        "{h} for a {} target",
        m.target
    );
}

/// AC-TZ-9: the same, right at the limit: 1.5x stretches, a hair past it does not.
#[test]
fn ac_tz_9_the_limit_is_one_and_a_half_times_the_target() {
    let m = small();
    let limit = m.target * 1.5;
    // three tiles whose stretch is a little under / over the limit: h = (958 - 2 * 4) / sum
    let under = (W - 2.0 * m.gap) / (limit - 1.0) / 3.0;
    let over = (W - 2.0 * m.gap) / (limit + 1.0) / 3.0;
    let (h, used) = last_row(&[under; 3], m);
    assert!(h <= limit && (used - W).abs() <= 3.0, "{h} {used}");
    let (h, used) = last_row(&[over; 3], m);
    assert_eq!(h, m.target, "past the limit it keeps the target");
    assert!(used < W - 50.0, "and ends early: {used}");
}

/// AC-TZ-9: a day of one or two photos stays a short row at the target height.
#[test]
fn ac_tz_9_a_row_that_would_grow_too_much_stays_as_it_is() {
    let m = small();
    for aspects in [&[1.5][..], &[1.0, 1.5][..], &[0.75, 1.0, 1.0][..]] {
        let (h, used) = last_row(aspects, m);
        assert_eq!(h, m.target, "{aspects:?}");
        assert!(used < W - 100.0, "{aspects:?} {used}");
    }
}

/// AC-TZ-9: Small and Tiny do it; Medium and Large (and Square) do not.
#[test]
fn ac_tz_9_only_small_and_tiny_fill_their_last_row() {
    let of = |zoom, mode| Shape { mode, zoom }.metrics();
    assert!(of(Zoom::Small, GridLayout::Justified).fill_last);
    assert!(of(Zoom::Tiny, GridLayout::Justified).fill_last);
    for zoom in [Zoom::Large, Zoom::Medium, Zoom::Months, Zoom::Years] {
        assert!(!of(zoom, GridLayout::Justified).fill_last, "{zoom:?}");
    }
    // Medium keeps the target for the same short row
    let (h, _) = last_row(&[1.5; 7], of(Zoom::Medium, GridLayout::Justified));
    assert_eq!(h, 168.0);
    // Square cells stay equal squares: the rows are exactly those of the same metrics without the
    // flag (nothing stretched, the last row ends early as before)
    let sq = of(Zoom::Small, GridLayout::Square);
    let section = [Section { start: 0, len: 10 }];
    let fill = Grid::build(10, |_| 1.0, &section, W, sq);
    let plain = Grid::build(
        10,
        |_| 1.0,
        &section,
        W,
        Metrics {
            fill_last: false,
            ..sq
        },
    );
    assert_eq!(fill, plain);
    let (h, used) = last_row(&[1.0; 3], sq);
    assert!(
        used < W - 100.0 && h == plain.rows.last().unwrap().h,
        "{h} {used}"
    );
}

/// AC-TZ-9: a day of many photos: every full row fills as before, and only the last one changes
/// (every item still has a tile; no tile past the width).
#[test]
fn ac_tz_9_every_tile_is_still_placed_and_no_row_passes_the_width() {
    let m = small();
    let a: Vec<f32> = (0..53).map(|i| [1.5, 0.75, 1.0, 1.777][i % 4]).collect();
    let g = Grid::build(53, |i| a[i], &[Section { start: 0, len: 53 }], W, m);
    assert!(g.widths.iter().all(|w| *w >= 1.0));
    for r in &g.rows {
        if let Kind::Tiles { items: (x, y) } = r.kind {
            let used: f32 =
                g.widths[x as usize..y as usize].iter().sum::<f32>() + m.gap * (y - x - 1) as f32;
            assert!(used <= W + 1.0, "{used}");
        }
    }
}
