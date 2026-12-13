// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's side: the lazily spawned helper children and the requests sent to them.
//!
//! Two helpers, so a library thumbnail can never delay (or, if hostile, kill) the viewer's image:
//! [`Slot::Viewer`] (the current image first, neighbours behind it) and [`Slot::Thumbs`]. Each
//! helper runs ONE request at a time; waiting callers queue by priority and leave the queue when
//! their ticket is cancelled. A cancelled in-flight request gets a Cancel frame (the helper stops
//! between stages and stays warm), except in its develop stage, which cannot stop between stages:
//! there the helper is killed at once (about 70 ms to respawn, against the rest of a ~430 ms
//! develop). It is also killed on timeout or crash.
use std::io::BufReader;
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::codec::*;
use super::guard::TempGuard;
#[cfg(windows)]
use super::guard::WinJob;
use super::{
    DEFAULT_FULL_TIMEOUT, DEFAULT_OPEN_TIMEOUT, HELPER_ENV, HELPER_HOOKS, OpenPixels, OpenReply,
    idle_exit, request_timeout, resolve_command,
};
use crate::image::decode::{Error, Rgba};
use crate::image::pool::Ticket;

/// The parent-owned file for a payload that can exceed the inline limit, `None` when it cannot or
/// when the private directory is unusable (unwritable, planted): the pixels then take the pipe.
fn temp_file(can_exceed: bool) -> Option<TempGuard> {
    // ponytail: the reason the temp file was skipped is not logged; add a once-only log line if
    // slow 96 MB transfers are ever reported.
    can_exceed.then(|| TempGuard::new().ok()).flatten()
}

fn temp_path(temp: &Option<TempGuard>) -> &Path {
    temp.as_ref().map_or(Path::new(""), |t| &t.0)
}

static NEXT_REQ: AtomicU64 = AtomicU64::new(1);

/// Which helper process a request goes to.
#[derive(Clone, Copy)]
enum Slot {
    Viewer,
    Thumbs,
}

/// Queue priority inside a helper (0 first).
const PRIO_CURRENT: u8 = 0;
const PRIO_NEIGHBOUR: u8 = 1;
/// How long a cancelled in-flight request may take to stop before its helper is killed.
const CANCEL_GRACE: Duration = Duration::from_millis(500);
/// How often a waiting caller looks at its ticket.
const POLL: Duration = Duration::from_millis(10);

// ponytail: a running request is never pre-empted by a higher-priority one (it stops only on its
// own cancel): a preview decode runs to its next stage check (~30 ms), a develop (~430 ms) is
// abandoned by killing the helper (+~70 ms respawn). One thumbnail helper serves the whole
// library; run two or three if RAW-heavy folders thumbnail too slowly.

static VIEWER: Hub = Hub::new();
static THUMBS: Hub = Hub::new();

fn hub(slot: Slot) -> &'static Hub {
    match slot {
        Slot::Viewer => &VIEWER,
        Slot::Thumbs => &THUMBS,
    }
}

/// Stops and reaps both helper processes, if any. Never waits for an in-flight request: the
/// child is killed under its own lock, the request then fails.
pub fn shutdown() {
    VIEWER.stop();
    THUMBS.stop();
}

/// PID of the viewer helper (`None` before the first RAW or after a crash).
pub fn helper_pid() -> Option<u32> {
    VIEWER.pid()
}

/// PID of the library-thumbnail helper.
pub fn thumb_helper_pid() -> Option<u32> {
    THUMBS.pid()
}

// --- Public client entry points ---

