// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

/// AC-ML-6 (POPOVER): the pill starts 6 px low, is between that and rest part-way, and rests
/// after `POPOVER_OPEN`; reduced motion and the CPU renderer draw it in place.
#[test]
fn ac_ml_6_a_tooltip_pill_rises_into_place() {
    fade::set_cpu(false);
    motion::set_reduced(false);
    let t0 = Instant::now();
    let at = |ms| pose(t0, t0 + Duration::from_millis(ms)).offset.y;
    assert_eq!(at(0), 6.0);
    let mid = at(60);
    assert!(mid > 0.0 && mid < 6.0, "{mid}");
    assert_eq!(at(400), 0.0);
    motion::set_reduced(true);
    assert_eq!(at(0), 0.0, "reduced motion");
    motion::set_reduced(false);
    fade::set_cpu(true);
    assert_eq!(at(0), 0.0, "the CPU renderer");
    fade::set_cpu(false);
}
