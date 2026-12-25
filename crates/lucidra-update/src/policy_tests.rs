// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

fn st(ok: u64, fail: u64) -> State {
    State {
        last_ok: ok,
        last_fail: fail,
        ..State::default()
    }
}

/// AC-UPD-3: a check within 24 h of a good one is not due; after 24 h it is.
#[test]
fn ac_upd_3_due_only_after_a_day() {
    let now = 10 * DAY;
    assert!(!should_check(
        true,
        Trigger::Focus,
        &st(now - DAY + 1, 0),
        now
    ));
    assert!(should_check(true, Trigger::Focus, &st(now - DAY, 0), now));
    assert!(should_check(true, Trigger::Start, &State::default(), now));
}

/// AC-UPD-5: a failed check is not retried within the hour.
#[test]
fn ac_upd_5_failures_wait_an_hour() {
    let now = 10 * DAY;
    assert!(!should_check(
        true,
        Trigger::Start,
        &st(0, now - HOUR + 1),
        now
    ));
    assert!(should_check(true, Trigger::Start, &st(0, now - HOUR), now));
}

/// AC-UPD-4: switch off: never from start or focus, however long ago; "Check now" always.
#[test]
fn ac_upd_4_switch_off_checks_only_when_asked() {
    let now = 100 * DAY;
    for t in [Trigger::Start, Trigger::Focus] {
        assert!(!should_check(false, t, &State::default(), now));
    }
    assert!(should_check(false, Trigger::Manual, &st(now, now), now));
}

/// AC-UPD-3: a last-check stamp in the future (the clock was set back) does not freeze checks.
#[test]
fn ac_upd_3_a_stamp_in_the_future_does_not_freeze_checks() {
    let now = 10 * DAY;
    assert!(should_check(
        true,
        Trigger::Focus,
        &st(now + 5 * DAY, 0),
        now
    ));
    assert!(should_check(
        true,
        Trigger::Focus,
        &st(0, now + 5 * DAY),
        now
    ));
}
