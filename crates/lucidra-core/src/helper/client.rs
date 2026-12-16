// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's side of a helper: the lazily spawned child and the requests sent to it.
//!
//! A [`Hub`] owns ONE child that runs ONE request at a time; waiting callers queue by priority and
//! leave the queue when their ticket is cancelled. A cancelled in-flight request gets a Cancel frame
//! (the child stops between stages and stays warm), except after its "unstoppable" notice, where the
//! child is killed at once. The child is also killed on timeout or crash, and it exits on its own
//! when idle. What a request means is the job's: it passes the payload and reads the reply.
use std::ffi::OsString;
use std::io::BufReader;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::wire::{self, read_frame, write_frame};

/// How a job's helper is started and recognised.
pub struct Spec {
    /// For messages ("RAW", "frame grab").
    pub name: &'static str,
    /// The child's executable and arguments (the app itself with its hidden subcommand).
    pub command: fn() -> std::io::Result<(PathBuf, Vec<String>)>,
    /// The child's whole environment (it starts with none).
    pub env: fn() -> Vec<(OsString, OsString)>,
    /// The hello frame a helper of THIS build sends first.
    pub hello: fn() -> Vec<u8>,
    /// Memory cap for the child (the Windows job's limit).
    pub mem_limit: fn() -> u64,
    /// How long an idle child lives (it exits by itself; the hub then spawns a new one).
    pub idle_exit: fn() -> Duration,
    /// The largest frame the child may send.
    pub max_frame: usize,
    /// Runs before every spawn (the job's own housekeeping).
    pub prepare: fn(),
}

/// Why a request got no reply frame.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The caller's ticket was cancelled (the child may have been killed).
    Cancelled,
    /// No reply within the timeout: the child was killed.
    Timeout,
    /// The child died on this request (a crash, an abort, over its memory cap).
    Dead,
    /// The child was stopped under this request ([`Hub::stop`], a shutdown): not the request's
    /// fault, never a verdict on its input.
    Stopped,
    /// No child could be started or understood.
    Unavailable(String),
}

/// Asked of a final frame: `true` retires the child.
pub type Retire<'a> = dyn Fn(&[u8]) -> bool + 'a;

/// Gets the bytes of each part frame; `false` stops the rest of the request.
pub type Part<'a> = dyn FnMut(&[u8]) -> bool + 'a;

/// Queue priority inside a hub (0 first).
pub type Priority = u8;
/// How long a cancelled in-flight request may take to stop before its child is killed.
const CANCEL_GRACE: Duration = Duration::from_millis(500);
/// How often a waiting caller looks at its ticket.
const POLL: Duration = Duration::from_millis(10);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A child's shared state. The `Client` is taken out of it for the duration of a request, so
/// nothing holds the lock while the child works.
pub struct Hub {
    state: Mutex<State>,
    turn: Condvar,
}

struct State {
    idle: Option<Client>,
    /// The running child, also while its client is out on a request (for `stop` and `pid`).
    child: Option<Arc<Mutex<Child>>>,
    busy: bool,
    /// (priority, arrival) of every caller waiting for its turn.
    queue: Vec<(Priority, u64)>,
    arrivals: u64,
    /// Counts [`Hub::stop`] calls: a request whose child died while this moved was stopped, not
    /// crashed.
    stops: u64,
}

/// What a request asks of the hub.
pub struct Request<'a> {
    pub id: u64,
    pub priority: Priority,
    pub payload: &'a [u8],
    pub timeout: Duration,
    /// True once the caller wants out.
    pub cancelled: &'a dyn Fn() -> bool,
    /// Asked of the final frame: `true` retires the child (killed before the next caller's turn,
    /// the frame still returned), for a reply that says the child is unfit to go on.
    pub retire: Option<&'a Retire<'a>>,
}

impl Hub {
    pub const fn new() -> Self {
        Hub {
            state: Mutex::new(State {
                idle: None,
                child: None,
                busy: false,
                queue: Vec::new(),
                arrivals: 0,
                stops: 0,
            }),
            turn: Condvar::new(),
        }
    }

    pub fn pid(&self) -> Option<u32> {
        let child = lock(&self.state).child.clone()?;
        let id = lock(&child).id();
        Some(id)
    }

