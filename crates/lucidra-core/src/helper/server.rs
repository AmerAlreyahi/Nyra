// SPDX-License-Identifier: GPL-3.0-or-later
//! The helper process's side: the request loop every job shares. A reader thread takes frames off
//! stdin so a Cancel is seen while a request runs; requests run one at a time on the main thread;
//! the child exits when stdin closes, when it has been idle too long, when its parent is gone, or
//! when one request runs past its own deadline.
use std::io::{BufReader, BufWriter, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::guard::{install_process_guards, millis_since_start, spawn_watchdog};
use super::wire::{cancel_target, read_frame, unstoppable_frame, write_frame};

/// What a job tells the loop about itself.
pub struct Spec {
    /// The hello frame this build sends first.
    pub hello: fn() -> Vec<u8>,
    pub mem_limit: fn() -> u64,
    pub idle_exit: fn() -> Duration,
    /// Largest request frame accepted.
    pub max_frame: usize,
    /// A request running this long ends the process (above the parent's longest timeout).
    pub self_deadline_ms: u64,
    /// Runs before the helper exits by itself (idle, stdin closed): the job's own tidying.
    pub on_exit: fn(),
}

/// The id the app asked to cancel last; the running request checks it between its stages. Request
/// ids are never reused, so a late cancel for a finished request is harmless.
static CANCELLED: AtomicU64 = AtomicU64::new(0);
/// Milliseconds since start (+1) when the running request began; 0 while idle.
static REQUEST_STARTED: AtomicU64 = AtomicU64::new(0);

/// Woken when a Cancel arrives (see [`wait_cancelled`]).
static CANCEL_SEEN: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

fn exit(on_exit: fn()) -> ! {
    on_exit();
    std::process::exit(0)
}

/// Whether the app asked to cancel request `req_id`.
pub fn cancelled(req_id: u64) -> bool {
    CANCELLED.load(Ordering::Relaxed) == req_id
}

/// Waits up to `within` for the app's Cancel of `req_id`; `true` if it came. A job that sends part
/// frames uses it as the app's verdict ("enough"), which the app gives by cancelling.
pub fn wait_cancelled(req_id: u64, within: Duration) -> bool {
    let end = Instant::now() + within;
    let mut seen = CANCEL_SEEN.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if cancelled(req_id) {
            return true;
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        seen = CANCEL_SEEN
            .1
            .wait_timeout(seen, left)
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
}

/// Tells the app the request enters a stage a Cancel cannot stop: from here it kills this process
/// instead of waiting.
pub fn announce_unstoppable(req_id: u64, w: &mut dyn Write) {
    let _ = write_frame(w, &unstoppable_frame(req_id));
}

/// Runs the helper loop on stdin/stdout until stdin closes, then exits 0. `handle` gets each
/// request frame and the output (for [`announce_unstoppable`] and part frames) and returns the
/// final reply frame. Never returns.
pub fn serve(spec: &Spec, mut handle: impl FnMut(&[u8], &mut dyn Write) -> Vec<u8>) -> ! {
    install_process_guards((spec.mem_limit)());
    let watchdog = spawn_watchdog(&REQUEST_STARTED, spec.self_deadline_ms, (spec.mem_limit)());
    let on_exit = spec.on_exit;
    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());
    if write_frame(&mut writer, &(spec.hello)()).is_err() {
        exit(on_exit);
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let max = spec.max_frame;
    let _ = std::thread::Builder::new()
        .name("lucidra-helper-stdin".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            let mut reader = BufReader::new(stdin.lock());
            while let Ok(Some(frame)) = read_frame(&mut reader, max) {
                match cancel_target(&frame) {
                    Some(id) => {
                        CANCELLED.store(id, Ordering::Relaxed);
                        // (taking the lock first: a waiter between its check and its wait
                        // cannot miss this)
                        drop(CANCEL_SEEN.0.lock());
                        CANCEL_SEEN.1.notify_all();
                    }
                    None => {
                        if tx.send(frame).is_err() {
                            break;
                        }
                    }
                }
            }
            exit(on_exit);
        });
    // No request for `idle_exit`: exit, the app starts a new helper when work comes again.
    while let Ok(req_buf) = rx.recv_timeout((spec.idle_exit)()) {
        REQUEST_STARTED.store(millis_since_start() + 1, Ordering::Relaxed);
        if let Some(w) = &watchdog {
            w.unpark();
        }
        let resp_buf = handle(&req_buf, &mut writer);
        REQUEST_STARTED.store(0, Ordering::Relaxed);
        if write_frame(&mut writer, &resp_buf).is_err() {
            break;
        }
    }
    exit(on_exit);
}
