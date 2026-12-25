// SPDX-License-Identifier: GPL-3.0-or-later
//! When to check (ADR 0026 §5): at start-up and on window focus when the last good check is 24 h
//! old; a failed one is retried at most hourly; no timers. The switch off means no call at all.
use crate::state::State;

pub const DAY: u64 = 24 * 60 * 60;
pub const HOUR: u64 = 60 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The app started.
    Start,
    /// A Nyra window gained the focus.
    Focus,
    /// The user pressed "Check now": works even with the switch off.
    Manual,
}

/// How long until a window focus may start the next check, after a run that ended `status`: a day
/// after a good one, an hour after a failed one.
pub fn wait_after(status: &crate::Status) -> std::time::Duration {
    use crate::Status::{Failed, Offline};
    std::time::Duration::from_secs(match status {
        Offline | Failed(_) => HOUR,
        _ => DAY,
    })
}

/// Whether a check is due `now`.
pub fn due(state: &State, now: u64) -> bool {
    // (a stamp after `now` is a clock that was set back: it is no evidence of a recent check, or
    // checks freeze until the old future arrives)
    let past = |t: u64| if t > now { 0 } else { t };
    let (ok, fail) = (past(state.last_ok), past(state.last_fail));
    now >= ok.saturating_add(DAY) && now >= fail.saturating_add(HOUR)
}

/// Whether to call the network for `trigger`.
pub fn should_check(enabled: bool, trigger: Trigger, state: &State, now: u64) -> bool {
    match trigger {
        Trigger::Manual => true,
        _ => enabled && due(state, now),
    }
}

#[cfg(test)]
#[path = "policy_tests.rs"]
mod tests;
