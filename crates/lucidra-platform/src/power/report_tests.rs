// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::Report;

/// AC-SAVER-2: the first value is reported, repeats are not, every real change is; an idle
/// machine (no change for a long time) makes no call after the first.
#[test]
fn ac_saver_2_report_passes_only_changes() {
    let calls = Arc::new(std::sync::Mutex::new(Vec::<bool>::new()));
    let seen = calls.clone();
    let r = Report::new(move |v| seen.lock().unwrap().push(v));
    for _ in 0..1000 {
        r.push(false);
    }
    assert_eq!(
        *calls.lock().unwrap(),
        vec![false],
        "first value once, then silence"
    );
    r.push(true);
    r.push(true);
    r.push(false);
    assert_eq!(*calls.lock().unwrap(), vec![false, true, false]);
}

/// AC-SAVER-2: a counting callback gets no further calls while the OS says the same thing.
#[test]
fn ac_saver_2_no_calls_without_a_change() {
    let n = Arc::new(AtomicUsize::new(0));
    let c = n.clone();
    let r = Report::new(move |_| {
        c.fetch_add(1, Ordering::Relaxed);
    });
    r.push(true);
    let after_first = n.load(Ordering::Relaxed);
    for _ in 0..50 {
        r.push(true);
    }
    assert_eq!(n.load(Ordering::Relaxed), after_first);
}
