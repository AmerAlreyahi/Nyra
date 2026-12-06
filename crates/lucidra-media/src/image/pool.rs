// SPDX-License-Identifier: GPL-3.0-or-later
//! The decode pool (ADR 0011 §2–3, AC-VIEW-3): a few named threads that sleep on a condvar, a
//! priority queue (lower number first, then first come), a cancel [`Ticket`] per job (a queued
//! job whose ticket is cancelled is skipped; a running one checks it between its stages) and a
//! `catch_unwind` around every job, so a decoder's panic is that job's failure, never the app's.
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;

/// The most threads a pool starts: the ±2 window (5 jobs) and a full level.
pub const MAX_THREADS: usize = 6;
/// A worker's stack (the parsers recurse: SVG depth is capped by `decode::MAX_SVG_DEPTH`, which
/// fits the 2 MiB default; this is the margin). Virtual memory: only the pages used are touched.
pub const STACK_BYTES: usize = 8 << 20;

/// A job's cancel flag, shared by the job and whoever may cancel it.
#[derive(Debug, Clone, Default)]
pub struct Ticket(Arc<AtomicBool>);

impl Ticket {
    pub fn new() -> Ticket {
        Ticket::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a job is handed: its ticket (check it between stages) and whether it panicked
/// (`run` returns `false` when it did; the caller reports the failure).
type Job = Box<dyn FnOnce(&Ticket) + Send + 'static>;

struct Pending {
    priority: u8,
    ticket: Ticket,
    job: Job,
    /// Called instead of the job's own end when the job panicked.
    on_panic: Option<Box<dyn FnOnce() + Send + 'static>>,
}

#[derive(Default)]
struct Queue {
    /// Kept in (priority, arrival) order: pops from the front.
    jobs: VecDeque<Pending>,
    stop: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    ready: Condvar,
}

/// The pool. Dropping it drops the queued jobs and tells the threads to end once their running
/// job is done; it does not wait for them (the UI thread never blocks on a decode).
pub struct Pool {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    /// The Viewer's size: one thread less than the machine has (the UI keeps a core), at least 1,
    /// at most [`MAX_THREADS`] (the window never queues more jobs than that).
    pub fn threads_for_this_machine() -> usize {
        std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1))
            .unwrap_or(1)
            .clamp(1, MAX_THREADS)
    }

    /// A pool of `threads` (at least 1) named `lucidra-decode-N`.
    pub fn new(threads: usize) -> Pool {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue::default()),
            ready: Condvar::new(),
        });
        let threads = (0..threads.max(1))
            .filter_map(|i| {
                let shared = shared.clone();
                std::thread::Builder::new()
                    .name(format!("lucidra-decode-{i}"))
                    .stack_size(STACK_BYTES)
                    .spawn(move || work(&shared))
                    .ok()
            })
            .collect();
        Pool { shared, threads }
    }

    /// How many threads run (0 only if the OS refused every spawn).
    pub fn size(&self) -> usize {
        self.threads.len()
    }

    /// Queues `job` at `priority` (0 first) and returns its ticket. `on_panic` runs (on the
    /// worker) if the job panics.
    pub fn submit(
        &self,
        priority: u8,
        job: impl FnOnce(&Ticket) + Send + 'static,
        on_panic: impl FnOnce() + Send + 'static,
    ) -> Ticket {
        let ticket = Ticket::new();
        let pending = Pending {
            priority,
            ticket: ticket.clone(),
            job: Box::new(job),
            on_panic: Some(Box::new(on_panic)),
        };
        let mut q = lock(&self.shared.queue);
        let at = q.jobs.partition_point(|p| p.priority <= priority);
        q.jobs.insert(at, pending);
        drop(q);
        self.shared.ready.notify_one();
        ticket
    }

    /// Queued jobs not yet started (cancelled ones included until a worker skips them).
    pub fn queued(&self) -> usize {
        lock(&self.shared.queue).jobs.len()
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        {
            let mut q = lock(&self.shared.queue);
            q.stop = true;
            q.jobs.clear();
        }
        self.shared.ready.notify_all();
        // (detached: a thread ends after its running job)
        self.threads.clear();
    }
}

fn lock(m: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    // a job never runs under the lock, so a poisoned lock only means a panic elsewhere: go on
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A worker: waits (no polling), runs the first live job, skips cancelled ones.
fn work(shared: &Shared) {
    loop {
        let next = {
            let mut q = lock(&shared.queue);
            loop {
                if q.stop {
                    return;
                }
                match q.jobs.pop_front() {
                    Some(p) if p.ticket.cancelled() => continue,
                    Some(p) => break p,
                    None => {
                        q = shared.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                    }
                }
            }
        };
        let Pending {
            ticket,
            job,
            on_panic,
            ..
        } = next;
        if catch_unwind(AssertUnwindSafe(|| job(&ticket))).is_err()
            && let Some(f) = on_panic
        {
            let _ = catch_unwind(AssertUnwindSafe(f));
        }
    }
}

#[cfg(test)]
mod tests {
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
}
