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
