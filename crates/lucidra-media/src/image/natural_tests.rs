// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn sorted(names: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    v.sort_by_cached_key(|n| key(n));
    v
}

#[test]
fn ac_view_2_numbers_sort_by_value() {
    assert_eq!(
        sorted(&["IMG_10.jpg", "IMG_2.jpg", "IMG_1.jpg", "IMG_100.jpg"]),
        ["IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg", "IMG_100.jpg"]
    );
}

#[test]
fn ac_view_2_case_does_not_matter_but_the_order_is_total() {
    assert_eq!(cmp("a.jpg", "B.jpg"), Ordering::Less);
    assert_eq!(cmp("b.jpg", "A.jpg"), Ordering::Greater);
    // same letters, different case: a stable, total order
    assert_ne!(cmp("a.jpg", "A.jpg"), Ordering::Equal);
    assert_eq!(cmp("a.jpg", "a.jpg"), Ordering::Equal);
}

#[test]
fn ac_view_2_leading_zeros_and_huge_numbers() {
    assert_eq!(
        sorted(&["x007", "x7", "x10", "x99999999999999999999999", "x0"]),
        ["x0", "x7", "x007", "x10", "x99999999999999999999999"]
    );
}

#[test]
fn ac_view_2_numbers_before_text_and_arabic_names() {
    assert_eq!(
        sorted(&["b.png", "2.png", "صورة 10.png", "صورة 9.png", "a.png"]),
        ["2.png", "a.png", "b.png", "صورة 9.png", "صورة 10.png"]
    );
}
