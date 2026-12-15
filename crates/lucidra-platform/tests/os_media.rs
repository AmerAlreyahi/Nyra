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

/// On Linux, returns true only when `LUCIDRA_REQUIRE_DBUS=1` or `DBUS_SESSION_BUS_ADDRESS` points
/// at a private `dbus-run-session` bus (`/tmp/dbus-...`), so plain `cargo test` never registers
/// "Lucidra" on the developer's live desktop session bus (review3_mk_2, review4_mk_2).
fn allow_real_bus() -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("LUCIDRA_REQUIRE_DBUS").is_some_and(|v| v == "1") {
            return true;
        }
        std::env::var("DBUS_SESSION_BUS_ADDRESS")
            .ok()
            .is_some_and(|a| a.contains("=/tmp/dbus-"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

#[test]
fn ac_mk_6_real_os_media_registration_smoke() {
    let _g = serial();
    if !allow_real_bus() {
        eprintln!("SKIP (not a private dbus-run-session bus; set LUCIDRA_REQUIRE_DBUS=1)");
        return;
    }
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
    if !allow_real_bus() {
        eprintln!("SKIP (not a private dbus-run-session bus; set LUCIDRA_REQUIRE_DBUS=1)");
        return;
    }
    let Some(mut media) = OsMedia::start(None, |_| {}) else {
        eprintln!("SKIP (OsMedia::start(None) requires HWND on Windows)");
        return;
    };
    media.update(
        Metadata {
            title: "Lucidra Smoke".into(),
            artist: Some("Test".into()),
            album: None,
            duration: Some(Duration::from_secs(60)),
            cover_key: None,
            ..Default::default()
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
            ..Default::default()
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

#[cfg(target_os = "linux")]
mod linux_mpris {
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::time::Duration;

    use lucidra_platform::os_media::mpris::{OBJECT_PATH, Session};
    use lucidra_platform::os_media::{Event, Metadata, Playback};
    use zbus::blocking::Connection;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    use super::{allow_real_bus, serial};

    fn require_dbus() -> bool {
        std::env::var_os("LUCIDRA_REQUIRE_DBUS").is_some_and(|v| v == "1")
    }

    fn connect_or_skip(on_event: Arc<dyn Fn(Event) + Send + Sync>) -> Option<Session> {
        if !allow_real_bus() {
            eprintln!("SKIP (not a private dbus-run-session bus; set LUCIDRA_REQUIRE_DBUS=1)");
            return None;
        }
        match Session::connect(on_event) {
            Ok(s) => Some(s),
            Err(why) => {
                if require_dbus() {
                    panic!("LUCIDRA_REQUIRE_DBUS=1 but connect failed: {why}");
                }
                eprintln!("SKIP (no D-Bus): {why}");
                None
            }
        }
    }

    fn uncached_player_proxy<'a>(
        client: &'a Connection,
        dest: &'a str,
    ) -> zbus::blocking::Proxy<'a> {
        zbus::blocking::proxy::Builder::new(client)
            .destination(dest)
            .expect("dest")
            .path(OBJECT_PATH)
            .expect("path")
            .interface("org.mpris.MediaPlayer2.Player")
            .expect("iface")
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()
            .expect("proxy")
    }

    #[test]
    fn review2_mk_2_nul_and_long_metadata_stay_registered_and_readable() {
        let _g = serial();
        let Some(mut session) = connect_or_skip(Arc::new(|_| {})) else {
            return;
        };
        let huge = "é".repeat(2000);
        session
            .update(
                &Metadata {
                    title: "Bad\0Title\nLine".into(),
                    artist: Some("Art\0ist\x07".into()),
                    album: Some(huge),
                    duration: Some(Duration::from_secs(60)),
                    cover_key: None,
                    ..Default::default()
                },
                None,
                Playback::Playing(Duration::from_secs(1)),
            )
            .expect("sanitized metadata update must succeed");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy = uncached_player_proxy(&client, &name);
        let meta: HashMap<String, OwnedValue> = proxy
            .get_property("Metadata")
            .expect("Metadata property must remain readable after NUL input");
        let title: String = meta
            .get("xesam:title")
            .and_then(|v| String::try_from(v.clone()).ok())
            .expect("xesam:title");
        assert!(!title.contains('\0') && !title.contains('\n'));
        let album: String = meta
            .get("xesam:album")
            .and_then(|v| String::try_from(v.clone()).ok())
            .expect("xesam:album");
        assert!(
            album.len() <= 1024,
            "album must be capped to <= 1024 bytes, got {}",
            album.len()
        );
    }

    #[test]
    fn review2_mk_3_two_sessions_get_distinct_bus_names_both_alive() {
        let _g = serial();
        let Some(s1) = connect_or_skip(Arc::new(|_| {})) else {
            return;
        };
        let s2 = Session::connect(Arc::new(|_| {})).expect("second session connects");
        assert_ne!(
            s1.bus_name(),
            s2.bus_name(),
            "second session must not steal the first session's bus name"
        );
        let client = Connection::session().expect("client bus");
        for name in [s1.bus_name(), s2.bus_name()] {
            let proxy =
                zbus::blocking::Proxy::new(&client, name, OBJECT_PATH, "org.mpris.MediaPlayer2")
                    .expect("proxy");
            let id: String = proxy
                .get_property("Identity")
                .expect("both sessions must remain reachable on the bus");
            assert_eq!(id, "Lucidra");
        }
    }

    #[test]
    fn review2_mk_4_seek_jump_emits_mpris_seeked_signal() {
        let _g = serial();
        let Some(mut session) = connect_or_skip(Arc::new(|_| {})) else {
            return;
        };
        let meta = Metadata {
            title: "Seek Test".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(180)),
            cover_key: None,
            ..Default::default()
        };
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(10)))
            .expect("initial update");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy = uncached_player_proxy(&client, &name);
        let mut signals = proxy.receive_signal("Seeked").expect("subscribe to Seeked");

        // Jump from 10 s to 90 s: must emit Seeked(90_000_000).
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(90)))
            .expect("seek update");

        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Some(sig) = signals.next() {
                let _ = tx.send(sig.body().deserialize::<i64>().ok());
            }
        });
        let pos = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("Seeked signal did not arrive within 2 s")
            .expect("Seeked body i64");
        assert_eq!(pos, 90_000_000);
    }

    #[test]
    fn review2_mk_9_track_id_increments_and_set_position_ignores_stale_track_id() {
        let _g = serial();
        let (tx, rx) = std::sync::mpsc::channel();
        let Some(mut session) = connect_or_skip(Arc::new(move |ev| {
            let _ = tx.send(ev);
        })) else {
            return;
        };
        let t1 = Metadata {
            title: "Track One".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(120)),
            cover_key: None,
            ..Default::default()
        };
        session
            .update(&t1, None, Playback::Playing(Duration::from_secs(5)))
            .expect("track 1 update");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy = uncached_player_proxy(&client, &name);
        let meta1: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("meta1");
        let id1: OwnedObjectPath = meta1
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("trackid 1");

        let t2 = Metadata {
            title: "Track Two".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(200)),
            cover_key: None,
            ..Default::default()
        };
        session
            .update(&t2, None, Playback::Playing(Duration::from_secs(0)))
            .expect("track 2 update");
        let meta2: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("meta2");
        let id2: OwnedObjectPath = meta2
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("trackid 2");
        assert_ne!(id1.as_str(), id2.as_str(), "new track must get new trackid");

        proxy
            .call_method("SetPosition", &(id1.as_ref(), 30_000_000i64))
            .expect("SetPosition stale");
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "stale trackid SetPosition must be ignored"
        );

        proxy
            .call_method("SetPosition", &(id2.as_ref(), 42_000_000i64))
            .expect("SetPosition current");
        let ev = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("current trackid SetPosition must fire");
        assert_eq!(ev, Event::SeekTo(42.0));
    }

    #[test]
    fn review3_mk_4_play_to_pause_emits_no_seeked_while_paused_seek_emits_seeked() {
        let _g = serial();
        let Some(mut session) = connect_or_skip(Arc::new(|_| {})) else {
            return;
        };
        let meta = Metadata {
            title: "Pause Projection".into(),
            artist: Some("Lucidra".into()),
            album: None,
            duration: Some(Duration::from_secs(180)),
            cover_key: None,
            ..Default::default()
        };
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(10)))
            .expect("play start");

        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy = uncached_player_proxy(&client, &name);
        let mut signals = proxy.receive_signal("Seeked").expect("subscribe to Seeked");
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for sig in signals.by_ref() {
                if let Ok(pos) = sig.body().deserialize::<i64>() {
                    let _ = tx.send(pos);
                }
            }
        });

        // Play for ~1.5 s then pause at 11.5 s (matches projected position -> NO Seeked).
        std::thread::sleep(Duration::from_millis(1500));
        session
            .update(&meta, None, Playback::Paused(Duration::from_millis(11_500)))
            .expect("pause update");
        assert!(
            rx.recv_timeout(Duration::from_millis(250)).is_err(),
            "play -> pause at projected position must not emit a spurious Seeked"
        );

        // Seek while paused to 45 s -> MUST emit Seeked(45_000_000).
        session
            .update(&meta, None, Playback::Paused(Duration::from_secs(45)))
            .expect("paused seek update");
        let pos = rx
            .recv_timeout(Duration::from_secs(2))
            .expect("seek while paused must emit Seeked");
        assert_eq!(pos, 45_000_000);
    }

    #[test]
    fn review3_mk_5_mpris_uses_play_seq_for_identical_tags() {
        let _g = serial();
        let Some(mut session) = connect_or_skip(Arc::new(|_| {})) else {
            return;
        };
        let mut meta = Metadata {
            title: "Same Title".into(),
            artist: Some("Same Artist".into()),
            album: None,
            duration: Some(Duration::from_secs(180)),
            cover_key: None,
            play_seq: 1,
        };
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(0)))
            .expect("first play");
        let name = session.bus_name().to_string();
        let client = Connection::session().expect("client bus");
        let proxy = uncached_player_proxy(&client, &name);
        let m1: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("m1");
        let id1: OwnedObjectPath = m1
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("id1");

        // Identical tags, bumped play_seq -> distinct mpris:trackid.
        meta.play_seq = 2;
        session
            .update(&meta, None, Playback::Playing(Duration::from_secs(0)))
            .expect("second play");
        let m2: HashMap<String, OwnedValue> = proxy.get_property("Metadata").expect("m2");
        let id2: OwnedObjectPath = m2
            .get("mpris:trackid")
            .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
            .expect("id2");
        assert_eq!(id1.as_str(), "/org/lucidra/track/1");
        assert_eq!(id2.as_str(), "/org/lucidra/track/2");
    }
}
