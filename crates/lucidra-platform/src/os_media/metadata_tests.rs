// SPDX-License-Identifier: GPL-3.0-or-later
//! Unit tests for `os_media::metadata` (`docs/specs/media-keys.md`, AC-MK-2, AC-MK-5).

use std::time::{Duration, Instant};

use super::*;

#[test]
fn ac_mk_2_throttle_sends_metadata_on_change_and_position_at_most_once_per_second() {
    let t0 = Instant::now();
    let mut th = Throttle::default();
    let m1 = Metadata {
        title: "Glass Harbour".into(),
        artist: Some("A. Composer".into()),
        album: Some("Tides".into()),
        duration: Some(Duration::from_secs(240)),
        cover_key: Some("k1".into()),
    };

    // First publish sends both metadata and playback.
    let p = th.decide(&m1, Playback::Playing(Duration::from_secs(1)), t0);
    assert!(p.metadata && p.playback);

    // 500 ms later with small position advance: throttled (no update).
    let p = th.decide(
        &m1,
        Playback::Playing(Duration::from_millis(1500)),
        t0 + Duration::from_millis(500),
    );
    assert!(!p.metadata && !p.playback);

    // 1000 ms later: position updates (metadata unchanged).
    let p = th.decide(
        &m1,
        Playback::Playing(Duration::from_secs(2)),
        t0 + Duration::from_secs(1),
    );
    assert!(!p.metadata && p.playback);

    // Seek jump (> 1.5 s) sends immediately even within 1 s.
    let p = th.decide(
        &m1,
        Playback::Playing(Duration::from_secs(60)),
        t0 + Duration::from_millis(1100),
    );
    assert!(!p.metadata && p.playback);

    // Transition to paused sends immediately.
    let p = th.decide(
        &m1,
        Playback::Paused(Duration::from_secs(60)),
        t0 + Duration::from_millis(1200),
    );
    assert!(!p.metadata && p.playback);

    // While paused, repeated ticks at same position send NOTHING (zero polling).
    let p = th.decide(
        &m1,
        Playback::Paused(Duration::from_secs(60)),
        t0 + Duration::from_secs(10),
    );
    assert!(!p.metadata && !p.playback);
}

#[test]
fn ac_mk_2_and_5_cover_file_writes_private_temp_and_cleans_up_on_clear_and_drop() {
    let mut cf = CoverFile::default();
    let png: std::sync::Arc<[u8]> = b"\x89PNG\r\n\x1a\nfake-png-body".as_slice().into();
    let cover = Cover::Bytes {
        key: "album-1".into(),
        bytes: png,
    };
    let url = cf.resolve(Some(&cover)).expect("file url");
    assert!(url.starts_with("file://"));
    let p1 = cf.temp_path().expect("temp path").to_path_buf();
    assert!(p1.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&p1).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "temp cover file must be private (0600)");
    }

    // Same key reuses the existing temp file without rewriting.
    let url2 = cf.resolve(Some(&cover)).expect("reused url");
    assert_eq!(url, url2);
    assert_eq!(cf.temp_path(), Some(p1.as_path()));

    // Clearing removes the temp file.
    cf.clear();
    assert!(!p1.exists());

    // Dropping removes the temp file too.
    let _ = cf.resolve(Some(&cover));
    let p2 = cf.temp_path().expect("temp path 2").to_path_buf();
    assert!(p2.exists());
    drop(cf);
    assert!(!p2.exists());
}

#[test]
fn review_mk_2_file_url_formats_windows_native_and_unix_percent_encoded() {
    // Windows souvlaki strips "file://" and passes the remainder straight to GetFileFromPathAsync,
    // which requires an unencoded native path with no leading slash.
    assert_eq!(
        file_url_windows(r"C:\Users\My Music\cover 1.jpg"),
        r"file://C:\Users\My Music\cover 1.jpg"
    );
    // Unix / MPRIS / macOS require a standard percent-encoded file:// URL.
    assert_eq!(
        file_url_unix("/home/user/My Music/cover 1.jpg"),
        "file:///home/user/My%20Music/cover%201.jpg"
    );
}
