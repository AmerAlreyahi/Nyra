// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-TZ-2 and AC-TZ-3: the Months and Years sections, and where a position of the full order
//! sits in each cut.
use lucidra_library::Catalog;

use super::shape::{COVERS, Grouping};
use crate::library::{Library, Which};

/// About 3 items a month over 8 years: item `i` is 10 days before item `i - 1`.
pub(super) fn spread(n: usize) -> Catalog {
    let mut cat = crate::library::tests::catalog(n);
    for (i, it) in cat.items.iter_mut().enumerate() {
        it.date = (20_000 - 10 * i as i64) * 86_400 + 3600;
    }
    cat
}

pub(super) fn library(n: usize) -> Library {
    let mut l = Library::default();
    l.show(spread(n));
    l
}

/// AC-TZ-2: a month section holds every item of its days (counts add up, newest first); a year
/// holds its covers and counts the rest.
#[test]
fn ac_tz_2_months_hold_every_item_and_years_a_few_covers_and_the_count() {
    let l = library(300);
    let days = l.ordered(Which::Timeline, Grouping::Day);
    let months = l.ordered(Which::Timeline, Grouping::Month);
    let years = l.ordered(Which::Timeline, Grouping::Year);
    assert_eq!(days.sections.len(), 300);
    assert_eq!(
        months.order, days.order,
        "a month keeps every item in order"
    );
    assert_eq!(months.sections.iter().map(|s| s.len).sum::<u32>(), 300);
    assert!(
        (90..=100).contains(&months.sections.len()),
        "{}",
        months.sections.len()
    );
    // (one per 10 days: 3 or 4 in a month, fewer at the ends)
    assert!(months.sections.iter().all(|s| (1..=4).contains(&s.len)));
    assert_eq!(years.totals.iter().sum::<u32>(), 300);
    assert!(years.sections.iter().all(|s| s.len as usize <= COVERS));
    assert!(years.sections.len() >= 8 && years.covers);
    // the newest year first, its covers the newest items
    assert_eq!(years.order[..COVERS], days.order[..COVERS]);
    assert_eq!(
        years.years.len(),
        years.sections.len(),
        "a year card per year"
    );
    // headings: the first day of the group, newest
    assert_eq!(months.days[0], days.days[0]);
}

/// AC-TZ-3: a day-order position is found in every cut and back (a year finds the covers only,
/// the rest by its heading).
#[test]
fn ac_tz_3_positions_map_between_the_cuts() {
    let l = library(300);
    let years = l.ordered(Which::Timeline, Grouping::Year);
    let months = l.ordered(Which::Timeline, Grouping::Month);
    for pos in [0, 1, 5, 6, 40, 299] {
        assert_eq!(months.index_of(pos), Some(pos));
        let g = years.group_of_pos(pos).unwrap() as usize;
        assert!(years.starts[g] <= pos);
        match years.index_of(pos) {
            Some(k) => assert_eq!(years.pos_of(k), pos, "cover {k}"),
            None => assert!(pos - years.starts[g] >= COVERS as u32, "pos {pos}"),
        }
    }
    assert_eq!(
        years.group_of_pos(299),
        Some(years.sections.len() as u32 - 1)
    );
}
