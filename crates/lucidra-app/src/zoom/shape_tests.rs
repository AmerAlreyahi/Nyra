// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-2: the levels' sizes, as tiles per row at the 1280 px window's grid width.
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;

use super::shape::{Grouping, Shape};
use crate::grid::{Grid, Kind};

/// The grid width of a 1280 px window (the perf tests' 958).
const W: f32 = 958.0;

fn tiles_per_row(zoom: Zoom) -> f32 {
    let mix = [1.333, 0.75, 1.777, 1.0];
    let n = 600;
    let g = Grid::build(
        n,
        |i| mix[i % mix.len()],
        &[],
        W,
        Shape {
            mode: GridLayout::Justified,
            zoom,
        }
        .metrics(),
    );
    let rows: Vec<u32> = g
        .rows
        .iter()
        .filter_map(|r| match r.kind {
            Kind::Tiles { items } => Some(items.1 - items.0),
            Kind::Header(_) => None,
        })
        .collect();
    // (the last row is short: leave it out)
    let full = &rows[..rows.len() - 1];
    full.iter().sum::<u32>() as f32 / full.len() as f32
}

/// AC-TZ-2: Large is about 2-3 tiles per row, Tiny about 12-16, and every level is denser than the
/// one before it.
#[test]
fn ac_tz_2_large_is_two_to_three_per_row_tiny_twelve_to_sixteen() {
    let per: Vec<f32> = [Zoom::Large, Zoom::Medium, Zoom::Small, Zoom::Tiny]
        .iter()
        .map(|z| tiles_per_row(*z))
        .collect();
    assert!((2.0..=3.2).contains(&per[0]), "large {per:?}");
    assert!((12.0..=16.0).contains(&per[3]), "tiny {per:?}");
    assert!(
        per.windows(2).all(|w| w[0] < w[1]),
        "denser each step {per:?}"
    );
}

/// AC-TZ-2: Months and Years are square mosaics whatever the layout setting says; the days levels
/// follow the setting; only Months and Years regroup; Tiny has the thin headings.
#[test]
fn ac_tz_2_overview_levels_are_square_and_regroup() {
    for mode in [GridLayout::Justified, GridLayout::Square] {
        let at = |zoom| Shape { mode, zoom };
        assert_eq!(at(Zoom::Months).metrics().mode, GridLayout::Square);
        assert_eq!(at(Zoom::Years).metrics().mode, GridLayout::Square);
        assert_eq!(at(Zoom::Small).metrics().mode, mode);
        assert_eq!(at(Zoom::Months).grouping(), Grouping::Month);
        assert_eq!(at(Zoom::Years).grouping(), Grouping::Year);
        assert_eq!(at(Zoom::Large).grouping(), Grouping::Day);
        assert!(at(Zoom::Tiny).thin_heads() && !at(Zoom::Small).thin_heads());
    }
    assert!(Shape::from(GridLayout::Square).zoom == Zoom::Medium);
}
