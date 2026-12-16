// SPDX-License-Identifier: GPL-3.0-or-later
//! A helper at rest costs nothing (re-review items 4 and 9): it exits after its idle time and the
//! app starts a new one on demand, and while it lives idle it does not wake up. Linux only: it
//! reads `/proc` (the idle exit itself is the same code on every OS).
#![cfg(target_os = "linux")]
mod common;

use std::thread;
use std::time::Duration;

use common::*;
use lucidra_media::image::raw_helper;

fn alive(pid: u32) -> bool {
    // a zombie (exited, not yet reaped by the app) counts as gone
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|s| !s[s.rfind(')').unwrap() + 2..].starts_with('Z'))
}

/// Voluntary + involuntary context switches summed over all threads of `pid`.
fn switches(pid: u32) -> u64 {
    let mut n = 0;
    for t in std::fs::read_dir(format!("/proc/{pid}/task"))
        .unwrap()
        .flatten()
    {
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
fn rereview_4_an_idle_helper_exits_and_the_next_raw_starts_a_new_one() {
    let _g = setup_helper();
    unsafe { std::env::set_var("LUCIDRA_RAW_IDLE_MS", "400") };
    raw_helper::shutdown();
    let dir = temp_dir("idle-exit");
    let p = dir.join("shot.dng");
    std::fs::write(&p, valid_dng_bytes()).unwrap();
    assert_valid_dng_opens(&p);
    let first = raw_helper::helper_pid().unwrap();
    thread::sleep(Duration::from_millis(900));
    assert!(!alive(first), "the idle helper is still running");
    assert_valid_dng_opens(&p);
    let second = raw_helper::helper_pid().unwrap();
    assert_ne!(first, second, "a new helper serves the next RAW");
    // requests landing right at the moment the helper leaves are never reported as damaged
    for i in 0..12 {
        thread::sleep(Duration::from_millis(330 + i * 12));
        assert_valid_dng_opens(&p);
    }
    unsafe { std::env::remove_var("LUCIDRA_RAW_IDLE_MS") };
    raw_helper::shutdown();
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
    assert!(
        woke <= 2,
        "an idle helper switched context {woke} times in 2 s"
    );
    raw_helper::shutdown();
}
