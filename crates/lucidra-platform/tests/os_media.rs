// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-MK-5, AC-MK-6: real OS media-controls backend smoke test.
//!
//! On Linux with a D-Bus session bus (e.g. `dbus-run-session -- cargo test -p lucidra-platform --test os_media`),
//! registers a real MPRIS session, sets metadata/playback, and detaches cleanly.
//! Without a session bus (headless container), skips visibly unless `LUCIDRA_REQUIRE_DBUS=1`
//! (and verifies `OsMedia` silently stays off without panicking).

use std::time::Duration;

use lucidra_platform::os_media::{Backend, Metadata, OsMedia, Playback, probe_registration};

#[test]
fn ac_mk_6_real_os_media_registration_smoke() {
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