    /// Callers using or waiting for this child (a pool sends work to the least loaded hub).
    pub fn load(&self) -> usize {
        let st = lock(&self.state);
        st.queue.len() + usize::from(st.busy)
    }

    /// Kills and reaps the child, if any. Never waits for an in-flight request: the child is killed
    /// under its own lock, the request then fails.
    pub fn stop(&self) {
        let (idle, child) = {
            let mut st = lock(&self.state);
            st.stops += 1;
            (st.idle.take(), st.child.take())
        };
        drop(idle);
        if let Some(child) = child {
            let mut c = lock(&child);
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    /// Sends `req` to the child and returns its final reply frame. `part` gets every
    /// [`wire::part_frame`]'s bytes first and may return `false` to stop the rest (the child is
    /// asked to cancel and its final frame is still returned).
    pub fn call(
        &self,
        spec: &Spec,
        req: &Request<'_>,
        mut part: Option<&mut Part<'_>>,
    ) -> Result<Vec<u8>, Failure> {
        // Twice: an idle child may have died (or been upgraded) since its last request.
        for _ in 0..2 {
            let (mut client, stops) = self.acquire(spec, req)?;
            // An idle child may be exiting on its own (idle timeout) just as this request arrives.
            let maybe_exiting = client.last_used.elapsed() > (spec.idle_exit)() / 2;
            if client.send(spec, req.payload).is_err() {
                client.kill_and_reap();
                self.release(None);
                continue;
            }
            let reborrow = part
                .as_mut()
                .map(|p| &mut **p as &mut dyn FnMut(&[u8]) -> bool);
            match client.wait(spec, req, reborrow) {
                Outcome::Frame(frame) => {
                    if req.retire.is_some_and(|r| r(&frame)) {
                        // (before the turn passes: nobody queued behind gets this child)
                        client.kill_and_reap();
                        self.release(None);
                    } else {
                        self.release(Some(client));
                    }
                    return Ok(frame);
                }
                Outcome::Cancelled => {
                    self.release(Some(client));
                    return Err(Failure::Cancelled);
                }
                Outcome::Timeout => {
                    client.kill_and_reap();
                    self.release(None);
                    return Err(Failure::Timeout);
                }
                Outcome::Abandon => {
                    client.kill_and_reap();
                    self.release(None);
                    return Err(Failure::Cancelled);
                }
                Outcome::Dead if maybe_exiting => {
                    client.kill_and_reap();
                    self.release(None);
                }
                Outcome::Dead => {
                    // Crashed (SIGSEGV, OOM abort, ...): the next request spawns a fresh child.
                    client.kill_and_reap();
                    self.release(None);
                    if lock(&self.state).stops != stops {
                        return Err(Failure::Stopped);
                    }
                    return Err(Failure::Dead);
                }
                Outcome::Mismatch => {
                    client.kill_and_reap();
                    self.release(None);
                }
            }
        }
        Err(Failure::Unavailable(format!(
            "{} helper unavailable",
            spec.name
        )))
    }

    /// Waits for this caller's turn (highest priority first, then arrival), leaving the queue as
    /// soon as the request is cancelled. Returns the child to use, spawned on first need.
    fn acquire(&self, spec: &Spec, req: &Request<'_>) -> Result<(Client, u64), Failure> {
        let mut st = lock(&self.state);
        st.arrivals += 1;
        let me = (req.priority, st.arrivals);
        st.queue.push(me);
        loop {
            let cancelled = (req.cancelled)();
            let first = st.queue.iter().min() == Some(&me);
            if cancelled || (first && !st.busy) {
                st.queue.retain(|q| *q != me);
                if cancelled {
                    self.turn.notify_all();
                    return Err(Failure::Cancelled);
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
        let stops = st.stops;
        // A child that was idle past its exit time is gone: drop it, spawn a fresh one.
        let idle_exit = (spec.idle_exit)();
        let idle = st.idle.take().filter(|c| c.last_used.elapsed() < idle_exit);
        drop(st);
        match idle {
            Some(c) => Ok((c, stops)),
            None => self
                .spawn(spec)
                .map(|c| (c, stops))
                .inspect_err(|_| self.release(None)),
        }
    }

    fn spawn(&self, spec: &Spec) -> Result<Client, Failure> {
        let client = Client::spawn(spec)?;
        lock(&self.state).child = Some(Arc::clone(&client.child));
        Ok(client)
    }

    /// Ends this caller's turn; `None` when the child was killed.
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

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

enum Outcome {
    Frame(Vec<u8>),
    /// The child confirmed a cancel (it is still alive and warm).
    Cancelled,
    Timeout,
    Dead,
    /// Cancelled in an unstoppable stage: the child was not worth waiting for.
    Abandon,
    /// The child is a different build than this app.
    Mismatch,
}

struct Client {
    child: Arc<Mutex<Child>>,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<std::io::Result<Vec<u8>>>,
    /// The first frame of a fresh child is its hello.
    hello_pending: bool,
    /// When it last finished a request (or was spawned): the idle exit is measured from here.
    last_used: Instant,
    #[cfg(windows)]
    _job: Option<super::guard::WinJob>,
}

impl Client {
    fn spawn(spec: &Spec) -> Result<Client, Failure> {
        let unavailable = Failure::Unavailable;
        (spec.prepare)();
        let (exe, args) = (spec.command)()
            .map_err(|e| unavailable(format!("spawning {} helper: {e}", spec.name)))?;
        let mut cmd = Command::new(&exe);
        cmd.args(&args)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in (spec.env)() {
            cmd.env(k, v);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| unavailable(format!("spawning {} helper: {e}", spec.name)))?;

        #[cfg(windows)]
        let _job = super::guard::WinJob::assign(&child, (spec.mem_limit)());
        #[cfg(windows)]
        if _job.is_none() {
            super::guard::warn_no_job(spec.name);
        }

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| unavailable(format!("{} helper stdin missing", spec.name)))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| unavailable(format!("{} helper stdout missing", spec.name)))?;

        let (tx, rx) = mpsc::channel();
        let max = spec.max_frame;
        let _ = std::thread::Builder::new()
            .name("lucidra-helper-read".into())
            .spawn(move || {
                let mut r = BufReader::new(stdout);
                loop {
                    match read_frame(&mut r, max) {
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

    fn send(&mut self, _spec: &Spec, payload: &[u8]) -> std::io::Result<()> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| std::io::Error::other("helper closed"))?;
        write_frame(stdin, payload)
    }

    /// Waits for the reply to `req`: forwards a cancel once, and gives up on timeout or when a
    /// cancelled child does not stop within [`CANCEL_GRACE`].
    fn wait(&mut self, spec: &Spec, req: &Request<'_>, mut part: Option<&mut Part<'_>>) -> Outcome {
        let started = Instant::now();
        let mut cancelled_at: Option<Instant> = None;
        // the caller's own `part` callback asked to stop: the final frame is a normal answer
        let mut stopped_by_caller = false;
        let mut unstoppable = false;
        let wants_out = || (req.cancelled)();
        loop {
            if unstoppable && wants_out() {
                return Outcome::Abandon;
            }
            if cancelled_at.is_none() && wants_out() {
                let _ = self.send(spec, &wire::cancel_frame(req.id));
                cancelled_at = Some(Instant::now());
            }
            if started.elapsed() >= req.timeout {
                return Outcome::Timeout;
            }
            // (a cancelled child that will not stop is killed, and it is the caller's cancel that
            // ended the request, not a timeout)
            if cancelled_at.is_some_and(|t| t.elapsed() > CANCEL_GRACE) {
                return Outcome::Abandon;
            }
            match self.rx.recv_timeout(POLL) {
                Ok(Ok(frame)) => {
                    if self.hello_pending {
                        self.hello_pending = false;
                        if frame != (spec.hello)() {
                            return Outcome::Mismatch;
                        }
                        continue;
                    }
                    if frame == wire::unstoppable_frame(req.id) {
                        unstoppable = true;
                        continue;
                    }
                    if let Some(bytes) = wire::part_of(&frame, req.id) {
                        if let Some(cb) = part.as_deref_mut()
                            && !cb(bytes)
                            && cancelled_at.is_none()
                        {
                            let _ = self.send(spec, &wire::cancel_frame(req.id));
                            cancelled_at = Some(Instant::now());
                            stopped_by_caller = true;
                        }
                        continue;
                    }
                    return if cancelled_at.is_some() && !stopped_by_caller {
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
        // Graceful EOF first: the child exits cleanly on stdin close.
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
