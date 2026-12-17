// SPDX-License-Identifier: GPL-3.0-or-later
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use super::*;

/// Runs `f` on a thread and says whether it returned within `ms`.
fn returns_within(ms: u64, f: impl FnOnce() + Send + 'static) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    rx.recv_timeout(Duration::from_millis(ms)).is_ok()
}

/// AC-SAVER-5: with no bit set `wait` returns at once and says it did not block.
#[test]
fn ac_saver_5_an_open_gate_does_not_block() {
    let g = Gate::new(0);
    let t = Instant::now();
    assert!(!g.wait(&AtomicBool::new(false)));
    assert!(t.elapsed() < Duration::from_millis(50));
    assert!(!g.held());
}

/// AC-SAVER-5: a set bit blocks the caller until the bits are cleared; every reason is a bit, so
/// the gate stays shut until the last one is gone (the user's Pause and Saver share it).
#[test]
fn ac_saver_5_a_held_gate_blocks_until_every_bit_is_cleared() {
    let g = Arc::new(Gate::new(SAVER));
    let passed = Arc::new(AtomicUsize::new(0));
    let (g2, p2) = (g.clone(), passed.clone());
    let waiter = std::thread::spawn(move || {
        let blocked = g2.wait(&AtomicBool::new(false));
        p2.fetch_add(1, Ordering::SeqCst);
        blocked
    });
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(passed.load(Ordering::SeqCst), 0, "held: the caller waits");
    g.set(SAVER | 2);
    g.set(2); // Saver lifted, the other reason stays
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(
        passed.load(Ordering::SeqCst),
        0,
        "another bit still holds it"
    );
    g.set(0);
    assert!(waiter.join().unwrap(), "it reports that it had to wait");
    assert_eq!(passed.load(Ordering::SeqCst), 1);
}

/// AC-SAVER-5: a cancelled scan does not stay stuck at a held gate.
#[test]
fn ac_saver_5_cancel_wakes_a_held_wait() {
    let g = Arc::new(Gate::new(SAVER));
    let cancel = Arc::new(AtomicBool::new(false));
    let (g2, c2) = (g.clone(), cancel.clone());
    let done = std::thread::spawn(move || {
        returns_within(3000, move || {
            g2.wait(&c2);
        })
    });
    std::thread::sleep(Duration::from_millis(100));
    cancel.store(true, Ordering::Relaxed);
    g.wake();
    assert!(done.join().unwrap(), "cancel releases the wait");
}

/// AC-SAVER-5: closing the gate (the library being dropped) releases every waiter for good.
#[test]
fn ac_saver_5_closing_releases_every_waiter() {
    let g = Arc::new(Gate::new(SAVER));
    let waiters: Vec<_> = (0..4)
        .map(|_| {
            let g = g.clone();
            std::thread::spawn(move || {
                returns_within(3000, move || {
                    g.wait(&AtomicBool::new(false));
                })
            })
        })
        .collect();
    std::thread::sleep(Duration::from_millis(100));
    g.close();
    for w in waiters {
        assert!(w.join().unwrap(), "shutdown never hangs at the gate");
    }
    assert!(!g.held());
    assert!(!g.wait(&AtomicBool::new(false)), "a closed gate stays open");
}
