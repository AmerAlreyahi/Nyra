// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;

/// AC-ACT-3a: "Working" until there is something to go on, then a straight-line estimate.
#[test]
fn ac_act_3a_no_estimate_until_three_seconds_and_two_percent() {
    assert_eq!(remaining(Duration::from_secs(2), 0.5), None);
    assert_eq!(remaining(Duration::from_secs(60), 0.01), None);
    // half done in 9 minutes: 9 minutes left
    let left = remaining(Duration::from_secs(540), 0.5).unwrap();
    assert_eq!(minutes(left), 9);
}

#[test]
fn ac_act_3a_minutes_round_up_and_never_say_zero() {
    assert_eq!(minutes(Duration::from_secs(1)), 1);
    assert_eq!(minutes(Duration::from_secs(61)), 2);
    assert_eq!(minutes(Duration::ZERO), 1);
}
