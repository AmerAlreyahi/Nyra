// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/music-views.md AC-MV-2, AC-MV-6: the tile grid and what is built and asked.
use super::*;

/// AC-MV-2: a bigger size means fewer, bigger tiles; the tiles fill the row.
#[test]
fn ac_mv_2_sizes_change_the_columns_and_fill_the_row() {
    let w = 1000.0;
    let (l, t) = (Geo::of(w, Zoom::Large), Geo::of(w, Zoom::Tiny));
    assert!(l.cols < t.cols && l.tile > t.tile);
    for g in [l, t] {
        let used = g.cols as f32 * g.tile + (g.cols - 1) as f32 * GAP;
        assert!((used - w).abs() < 0.01, "{used} fills {w}");
        assert!(g.tile >= least(Zoom::Tiny));
    }
}

/// AC-MV-2: a narrow window still has one column.
#[test]
fn ac_mv_2_a_narrow_window_has_one_column() {
    let g = Geo::of(10.0, Zoom::Large);
    assert_eq!(g.cols, 1);
    assert_eq!(g.rows(0), 0);
    assert_eq!(g.rows(5), 5);
}

/// AC-MV-6: 10,000 albums: only the rows on screen and a screen around them are built.
#[test]
fn ac_mv_6_only_the_visible_rows_are_built() {
    let plan = Plan {
        geo: Geo::of(1000.0, Zoom::Medium),
        shelves: 2,
    };
    let n = 10_000;
    let mid = plan.grid_top() + 500.0 * plan.geo.pitch();
    let w = plan.grid(mid, 800.0, n);
    let built = plan.geo.tiles(w.built.clone(), n).len();
    assert!(built < 100, "{built} tiles built of {n}");
    assert!(w.seen.start >= w.built.start && w.seen.end <= w.built.end);
    assert!(!plan.shelves_seen(mid, 800.0), "the shelves are far above");
    // at the top: the shelves and the grid's first rows
    let top = plan.grid(0.0, 800.0, n);
    assert_eq!(top.built.start, 0);
    assert!(plan.shelves_seen(0.0, 800.0));
}

/// AC-MV-6: no album, no row.
#[test]
fn ac_mv_6_an_empty_grid_has_no_rows() {
    let plan = Plan {
        geo: Geo::of(800.0, Zoom::Small),
        shelves: 0,
    };
    let w = plan.grid(0.0, 600.0, 0);
    assert!(w.built.is_empty() && w.seen.is_empty());
    assert_eq!(plan.geo.tiles(w.built, 0), 0..0);
}
