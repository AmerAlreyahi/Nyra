// SPDX-License-Identifier: GPL-3.0-or-later
#[test]
fn ac_video_11_holding_and_releasing_is_balanced() {
    // (Linux: nothing held; Windows / macOS: the call works on a CI runner and drops cleanly)
    let held = super::Awake::hold();
    if cfg!(any(windows, target_os = "macos")) {
        assert!(held.is_some());
    }
    drop(held);
}

#[test]
fn review_ss_3_counted_hold_sets_on_first_and_clears_on_last() {
    let mut counter = super::HoldCount::<u32>::new();
    let mut starts = 0u32;
    let mut stops = 0u32;

    // First hold acquires the OS state.
    assert!(counter.acquire(|| {
        starts += 1;
        Some(7)
    }));
    assert_eq!((starts, stops), (1, 0));

    // Second hold increments without calling OS acquire again.
    assert!(counter.acquire(|| {
        starts += 1;
        Some(8)
    }));
    assert_eq!((starts, stops), (1, 0));

    // Releasing the first hold must NOT clear the OS state while the second is active.
    counter.release(|_| stops += 1);
    assert_eq!((starts, stops), (1, 0));

    // Releasing the last hold clears the OS state once with the original token.
    let mut released_id = None;
    counter.release(|id| {
        stops += 1;
        released_id = Some(id);
    });
    assert_eq!((starts, stops, released_id), (1, 1, Some(7)));

    // Refused acquire keeps count at 0.
    assert!(!counter.acquire(|| None));
    counter.release(|_| stops += 1);
    assert_eq!(stops, 1);
}
