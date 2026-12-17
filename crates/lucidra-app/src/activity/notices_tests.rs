// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ACT-5, ADR 0027 §7-8: banner choice, keyed replacement, toasts, retention.
use std::time::{Duration, Instant};

use super::*;

fn warn(key: Option<Key>, action: Option<Action>, what: What) -> New {
    New {
        what,
        severity: Severity::Warning,
        key,
        action,
        paths: Vec::new(),
    }
}

fn drive(photos: u64) -> What {
    What::DriveOffline {
        drive: "D".into(),
        photos,
    }
}

/// AC-ACT-5a: one banner at a time: the highest severity, then the newest; a warning with no
/// action never shows one; the ✕ hides only the banner.
#[test]
fn ac_act_5a_banner_is_highest_severity_then_newest() {
    let t = Instant::now();
    let mut n = Notices::default();
    let a = n.notify(warn(None, None, What::Unreadable { count: 1 }), t);
    assert!(n.banner().is_none(), "no action: history only");
    let b = n.notify(
        warn(Some(Key::DriveOffline(1)), Some(Action::Show(1)), drive(5)),
        t,
    );
    let c = n.notify(
        warn(Some(Key::DriveOffline(2)), Some(Action::Show(2)), drive(9)),
        t,
    );
    assert_eq!(n.banner().unwrap().id, c, "newest of equals");
    let e = n.notify(
        New {
            what: What::IndexingStopped { done: 3 },
            severity: Severity::Error,
            key: Some(Key::Indexing),
            action: Some(Action::TryAgain),
            paths: Vec::new(),
        },
        t,
    );
    assert_eq!(n.banner().unwrap().id, e, "an error outranks warnings");
    n.hide_banner(e);
    assert_eq!(n.banner().unwrap().id, c);
    assert_eq!(n.len(), 4, "the history keeps what the banner hid");
    let _ = (a, b);
}

/// ADR 0027 §7: a keyed notice replaces its own entry in place; same words keep a hidden banner
/// hidden, new words bring it back; the end of the condition removes it.
#[test]
fn ac_act_5a_keyed_notice_replaces_in_place_and_ends() {
    let t = Instant::now();
    let mut n = Notices::default();
    let id = n.notify(
        warn(Some(Key::DriveOffline(1)), Some(Action::Show(1)), drive(5)),
        t,
    );
    n.hide_banner(id);
    let same = n.notify(
        warn(Some(Key::DriveOffline(1)), Some(Action::Show(1)), drive(5)),
        t,
    );
    assert_eq!((same, n.len(), n.banner().is_none()), (id, 1, true));
    n.notify(
        warn(Some(Key::DriveOffline(1)), Some(Action::Show(1)), drive(6)),
        t,
    );
    assert!(n.banner().is_some(), "other words: the banner is back");
    n.resolve(Key::DriveOffline(1));
    assert!(n.is_empty() && n.banner().is_none());
}

/// AC-ACT-5c: an info notice is a toast and a history entry; the toast leaves after its time.
#[test]
fn ac_act_5c_info_is_a_toast_that_expires_and_a_history_entry() {
    let t = Instant::now();
    let mut n = Notices::default();
    n.notify(New::info(What::PathCopied), t);
    assert_eq!(n.toast_notice().map(|x| &x.what), Some(&What::PathCopied));
    n.expire(t + Duration::from_millis(100));
    assert!(n.toast.is_some());
    n.expire(t + TOAST_FOR);
    assert!(n.toast.is_none());
    assert_eq!(n.len(), 1, "the history keeps it");
}

/// AC-ACT-5d, ADR 0027 §8: at most 50, newest first, the oldest dropped; ✕ removes one, Clear all
/// every one.
#[test]
fn ac_act_5d_history_keeps_fifty_newest_first() {
    let t = Instant::now();
    let mut n = Notices::default();
    for i in 0..60u64 {
        n.notify(New::info(What::Copied), t + Duration::from_secs(i));
    }
    assert_eq!(n.len(), KEEP);
    let ids: Vec<u64> = n.iter().map(|x| x.id).collect();
    assert_eq!((ids[0], ids[KEEP - 1]), (60, 11));
    n.dismiss(60);
    assert_eq!(n.len(), KEEP - 1);
    n.clear();
    assert!(n.is_empty() && n.toast.is_none());
}
