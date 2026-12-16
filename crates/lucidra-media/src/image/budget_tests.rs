// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::sync::mpsc;
use std::time::Duration;

fn budget(total: usize) -> &'static Budget {
    Box::leak(Box::new(Budget::new(total)))
}

#[test]
fn s1_a_decode_waits_while_others_hold_the_budget() {
    let b = budget(100);
    let first = b.reserve(70);
    let (to, from) = mpsc::channel();
    let waiter = std::thread::spawn(move || {
        let r = b.reserve(50);
        to.send(r.bytes()).unwrap();
    });
    assert!(
        from.recv_timeout(Duration::from_millis(200)).is_err(),
        "70 + 50 > 100: the second waits"
    );
    drop(first);
    assert_eq!(from.recv_timeout(Duration::from_secs(10)).unwrap(), 50);
    waiter.join().unwrap();
    assert_eq!(b.used(), 0, "every reservation gave its bytes back");
}

#[test]
fn s1_one_job_larger_than_the_budget_runs_alone() {
    let b = budget(100);
    let r = b.reserve(5_000);
    assert_eq!(r.bytes(), 100);
    drop(r);
    assert_eq!(b.used(), 0);
}

#[test]
fn s1_growing_never_holds_and_waits() {
    // two jobs hold 40 each and both grow to 90: without giving back first, each would wait
    // for the other forever
    let b = budget(100);
    let (to, from) = mpsc::channel();
    let mut handles = Vec::new();
    for _ in 0..2 {
        let to = to.clone();
        let mut r = b.reserve(40);
        handles.push(std::thread::spawn(move || {
            r.grow_to(90);
            std::thread::sleep(Duration::from_millis(20));
            to.send(r.bytes()).unwrap();
        }));
    }
    for _ in 0..2 {
        assert_eq!(from.recv_timeout(Duration::from_secs(10)).unwrap(), 90);
    }
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(b.used(), 0);
}
