// SPDX-License-Identifier: GPL-3.0-or-later
//! A helper at rest costs nothing (re-review items 4 and 9): while it lives idle it does not wake
//! up, and after its idle time it exits and the app starts a new one on demand.
mod common;

use std::thread;
use std::time::Duration;

use common::*;
use lucidra_media::image::raw_helper;

/// Voluntary + involuntary context switches summed over all threads of `pid`.
fn switches(pid: u32) -> u64 {
    let mut n = 0;
    for t in std::fs::read_dir(format!("/proc/{pid}/task")).unwrap().flatten() {
        let st = std::fs::read_to_string(t.path().join("status")).unwrap_or_default();
        n += st
            .lines()
            .filter(|l| l.contains("ctxt_switches"))
            .filter_map(|l| l.split_whitespace().last()?.parse::<u64>().ok())
            .sum::<u64>();
    }
    n
}

#[cfg(target_os = "linux")]
#[test]
fn rereview_9_an_idle_helper_does_not_wake_up() {
    let _g = setup_helper();
    raw_helper::shutdown();
    let dir = temp_dir("idle-wake");
    let p = dir.join("shot.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&p);
    let pid = raw_helper::helper_pid().unwrap();
    thread::sleep(Duration::from_millis(300)); // let the request's last wake-ups settle
    let before = switches(pid);
    thread::sleep(Duration::from_millis(2000));
    let woke = switches(pid) - before;
    // a 200 ms poll would be 10 wake-ups in two seconds
    assert!(woke <= 2, "an idle helper switched context {woke} times in 2 s");
    raw_helper::shutdown();
}
