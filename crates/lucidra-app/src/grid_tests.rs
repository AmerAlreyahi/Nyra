// SPDX-License-Identifier: GPL-3.0-or-later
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
        let used: f32 =
            g.widths[*a0 as usize..*b0 as usize].iter().sum::<f32>() + J.gap * (b0 - a0 - 1) as f32;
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