/// Opens a RAW file through the helper process: returns header, EXIF metadata, and embedded
/// preview (or direct develop when `allow_develop` is true and no ≥ 640 px preview exists).
pub fn open(
    path: &Path,
    room: (u32, u32),
    allow_develop: bool,
    ticket: &Ticket,
) -> Result<OpenReply, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    let can_exceed = allow_develop
        || u64::from(room.0) * u64::from(room.1) * 4 > super::inline_pixel_limit() as u64;
    let temp = temp_file(can_exceed);
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_OPEN);
    enc.path(path);
    enc.u32(room.0);
    enc.u32(room.1);
    enc.u8(if allow_develop { FLAG_ALLOW_DEVELOP } else { 0 });
    enc.path(temp_path(&temp));
    let timeout = request_timeout(if allow_develop {
        DEFAULT_FULL_TIMEOUT
    } else {
        DEFAULT_OPEN_TIMEOUT
    });
    let resp = round_trip(
        Slot::Viewer,
        if allow_develop {
            PRIO_CURRENT
        } else {
            PRIO_NEIGHBOUR
        },
        req_id,
        &enc.buf,
        temp_path(&temp),
        timeout,
        ticket,
    )?;
    let header = resp
        .header
        .ok_or_else(|| Error::Damaged("missing RAW header".into()))?;
    let meta = resp.meta.unwrap_or_default();
    let pixels = resp.pixels.map(|(stage, rgba)| match stage {
        STAGE_FULL => OpenPixels::Full(rgba),
        _ => OpenPixels::Screen(rgba),
    });
    Ok(OpenReply {
        header,
        meta,
        pixels,
    })
}

/// Extracts a library thumbnail for a RAW file through the helper process (embedded preview only,
/// never full develop; returns `Error::Unsupported` when no usable preview exists).
pub fn thumb(path: &Path, side: u32, ticket: &Ticket) -> Result<Rgba, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    // A tile is at most `side` x `side`: always inline, never a temp file.
    let temp = None;
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_OPEN);
    enc.path(path);
    enc.u32(side);
    enc.u32(side);
    enc.u8(FLAG_THUMB_ONLY);
    enc.path(temp_path(&temp));
    let timeout = request_timeout(DEFAULT_OPEN_TIMEOUT);
    let resp = round_trip(
        Slot::Thumbs,
        PRIO_CURRENT,
        req_id,
        &enc.buf,
        temp_path(&temp),
        timeout,
        ticket,
    )?;
    resp.pixels
        .map(|(_, rgba)| rgba)
        .ok_or_else(|| Error::Unsupported("raw".into()))
}

/// Runs a full (or half-size for ≥ 45 MP) RAW develop through the helper process.
pub fn full(path: &Path, ticket: &Ticket) -> Result<Rgba, Error> {
    if ticket.cancelled() {
        return Err(Error::Io("cancelled".into()));
    }
    let req_id = NEXT_REQ.fetch_add(1, Ordering::Relaxed);
    let temp = temp_file(true);
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(OP_FULL);
    enc.path(path);
    enc.path(temp_path(&temp));
    let timeout = request_timeout(DEFAULT_FULL_TIMEOUT);
    let resp = round_trip(
        Slot::Viewer,
        PRIO_CURRENT,
        req_id,
        &enc.buf,
        temp_path(&temp),
        timeout,
        ticket,
    )?;
    resp.pixels
        .map(|(_, rgba)| rgba)
        .ok_or_else(|| Error::Damaged("RAW develop produced no image".into()))
}

// --- One helper: turn-taking, spawn, exchange ---

/// A helper's shared state. The `Client` is taken out of it for the duration of a request, so
/// nothing holds the lock while a decode runs.
struct Hub {
    state: Mutex<State>,
    turn: Condvar,
}

struct State {
    idle: Option<Client>,
    /// The running child, also while its client is out on a request (for `stop` and `pid`).
    child: Option<Arc<Mutex<Child>>>,
    busy: bool,
    /// (priority, arrival) of every caller waiting for its turn.
    queue: Vec<(u8, u64)>,
    arrivals: u64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    const fn new() -> Self {
        Hub {
            state: Mutex::new(State {
                idle: None,
                child: None,
                busy: false,
                queue: Vec::new(),
                arrivals: 0,
            }),
            turn: Condvar::new(),
        }
    }

    fn pid(&self) -> Option<u32> {
        let child = lock(&self.state).child.clone()?;
        let id = lock(&child).id();
        Some(id)
    }

