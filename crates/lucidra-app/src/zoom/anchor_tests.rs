// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-3: the photo under the pointer stays under the pointer across a zoom step.
use lucidra_core::settings::GridLayout;
use lucidra_core::zoom::Zoom;

use super::anchor::Anchor;
use super::groups_tests::library;
use super::shape::Shape;
use crate::library::Which;

const W: f32 = 958.0;

/// AC-TZ-3: for every level pair, the tile under a pointer in the old layout is under the same
/// pointer (to a pixel) in the new one, when the content is long enough to put it there.
#[test]
fn ac_tz_3_the_tile_under_the_pointer_stays_under_it() {
    let l = library(3000);
    let shape = |zoom| Shape {
        mode: GridLayout::Justified,
        zoom,
    };
    let viewport = 700.0;
    for (from, to) in [
        (Zoom::Medium, Zoom::Small),
        (Zoom::Small, Zoom::Tiny),
        (Zoom::Medium, Zoom::Large),
        (Zoom::Tiny, Zoom::Months),
    ] {
        let (old, new) = (
            l.layout(Which::Timeline, W, shape(from)),
            l.layout(Which::Timeline, W, shape(to)),
        );
        let (old_ord, new_ord) = (
            l.ordered(Which::Timeline, shape(from).grouping()),
            l.ordered(Which::Timeline, shape(to).grouping()),
        );
        for (scroll, px, py) in [
            (1500.0, 300.0, 200.0),
            (4000.0, 700.0, 500.0),
            (0.0, 50.0, 400.0),
        ] {
            // (the spot itself: the sideways nudge is `ac_tz_3_a_far_tile_nudges_…`)
            let a = Anchor::at_point(&old, &old_ord, px, py, scroll).unwrap();
            let a = Anchor { x: None, ..a };
            let y = a.scroll_in(&new, &new_ord, viewport, 16.0).unwrap();
            let k = new_ord.index_of(a.pos).expect("a tile of the new level");
            let (_, ty, _, th) = new.place(k).unwrap();
            let under = ty + a.frac * th - y;
            let clamped = y <= 0.0 || y >= new.height + 16.0 - viewport;
            assert!(
                clamped || (under - py).abs() < 1.0,
                "{from:?} to {to:?} at {scroll}: the spot moved from {py} to {under}"
            );
            assert!((0.0..=1.0).contains(&a.frac));
        }
    }
}

/// AC-TZ-3: with the keys the top-left visible tile keeps its place, and a clicked month or year
/// puts its heading at the top of the next level.
#[test]
fn ac_tz_3_keys_keep_the_top_left_and_a_click_scrolls_to_the_heading() {
    let l = library(3000);
    let shape = |zoom| Shape {
        mode: GridLayout::Justified,
        zoom,
    };
    let (small, tiny) = (
        l.layout(Which::Timeline, W, shape(Zoom::Small)),
        l.layout(Which::Timeline, W, shape(Zoom::Tiny)),
    );
    let (so, to) = (
        l.ordered(Which::Timeline, shape(Zoom::Small).grouping()),
        l.ordered(Which::Timeline, shape(Zoom::Tiny).grouping()),
    );
    let a = Anchor::top_left(&small, &so, 2500.0).unwrap();
    let y = a.scroll_in(&tiny, &to, 700.0, 16.0).unwrap();
    let (_, ty, _, _) = tiny.place(to.index_of(a.pos).unwrap()).unwrap();
    assert!((ty - y - a.from_top).abs() < 1.0);

    // a month of the Months level opens Small at that month's first day heading
    let months = l.ordered(Which::Timeline, shape(Zoom::Months).grouping());
    let g = 20;
    let a = Anchor::of_group(&months, g).unwrap();
    let y = a.scroll_in(&small, &so, 700.0, 16.0).unwrap();
    let day = so.group_of_pos(months.sections[g as usize].start).unwrap();
    assert_eq!(y, small.section_y(day).unwrap());

    // a year of the Years level opens Months at that year
    let years = l.ordered(Which::Timeline, shape(Zoom::Years).grouping());
    let a = Anchor::of_group(&years, 3).unwrap();
    let ym = l.ordered(Which::Timeline, shape(Zoom::Months).grouping());
    let months_grid = l.layout(Which::Timeline, W, shape(Zoom::Months));
    let y = a.scroll_in(&months_grid, &ym, 700.0, 16.0).unwrap();
    let first_month = ym.group_of_pos(years.starts[3]).unwrap();
    assert_eq!(y, months_grid.section_y(first_month).unwrap());
}

/// AC-TZ-3 (sideways): when the tile lands more than a tile width from the pointer in the new
/// rows, the row is nudged to the one (above, same, below) whose tile under the pointer is
/// nearest the old one in the day order; so the pointer stays on the same stretch of days.
#[test]
fn ac_tz_3_a_far_tile_nudges_the_row_toward_the_pointer() {
    // (days of 60 items: rows of a day are full, so a row above or below can be nearer)
    let mut cat = crate::library::tests::catalog(6000);
    for (i, it) in cat.items.iter_mut().enumerate() {
        it.date = (20_000 - (i / 60) as i64) * 86_400 + 3600;
    }
    let mut l = crate::library::Library::default();
    l.show(cat);
    let shape = |zoom| Shape {
        mode: GridLayout::Justified,
        zoom,
    };
    let (old, new) = (
        l.layout(Which::Timeline, W, shape(Zoom::Large)),
        l.layout(Which::Timeline, W, shape(Zoom::Tiny)),
    );
    let (old_ord, new_ord) = (
        l.ordered(Which::Timeline, shape(Zoom::Large).grouping()),
        l.ordered(Which::Timeline, shape(Zoom::Tiny).grouping()),
    );
    let (mut nudged, mut better) = (0, 0);
    for scroll in (0..40).map(|i| 500.0 + i as f32 * 977.0) {
        for px in [20.0, 300.0, 600.0, 900.0] {
            let a = Anchor::at_point(&old, &old_ord, px, 300.0, scroll).unwrap();
            let plain = Anchor { x: None, ..a };
            let (y_nudged, y_plain) = (
                a.place(&new, &new_ord).unwrap(),
                plain.place(&new, &new_ord).unwrap(),
            );
            if (y_nudged - y_plain).abs() < 1.0 {
                continue;
            }
            nudged += 1;
            let gap = |y: f32| {
                let (n, _) = new.item_at(px, y).unwrap();
                new_ord.pos_of(n).abs_diff(a.pos)
            };
            // (the rows differ; the nudged one's tile under the pointer is the nearer one)
            better += (gap(y_nudged) < gap(y_plain)) as u32;
            assert!(gap(y_nudged) <= gap(y_plain), "{scroll} {px}");
        }
    }
    assert!(nudged > 5, "the nudge happens: {nudged}");
    assert!(
        better * 10 >= nudged * 9,
        "and nearly always gets nearer: {better} of {nudged}"
    );
}
