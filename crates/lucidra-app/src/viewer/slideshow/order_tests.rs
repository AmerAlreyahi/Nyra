// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::HashSet;

use super::*;

#[test]
fn ac_ss_3_sequential_order_starts_at_current_and_loops() {
    let mut o = Order::new(4, 2, false, 1);
    assert_eq!(o.current(), Some(2));
    assert_eq!(o.step(true), Some(3));
    assert_eq!(o.step(true), Some(0));
    assert_eq!(o.step(true), Some(1));
    assert_eq!(o.step(true), Some(2));
    // Backward wraps too.
    assert_eq!(o.step(false), Some(1));
    assert_eq!(o.step(false), Some(0));
    assert_eq!(o.step(false), Some(3));
    // Peek for ±2 preloading.
    assert_eq!(o.peek(1), Some(0));
    assert_eq!(o.peek(2), Some(1));
    assert_eq!(o.peek(-1), Some(2));
    assert_eq!(o.peek(-2), Some(1));
}

#[test]
fn ac_ss_3_shuffle_visits_every_photo_once_per_round_from_current() {
    let mut o = Order::new(12, 5, true, 42);
    assert_eq!(o.current(), Some(5));
    let mut seen = vec![5];
    for _ in 1..12 {
        let next = o.step(true).expect("12 photos");
        seen.push(next);
    }
    let unique: HashSet<usize> = seen.iter().copied().collect();
    assert_eq!(unique.len(), 12, "every photo visited once per round");
    assert_eq!(
        o.step(true),
        Some(5),
        "loops back to start after a full round"
    );
    // Peek matches the shuffled sequence.
    assert_eq!(o.peek(1), Some(seen[1]));
    assert_eq!(o.peek(2), Some(seen[2]));
    assert_eq!(o.peek(-1), Some(seen[11]));
}

#[test]
fn ac_ss_6_single_photo_and_10k_photos_order() {
    let mut one = Order::new(1, 0, false, 1);
    assert_eq!(one.current(), Some(0));
    assert_eq!(one.step(true), None, "1 photo: nothing to step");
    assert_eq!(one.step(false), None);
    assert_eq!(one.peek(1), None);

    let mut empty = Order::new(0, 0, true, 1);
    assert_eq!(empty.current(), None);
    assert_eq!(empty.step(true), None);

    // 10k photos shuffled: builds fast and visits all 10k once.
    let mut big = Order::new(10_000, 777, true, 99);
    assert_eq!(big.len(), 10_000);
    assert_eq!(big.current(), Some(777));
    let mut seen = HashSet::with_capacity(10_000);
    seen.insert(777);
    for _ in 1..10_000 {
        seen.insert(big.step(true).unwrap());
    }
    assert_eq!(seen.len(), 10_000);
    assert_eq!(big.step(true), Some(777));
}
