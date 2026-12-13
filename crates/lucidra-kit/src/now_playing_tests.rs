// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn only_the_rows_on_screen_are_built() {
    let step = p::QUEUE_ROW + ROW_GAP;
    // the top of a 10,000-row queue in a 700 px card: a screenful and a few spare
    let (first, count) = visible_rows(0.0, 700.0, 10_000);
    assert_eq!(first, 0);
    assert!(count <= (700.0 / step).ceil() as usize + 8);
    // scrolled to row 5,000: the window starts a few rows above it
    let (first, count) = visible_rows(5_000.0 * step, 700.0, 10_000);
    assert_eq!(first, 4_996);
    assert!(count < 30);
    // near the end: never past it
    let (first, count) = visible_rows(1e9, 700.0, 10_000);
    assert_eq!(first + count, 10_000);
    assert_eq!(visible_rows(0.0, 700.0, 0), (0, 0));
}

/// AC-ML-5 LIST: after a move or a removal each row knows how far from its place it was
/// drawn (in rows), so the rows glide there; the list keeps its sum (what goes up comes down).
#[test]
fn ac_ml_5_a_change_says_where_each_row_came_from() {
    let down = Change::Moved { from: 1, to: 3 };
    let steps: Vec<f32> = (0..5).map(|j| down.steps(j)).collect();
    assert_eq!(steps, [0.0, 1.0, 1.0, -2.0, 0.0], "moved down");
    let up = Change::Moved { from: 3, to: 1 };
    let steps: Vec<f32> = (0..5).map(|j| up.steps(j)).collect();
    assert_eq!(steps, [0.0, 2.0, -1.0, -1.0, 0.0], "moved up");
    let gone = Change::Removed { at: 2 };
    let steps: Vec<f32> = (0..5).map(|j| gone.steps(j)).collect();
    assert_eq!(
        steps,
        [0.0, 0.0, 1.0, 1.0, 1.0],
        "the rows after it slide up"
    );
    assert_eq!(Change::None.steps(2), 0.0);
}

/// AC-ML-5 LIST (breaker B4): a change made while an older one still settles starts from where
/// the rows are drawn, never from where the older change had finished: two removals in a row
/// draw the row below both exactly where one removal had it, plus the new place it gives up.
#[test]
fn ac_ml_5_a_change_in_flight_carries_the_older_offsets() {
    let step = |k, change| Step {
        k,
        change,
        leaving: None,
    };
    let rm = Change::Removed { at: 3 };
    // a row that was at 5: after the first removal it is at 4, drawn one place low
    let one = ListMotion {
        steps: vec![step(0.4, rm)],
    };
    let before = 4.0 + one.offset(4, 0);
    // the same removal again at once (k 0): the row is at 3, and drawn exactly where it was
    let two = ListMotion {
        steps: vec![step(0.4, rm), step(0.0, rm)],
    };
    let after = 3.0 + two.offset(3, 0);
    assert!(
        (before - after).abs() < 1e-4,
        "{before} vs {after}: no jump"
    );
    assert!((two.offset(3, 0) - (1.0 + 0.6)).abs() < 1e-4);
    // settled: nothing is left over
    let done = ListMotion {
        steps: vec![step(1.0, rm), step(1.0, rm)],
    };
    assert_eq!(done.offset(3, 0), 0.0);
    assert_eq!(ListMotion::REST.offset(3, 0), 0.0);
    // a leaving copy moves with the changes made after it
    assert!((two.offset(3, 1) - 1.0).abs() < 1e-4);
}