    fn stop(&self) {
        let (idle, child) = {
            let mut st = lock(&self.state);
            (st.idle.take(), st.child.take())
        };
        drop(idle);
        if let Some(child) = child {
            let mut c = lock(&child);
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Waits for this caller's turn (highest priority first, then arrival), leaving the queue as
    /// soon as `ticket` is cancelled. Returns the helper to use, spawned on first need.
    fn acquire(&self, prio: u8, ticket: &Ticket) -> Result<Client, Error> {
        let mut st = lock(&self.state);
        st.arrivals += 1;
        let me = (prio, st.arrivals);
        st.queue.push(me);
        loop {
            let cancelled = ticket.cancelled();
            let first = st.queue.iter().min() == Some(&me);
            if cancelled || (first && !st.busy) {
                st.queue.retain(|q| *q != me);
                if cancelled {
                    self.turn.notify_all();
                    return Err(Error::Io("cancelled".into()));
                }
                break;
            }
            st = self
                .turn
                .wait_timeout(st, POLL)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        st.busy = true;
        // A helper that was idle past its exit time is gone: drop it, spawn a fresh one.
        let idle = st
            .idle
            .take()
            .filter(|c| c.last_used.elapsed() < idle_exit());
        drop(st);
        match idle {
            Some(c) => Ok(c),
            None => self.spawn().inspect_err(|_| self.release(None)),
        }
    }

    fn spawn(&self) -> Result<Client, Error> {
        let client = Client::spawn()?;
        lock(&self.state).child = Some(Arc::clone(&client.child));
        Ok(client)
    }

    /// Ends this caller's turn; `None` when the helper was killed.
    fn release(&self, client: Option<Client>) {
        let mut st = lock(&self.state);
        st.busy = false;
        match client {
            Some(mut c) => {
                c.last_used = Instant::now();
                st.idle = Some(c);
            }
            None => st.child = None,
        }
        drop(st);
        self.turn.notify_all();
    }
}

enum Outcome {
    Frame(Vec<u8>),
    /// The helper confirmed a cancel (it is still alive and warm).
    Cancelled,
    Timeout,
    Dead,
    /// Cancelled while developing: the helper was not worth waiting for.
    Abandon,
    /// The helper is a different build than this app.
    Mismatch,
}

fn round_trip(
    slot: Slot,
    prio: u8,
    req_id: u64,
    payload: &[u8],
    temp_path: &Path,
    timeout: Duration,
    ticket: &Ticket,
) -> Result<DecodedResponse, Error> {
    let hub = hub(slot);
    // Twice: an idle helper may have died (or been upgraded) since its last request.
    for _ in 0..2 {
        let mut client = hub.acquire(prio, ticket)?;
        // An idle helper may be exiting on its own (idle timeout) just as this request arrives.
        let maybe_exiting = client.last_used.elapsed() > idle_exit() / 2;
        if client.send(payload).is_err() {
            client.kill_and_reap();
            hub.release(None);
            continue;
        }
        match client.wait(req_id, timeout, ticket) {
            Outcome::Frame(frame) => {
                hub.release(Some(client));
                return decode_response(req_id, &frame, temp_path);
            }
            Outcome::Cancelled => {
                hub.release(Some(client));
                return Err(Error::Io("cancelled".into()));
            }
            Outcome::Timeout => {
                client.kill_and_reap();
                hub.release(None);
                return Err(Error::Damaged("RAW decode timed out".into()));
            }
            Outcome::Abandon => {
                client.kill_and_reap();
                hub.release(None);
                return Err(Error::Io("cancelled".into()));
            }
            Outcome::Dead if maybe_exiting => {
                client.kill_and_reap();
                hub.release(None);
            }
            Outcome::Dead => {
                // Crashed (SIGSEGV, OOM abort, ...): the next request spawns a fresh helper.
                client.kill_and_reap();
                hub.release(None);
                return Err(Error::Damaged("corrupt or unsupported RAW file".into()));
            }
            Outcome::Mismatch => {
                client.kill_and_reap();
                hub.release(None);
            }
        }
    }
    Err(Error::Io("RAW helper unavailable".into()))
}

struct Client {
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Result<Vec<u8>, Error>>,
    /// The first frame of a fresh helper is its version hello.
    hello_pending: bool,
    /// When it last finished a request (or was spawned): the idle exit is measured from here.
    last_used: Instant,
    #[cfg(windows)]
    _job: Option<WinJob>,
}

impl Client {
    fn spawn() -> Result<Client, Error> {
        // First helper of this run: also clears the files a killed earlier run left behind.
        let _ = super::guard::private_dir();
        let (exe, args) = resolve_command()?;
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for name in HELPER_ENV.iter().chain(HELPER_HOOKS) {
            if let Some(v) = std::env::var_os(name) {
                cmd.env(name, v);
            }
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| Error::Io(format!("spawning RAW helper: {e}")))?;

        #[cfg(windows)]
        let _job = WinJob::assign(&child, super::mem_limit_bytes());
        #[cfg(windows)]
        if _job.is_none() {
            super::guard::warn_no_job();
        }

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Io("RAW helper stdin missing".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Io("RAW helper stdout missing".into()))?;

        let (tx, rx) = mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("lucidra-raw-read".into())
            .spawn(move || {
                let mut r = BufReader::new(stdout);
                loop {
                    match read_frame(&mut r) {
                        Ok(Some(frame)) => {
                            if tx.send(Ok(frame)).is_err() {
                                break;
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            break;
                        }
                    }
                }
            });

        Ok(Client {
            child: Arc::new(Mutex::new(child)),
            stdin: Some(stdin),
            rx,
            hello_pending: true,
            last_used: Instant::now(),
            #[cfg(windows)]
            _job,
        })
    }

    fn send(&mut self, payload: &[u8]) -> Result<(), Error> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| Error::Damaged("RAW helper closed".into()))?;
        write_frame(stdin, payload).map_err(|_| Error::Damaged("RAW helper exited".into()))
    }

    /// Waits for the reply to `req_id`: forwards a cancel once, and gives up on timeout or when a
    /// cancelled helper does not stop within [`CANCEL_GRACE`].
    fn wait(&mut self, req_id: u64, timeout: Duration, ticket: &Ticket) -> Outcome {
        let started = Instant::now();
        let mut cancelled_at: Option<Instant> = None;
        let mut developing = false;
        loop {
            if developing && ticket.cancelled() {
                return Outcome::Abandon;
            }
            if cancelled_at.is_none() && ticket.cancelled() {
                let mut enc = Encoder::new();
                enc.u64(0);
                enc.u8(OP_CANCEL);
                enc.u64(req_id);
                let _ = self.send(&enc.buf);
                cancelled_at = Some(Instant::now());
            }
            if started.elapsed() >= timeout
                || cancelled_at.is_some_and(|t| t.elapsed() > CANCEL_GRACE)
            {
                return Outcome::Timeout;
            }
            match self.rx.recv_timeout(POLL) {
                Ok(Ok(frame)) => {
                    if self.hello_pending {
                        self.hello_pending = false;
                        if !is_current_hello(&frame) {
                            return Outcome::Mismatch;
                        }
                        continue;
                    }
                    if is_developing(&frame, req_id) {
                        developing = true;
                        continue;
                    }
                    return if cancelled_at.is_some() {
                        Outcome::Cancelled
                    } else {
                        Outcome::Frame(frame)
                    };
                }
                Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => return Outcome::Dead,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }

    fn kill_and_reap(&mut self) {
        // Close stdin first, then force-kill and wait so no zombie remains.
        self.stdin.take();
        let mut c = lock(&self.child);
        let _ = c.kill();
        let _ = c.wait();
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Graceful EOF first: helper exits cleanly on stdin close.
        self.stdin.take();
        let deadline = Instant::now() + Duration::from_millis(200);
        loop {
            let mut c = lock(&self.child);
            match c.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => {
                    drop(c);
                    std::thread::sleep(Duration::from_millis(5));
                }
                _ => {
                    let _ = c.kill();
                    let _ = c.wait();
                    return;
                }
            }
        }
    }
}
