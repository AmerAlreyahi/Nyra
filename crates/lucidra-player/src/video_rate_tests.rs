// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::time::{Duration, Instant};

/// Review (film card cost): a rate limit holds frames back until its gap passed; none
/// limits nothing.
#[test]
fn review_card_rate_limit_holds_frames_back() {
    let f = Frames::default();
    assert_eq!(f.gap(), Duration::ZERO);
    f.set_max_rate(Some(24));
    assert_eq!(f.gap(), Duration::from_micros(41_666));
    let t0 = Instant::now();
    assert!(
        !throttled(None, t0, f.gap()),
        "the first frame always shows"
    );
    assert!(throttled(Some(t0), t0 + Duration::from_millis(16), f.gap()));
    assert!(!throttled(
        Some(t0),
        t0 + Duration::from_millis(42),
        f.gap()
    ));
    f.set_max_rate(None);
    assert!(!throttled(Some(t0), t0 + Duration::from_millis(1), f.gap()));
}
