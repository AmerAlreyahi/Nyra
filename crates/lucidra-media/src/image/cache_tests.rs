// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

#[test]
fn ac_view_3_the_oldest_leave_first_once_over_budget() {
    let mut c = ByteLru::new(100);
    c.insert("a", 1, 40);
    c.insert("b", 2, 40);
    c.insert("c", 3, 40);
    // "a" used again: "b" is now the oldest
    assert_eq!(c.get_mut(&"a").copied(), Some(1));
    let gone = c.trim(|_| false);
    assert_eq!(gone, vec![("b", 2)]);
    assert_eq!(c.bytes(), 80);
    assert!(c.contains(&"a") && c.contains(&"c"));
}

#[test]
fn ac_view_3_kept_entries_never_leave_even_over_budget() {
    let mut c = ByteLru::new(10);
    c.insert(1, (), 50);
    c.insert(2, (), 50);
    c.insert(3, (), 50);
    let gone = c.trim(|k| *k != 2);
    assert_eq!(gone.len(), 1);
    assert!(!c.contains(&2));
    // what is kept stays, the budget notwithstanding
    assert_eq!(c.bytes(), 100);
    assert!(c.trim(|_| true).is_empty());
}

#[test]
fn ac_view_3_weights_change_and_replace() {
    let mut c = ByteLru::new(100);
    c.insert("x", 1, 10);
    c.set_bytes(&"x", 90);
    c.insert("x", 2, 95);
    assert_eq!(c.len(), 1);
    assert_eq!(c.bytes(), 95);
    assert_eq!(c.peek(&"x"), Some(&2));
    assert_eq!(c.remove(&"x"), Some(2));
    assert!(c.is_empty());
}
