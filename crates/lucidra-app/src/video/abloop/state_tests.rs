// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure state tests for A-B loop and file loop (`docs/specs/ab-loop.md`, AC-AB-1..4).

use super::AbLoop;

#[test]
fn ac_ab_1_key_cycle_sets_a_then_b_then_clears() {
    let mut ab = AbLoop::default();
    assert!(!ab.has_ab() && !ab.active());

    // 1st press sets A
    assert!(ab.press_ab(10.0, Some(60.0)));
    assert_eq!(ab.a, Some(10.0));
    assert_eq!(ab.b, None);
    assert!(ab.has_ab() && !ab.active());
    assert_eq!(ab.span_f32(), Some((10.0, None)));

    // 2nd press sets B
    assert!(ab.press_ab(25.5, Some(60.0)));
    assert_eq!(ab.a, Some(10.0));
    assert_eq!(ab.b, Some(25.5));
    assert!(ab.has_ab() && ab.active());
    assert_eq!(ab.span_f32(), Some((10.0, Some(25.5))));

    // 3rd press clears both
    assert!(ab.press_ab(30.0, Some(60.0)));
    assert_eq!(ab.a, None);
    assert_eq!(ab.b, None);
    assert!(!ab.has_ab() && !ab.active());
    assert_eq!(ab.span_f32(), None);
}

#[test]
fn ac_ab_1_b_before_a_swaps_and_b_equal_to_a_is_ignored() {
    let mut ab = AbLoop::default();
    assert!(ab.press_ab(40.0, Some(100.0)));

    // B equal to A is ignored
    assert!(!ab.press_ab(40.0, Some(100.0)));
    assert_eq!(ab.a, Some(40.0));
    assert_eq!(ab.b, None);

    // B before A swaps them
    assert!(ab.press_ab(12.5, Some(100.0)));
    assert_eq!(ab.a, Some(12.5));
    assert_eq!(ab.b, Some(40.0));
}

#[test]
fn ac_ab_1_non_finite_position_is_ignored_and_negative_clamps_to_zero() {
    let mut ab = AbLoop::default();
    assert!(!ab.press_ab(f64::NAN, None));
    assert!(!ab.press_ab(f64::INFINITY, None));
    assert_eq!(ab.a, None);

    assert!(ab.press_ab(-3.0, None));
    assert_eq!(ab.a, Some(0.0));
}

#[test]
fn ac_ab_1_clear_ab_clears_points_only() {
    let mut ab = AbLoop {
        a: Some(5.0),
        b: Some(15.0),
        loop_file: true,
    };
    assert!(ab.clear_ab());
    assert_eq!(ab.a, None);
    assert_eq!(ab.b, None);
    assert!(ab.loop_file, "clear_ab leaves loop_file untouched");
    assert!(!ab.clear_ab());
}

#[test]
fn ac_ab_3_toggle_loop_flips_flag() {
    let mut ab = AbLoop::default();
    assert!(!ab.loop_file);
    assert!(ab.toggle_loop());
    assert!(ab.loop_file);
    assert!(!ab.toggle_loop());
    assert!(!ab.loop_file);
}

#[test]
fn ac_ab_4_clear_all_resets_ab_and_loop() {
    let mut ab = AbLoop {
        a: Some(2.0),
        b: Some(8.0),
        loop_file: true,
    };
    assert!(ab.clear_all());
    assert_eq!(ab, AbLoop::default());
    assert!(!ab.clear_all());
}

#[test]
fn review_ab_6_refuses_span_shorter_than_100ms() {
    let mut ab = AbLoop::default();
    assert!(ab.press_ab(10.0, Some(60.0)));

    // Shorter than 0.1 s (forward or backward) is refused.
    assert!(!ab.press_ab(10.05, Some(60.0)));
    assert!(!ab.press_ab(9.95, Some(60.0)));
    assert_eq!(ab.a, Some(10.0));
    assert_eq!(ab.b, None);

    // 0.1 s or longer is accepted.
    assert!(ab.press_ab(10.1, Some(60.0)));
    assert_eq!(ab.a, Some(10.0));
    assert_eq!(ab.b, Some(10.1));
}
