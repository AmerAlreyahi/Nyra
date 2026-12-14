// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MK-5, AC-MK-6, review_mk_3, review_mk_4: real OS media-controls backend smoke test.
//!
//! On Linux with a D-Bus session bus (`dbus-run-session -- env LUCIDRA_REQUIRE_DBUS=1 cargo test -p lucidra-platform --test os_media`),
//! registers a real MPRIS session over `zbus`, publishes metadata/playback, round-trips a real
//! `PlayPause` D-Bus method call back to `Event::Toggle`, and unregisters cleanly.
//! Without a session bus, skips visibly unless `LUCIDRA_REQUIRE_DBUS=1`.

use std::sync::Mutex;
use std::time::Duration;

use lucidra_platform::os_media::{Backend, Metadata, OsMedia, Playback, probe_registration};

fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

#[test]
fn ac_mk_6_real_os_media_registration_smoke() {
    let _g = serial();
    let require = std::env::var_os("LUCIDRA_REQUIRE_DBUS").is_some_and(|v| v == "1");
    match probe_registration(None) {
        Ok(()) => {}
        Err(why) => {
            if require {
                panic!("LUCIDRA_REQUIRE_DBUS=1 but OS media registration failed: {why}");
            }
            eprintln!("SKIP (no OS media bus/window here): {why}");
        }
    }
}

#[test]
fn ac_mk_5_os_media_worker_starts_updates_and_shuts_down_cleanly() {
    let _g = serial();
    let mut media = OsMedia::start(None, |_| {}).expect("worker thread starts");
    media.update(
        Metadata {
            title: "Lucidra Smoke".into(),
            artist: Some("Test".into()),
            album: None,
            duration: Some(Duration::from_secs(60)),
            cover_key: None,
        },
        None,
        Playback::Playing(Duration::from_secs(5)),
    );
    media.unregister();
    media.shutdown();
}

/// Counts voluntary + nonvoluntary context switches per non-main thread (`Name -> switches`).
#[cfg(target_os = "linux")]
fn worker_ctxt_switches_by_thread() -> std::collections::BTreeMap<String, u64> {
    let pid = std::process::id().to_string();
    let mut map = std::collections::BTreeMap::new();
    let Ok(entries) = std::fs::read_dir("/proc/self/task") else {
        return map;
    };
    for entry in entries.flatten() {
        let tid = entry.file_name();
        let tid_str = tid.to_string_lossy();
        if tid_str == pid {
            continue;
        }
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let mut name = tid_str.into_owned();
        let mut total = 0u64;
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("Name:") {
                name = format!("{}({})", rest.trim(), entry.file_name().to_string_lossy());
            } else if let Some(rest) = line
                .strip_prefix("voluntary_ctxt_switches:")
                .or_else(|| line.strip_prefix("nonvoluntary_ctxt_switches:"))
                && let Ok(n) = rest.trim().parse::<u64>()
            {
                total += n;
            }
        }
        map.insert(name, total);
    }
    map
}

/// review_mk_3 / review2_mk_5: with a live MPRIS session registered and paused, and again after
/// unregister, measure EVERY non-test thread over 10 s (including any `blocking-*` thread).
/// Run with:
/// `dbus-run-session -- cargo test -p lucidra-platform --test os_media review_mk_3 -- --ignored --nocapture`
#[cfg(target_os = "linux")]
#[test]
#[ignore]
fn review_mk_3_idle_wakeups_while_paused_over_10s() {
    let _g = serial();
    let mut media = OsMedia::start(None, |_| {}).expect("worker thread starts");
    media.update(
        Metadata {
            title: "Idle Check".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(120)),
            cover_key: None,
        },
        None,
        Playback::Paused(Duration::from_secs(10)),
    );
    // Let registration and initial PropertiesChanged settle.
    std::thread::sleep(Duration::from_millis(300));
    let measure = |label: &str| -> u64 {
        let before = worker_ctxt_switches_by_thread();
        std::thread::sleep(Duration::from_secs(10));
        let after = worker_ctxt_switches_by_thread();
        let mut total_delta = 0u64;
        eprintln!("--- {label} (10 s) ---");
        for (name, a) in &after {
            let b = before.get(name).copied().unwrap_or(0);
            let d = a.saturating_sub(b);
            eprintln!("  thread {name}: +{d} ctxt switches");
            if !name.starts_with("review_mk_3") {
                total_delta += d;
            }
        }
        eprintln!("PERF {label}_all_non_test_threads_10s={total_delta}");
        total_delta
    };

    let paused_delta = measure("paused");
    media.unregister();
    std::thread::sleep(Duration::from_millis(300));
    let unregistered_delta = measure("after_unregister");
    media.shutdown();

    assert_eq!(
        paused_delta, 0,
        "expected 0 wake-ups across ALL non-test threads while paused over 10 s, got {paused_delta}"
    );
    assert_eq!(
        unregistered_delta, 0,
        "expected 0 wake-ups across ALL non-test threads after unregister over 10 s, got {unregistered_delta}"
    );
}
