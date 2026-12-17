// SPDX-License-Identifier: GPL-3.0-or-later
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use super::count::{Count, Kind, walk, walk_with};

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("nyra-count-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn touch(root: &Path, rel: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, b"").unwrap();
}

/// AC-ONBOARD-3b: names and extensions only; each folder's kind counts its own kind, an added
/// folder every kind; subfolders count; other files do not.
#[test]
fn ac_onboard_3_counts_by_kind_from_names() {
    let d = dir("kinds");
    for f in [
        "a.jpg",
        "b.PNG",
        "sub/c.jpeg",
        "sub/deep/d.heic",
        "v.mp4",
        "s.mp3",
        "notes.txt",
        "noext",
    ] {
        touch(&d, f);
    }
    let stop = AtomicBool::new(false);
    let n = |kind| match walk(&d, kind, &stop) {
        Count::Known { n, capped: false } => n,
        other => panic!("{other:?}"),
    };
    assert_eq!(n(Kind::Videos), 1);
    assert_eq!(n(Kind::Songs), 1);
    assert!(n(Kind::Photos) >= 3);
    assert_eq!(n(Kind::Items), n(Kind::Photos) + 2);
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-ONBOARD-3b: a walk stops at the entry cap ("N+"), and a folder that cannot be read says so
/// (AC-ONBOARD-3c).
#[test]
fn ac_onboard_3_the_cap_and_an_unreadable_folder() {
    let d = dir("cap");
    for i in 0..30 {
        touch(&d, &format!("p{i}.jpg"));
    }
    let stop = AtomicBool::new(false);
    assert_eq!(
        walk_with(&d, Kind::Photos, &stop, 10, Duration::from_secs(3)),
        Count::Known { n: 9, capped: true }
    );
    assert_eq!(
        walk(&d.join("missing"), Kind::Photos, &stop),
        Count::Unreadable
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// AC-ONBOARD-3b, AC-ONBOARD-11c: a walk that is told to stop gives nothing at once; a walk past
/// its time gives no count.
#[test]
fn ac_onboard_11_a_walk_stops_when_told_and_when_late() {
    let d = dir("stop");
    for i in 0..2000 {
        touch(&d, &format!("p{i}.jpg"));
    }
    let stop = AtomicBool::new(true);
    let began = Instant::now();
    assert_eq!(walk(&d, Kind::Photos, &stop), Count::Unknown);
    assert!(began.elapsed() < Duration::from_millis(50));
    let go = AtomicBool::new(false);
    assert_eq!(
        walk_with(&d, Kind::Photos, &go, u32::MAX, Duration::ZERO),
        Count::Unknown
    );
    assert!(!go.load(Ordering::Relaxed));
    let _ = std::fs::remove_dir_all(&d);
}
