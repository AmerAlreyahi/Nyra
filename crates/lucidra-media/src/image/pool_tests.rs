// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use std::sync::mpsc;
use std::time::Duration;

const WAIT: Duration = Duration::from_secs(10);

/// A one-thread pool kept busy until `open` is sent (so later jobs queue up).
fn blocked_pool() -> (Pool, mpsc::Sender<()>) {
    let pool = Pool::new(1);
    let (open, gate) = mpsc::channel::<()>();
    let (started, is_started) = mpsc::channel();
    pool.submit(
        0,
        move |_| {
            started.send(()).unwrap();
            let _ = gate.recv_timeout(WAIT);
        },
        || {},
    );
    is_started.recv_timeout(WAIT).unwrap();
    (pool, open)
}

#[test]
fn ac_view_3_jobs_run_in_priority_order_then_first_come() {
    let (pool, open) = blocked_pool();
    let (to, from) = mpsc::channel();
    for (priority, name) in [(2, "+2"), (1, "+1"), (0, "current"), (1, "-1"), (2, "-2")] {
        let to = to.clone();
        pool.submit(priority, move |_| to.send(name).unwrap(), || {});
    }
    open.send(()).unwrap();
    let order: Vec<_> = (0..5).map(|_| from.recv_timeout(WAIT).unwrap()).collect();
    assert_eq!(order, ["current", "+1", "-1", "+2", "-2"]);
}

#[test]
fn ac_view_3_a_cancelled_job_never_starts() {
    let (pool, open) = blocked_pool();
    let (to, from) = mpsc::channel();
    let stale = {
        let to = to.clone();
        pool.submit(1, move |_| to.send("stale").unwrap(), || {})
    };
    pool.submit(1, move |_| to.send("fresh").unwrap(), || {});
    stale.cancel();
    open.send(()).unwrap();
    assert_eq!(from.recv_timeout(WAIT).unwrap(), "fresh");
    assert!(from.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn ac_view_3_a_running_job_sees_its_ticket_between_stages() {
    let pool = Pool::new(1);
    let (to, from) = mpsc::channel();
    let (go, wait) = mpsc::channel::<()>();
    let ticket = pool.submit(
        0,
        move |t| {
            to.send("stage 1").unwrap();
            let _ = wait.recv_timeout(WAIT);
            if !t.cancelled() {
                to.send("stage 2").unwrap();
            }
        },
        || {},
    );
    assert_eq!(from.recv_timeout(WAIT).unwrap(), "stage 1");
    ticket.cancel();
    go.send(()).unwrap();
    assert!(from.recv_timeout(Duration::from_millis(300)).is_err());
}

#[test]
fn ac_view_10_a_panicking_job_is_reported_and_the_pool_lives_on() {
    let pool = Pool::new(1);
    let (to, from) = mpsc::channel();
    let to2 = to.clone();
    pool.submit(
        0,
        |_| panic!("a decoder bug"),
        move || to2.send("reported").unwrap(),
    );
    pool.submit(0, move |_| to.send("next job").unwrap(), || {});
    assert_eq!(from.recv_timeout(WAIT).unwrap(), "reported");
    assert_eq!(from.recv_timeout(WAIT).unwrap(), "next job");
}

#[test]
fn ac_view_3_size_and_shutdown() {
    let n = Pool::threads_for_this_machine();
    assert!(
        (1..=MAX_THREADS).contains(&n),
        "{n}: at least one, at most the window's jobs"
    );
    let pool = Pool::new(0);
    assert_eq!(pool.size(), 1, "at least one thread");
    pool.submit(0, |_| {}, || {});
    drop(pool); // never waits
}
