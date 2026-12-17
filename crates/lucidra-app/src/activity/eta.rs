// SPDX-License-Identifier: GPL-3.0-or-later
//! "About 18 min left": a straight-line estimate from the share done so far.
use std::time::Duration;

/// How long the run must have gone, and how far, before the estimate is worth showing.
const MIN_ELAPSED: Duration = Duration::from_secs(3);
const MIN_SHARE: f32 = 0.02;

/// Time left if the rest goes as fast as the part done; `None` until there is something to go on
/// (the card says "Working").
pub fn remaining(elapsed: Duration, share: f32) -> Option<Duration> {
    if elapsed < MIN_ELAPSED || share < MIN_SHARE {
        return None;
    }
    let share = share.min(1.0);
    Some(elapsed.mul_f32((1.0 - share) / share))
}

/// Whole minutes, at least 1.
pub fn minutes(left: Duration) -> u64 {
    left.as_secs().div_ceil(60).max(1)
}

#[cfg(test)]
#[path = "eta_tests.rs"]
mod tests;
