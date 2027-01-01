// SPDX-License-Identifier: GPL-3.0-or-later
//! Frame grabs for the library's video thumbnails (docs/specs/video-thumbnails.md, AC-VT-3 and
//! AC-VT-4): [`frames`] opens a film in a headless, reused mpv handle ([`session`], [`idle`]),
//! seeks to 10 % (then 25 %, 50 %), saves each frame as a JPEG in a scratch folder and hands its
//! bytes to the caller, until the caller says the frame is good.
//!
//! This is the ENGINE: it runs in the process that calls it, so only the helper process (ADR 0018,
//! [`child`], `nyra --grab-helper`) and the tests call it. The app calls [`child::frames`], the
//! same contract through that process, so libmpv never loads into the app. Bounded everywhere: a
//! 5 s [`TIMEOUT`] per film, a [`MAX_FRAME`] cap on a frame's bytes, and a film that does not play
//! is [`Fail`], never a hang. libmpv missing: [`Fail::NoLibrary`] at once, for the rest of the run.
pub mod child;
pub(in crate::mpv) mod hang;
mod idle;
pub(in crate::mpv) mod session;
#[cfg(test)]
mod tests;

use std::ffi::{CStr, CString};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use self::session::{Ev, Session};
use super::{library, path_c};
pub use child::serve;

/// A grab's whole budget, from the film's load to its last frame.
pub const TIMEOUT: Duration = Duration::from_secs(5);
/// A seek preview's whole budget, and so the cap on what an exact seek decodes: at about 35 ms a
/// second of 4K H.264 (20 threads, docs/perf.md) it reaches some 60 s past a keyframe.
pub const PREVIEW_TIMEOUT: Duration = Duration::from_secs(3);
/// A frame's JPEG larger than this is refused (a 8K frame at quality 85 is about 3 MB).
pub const MAX_FRAME: u64 = 16 << 20;
/// How often a wait looks at the cancel flag (events wake it at once).
const SLICE: Duration = Duration::from_millis(100);
/// Where in the film the frames are taken, as shares of its length: 10 %, then 25 %, then 50 %.
const SHARES: [f64; 3] = [0.10, 0.25, 0.50];

/// libmpv would not load or start: no grab tries again this run (no retries, no noise).
static UNAVAILABLE: AtomicBool = AtomicBool::new(false);

/// Why no frame was handed over. `Cancelled` and `Stuck` are not final: the film is asked again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fail {
    /// No libmpv on this machine (or it would not start): the placeholder stays.
    NoLibrary,
    /// Not a regular, non-empty file (a 0-byte file, a folder, a pipe, gone).
    NotAFile,
    /// mpv could not play it, or it has no picture (truncated, audio only, a codec mpv lacks).
    Unplayable,
    /// It did not finish within [`TIMEOUT`].
    Timeout,
    /// The caller cancelled (the tile scrolled away): not final, asked again on return.
    Cancelled,
    /// No helper process could start or be understood just now (a spawn error, a version
    /// mismatch twice): not final for the film, but callers that retry count it (previews give up
    /// after three), so a broken install is not asked again on every hover.
    Unavailable,
    /// Too much work is stuck (handles that will not close, a drive that will not answer): not
    /// final, the film is asked again later.
    Stuck,
}

/// The two clocks of a grab, apart from the constants (the tests shorten them).
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The grab's whole budget.
    pub timeout: Duration,
    /// How long a handle waits for the next grab before it is freed.
    pub idle_for: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            timeout: TIMEOUT,
            idle_for: idle::IDLE_FOR,
        }
    }
}

/// Idle handles kept for the next grab (the tests and the perf numbers read it).
pub fn idle_handles() -> usize {
    idle::count()
}

/// Takes frames of the film at `path` IN THIS PROCESS (the helper's engine, and the tests': the app
/// goes through [`child::frames`], which keeps libmpv out of the app). Gives each one's JPEG bytes to `accept`, at 10 %, 25 %
/// and 50 % of its length in turn, until `accept` returns `true` (or the three are used).
/// `scratch` is a folder for the JPEG files mpv writes (made if missing; each is removed at
/// once). `cancelled` is looked at between steps and while waiting. Blocking: pool threads only.
pub fn frames(
    path: &Path,
    scratch: &Path,
    cancelled: &dyn Fn() -> bool,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), Fail> {
    frames_within(path, scratch, Limits::default(), cancelled, accept)
}

/// [`frames`] with its clocks given.
pub fn frames_within(
    path: &Path,
    scratch: &Path,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), Fail> {
    on_film(path, limits, cancelled, |s, deadline| {
        run(s, path, scratch, deadline, cancelled, accept)
    })
}

/// One frame of the film at `path`, at `secs` (clamped into the film), as JPEG bytes: the scrubber's
/// seek preview (docs/specs/seek-previews.md). The same handle, limits and failures as [`frames`];
/// the seek is exact (decoded from the keyframe before `secs`, on every core): a keyframe seek shows
/// the keyframe's picture, which in a screen recording can be another page altogether.
pub fn frame_at_within(
    path: &Path,
    scratch: &Path,
    secs: f64,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Fail> {
    on_film(path, limits, cancelled, |s, deadline| {
        run_at(s, path, scratch, secs, deadline, cancelled)
    })
}

/// Checks the film, takes (or makes) a handle, runs `work` on it within the grab's deadline and
/// puts the handle back (or frees it): what every grab shares.
fn on_film<T>(
    path: &Path,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
    work: impl FnOnce(&mut Session, Instant) -> Result<T, Fail>,
) -> Result<T, Fail> {
    if UNAVAILABLE.load(Ordering::Relaxed) {
        return Err(Fail::NoLibrary);
    }
    let deadline = Instant::now() + limits.timeout;
    // (mpv would block on a pipe, or play a folder as a playlist: only a regular file goes in)
    regular_file(path, deadline)?;
    // (a deadline already gone, e.g. a zero timeout whose file check still answered in time, takes
    // no handle: it would only be thrown away at the first wait)
    if Instant::now() >= deadline {
        return Err(Fail::Timeout);
    }
    if cancelled() {
        return Err(Fail::Cancelled);
    }
    let mut session = match idle::take() {
        Some(s) => s,
        None => {
            if hang::stuck() >= hang::MAX_STUCK {
                return Err(Fail::Stuck);
            }
            if library().is_err() {
                UNAVAILABLE.store(true, Ordering::Relaxed);
                return Err(Fail::NoLibrary);
            }
            match Session::new() {
                Ok(s) => s,
                Err(_) => {
                    UNAVAILABLE.store(true, Ordering::Relaxed);
                    return Err(Fail::NoLibrary);
                }
            }
        }
    };
    let mut result = work(&mut session, deadline);
    // (a wait that overran the deadline can still hand back its last event as success: a grab
    // that ends past its deadline is a timeout, whatever it produced)
    if result.is_ok() && Instant::now() >= deadline {
        result = Err(Fail::Timeout);
    }
    // a handle that finished cleanly (or whose film merely did not play) is stopped and kept; one
    // that timed out, or would not stop within a moment, is freed on a reaper thread
    match result {
        Err(Fail::Timeout) => session.discard(),
        _ if stop(&mut session) => {
            // (mpv is idle: no frame file will be written any more)
            session.sweep();
            idle::give_for(session, limits.idle_for)
        }
        _ => session.discard(),
    }
    result
}

/// Whether `path` is a non-empty regular file, asked inside the grab's deadline: a `stat` on a hung
/// share can block for minutes, so it runs on a thread of its own that is left behind (and counted
/// as stuck) when the deadline passes.
fn regular_file(path: &Path, deadline: Instant) -> Result<(), Fail> {
    let (to, from) = std::sync::mpsc::channel();
    let owned = path.to_path_buf();
    let token = hang::begin();
    let spawned = std::thread::Builder::new()
        .name("lucidra-grab-stat".into())
        .spawn(move || {
            let _ = to.send(std::fs::metadata(owned));
            drop(token);
        });
    let found = match spawned {
        Ok(_) => from
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| Fail::Timeout)?,
        // (no thread to spare: ask here, unbounded; the OS is out of threads anyway)
        Err(_) => std::fs::metadata(path),
    };
    match found {
        Ok(m) if m.is_file() && m.len() > 0 => Ok(()),
        _ => Err(Fail::NotAFile),
    }
}

/// Loads the film into `s` and waits for its first frame (paused), with the scratch folder made.
/// `threads` is the decoder's (`0`: one per core).
fn open(
    s: &mut Session,
    threads: &CStr,
    path: &Path,
    scratch: &Path,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Fail> {
    // (events left from an earlier film)
    while s.wait(0.0) != Ev::None {}
    // (the handle is shared by both kinds of grab: each sets its own before the load)
    s.ask(&[c"set", c"vd-lavc-threads", threads]);
    let file = path_c(path);
    let load = s.load(&file);
    pump(s, deadline, cancelled, |ev| match ev {
        Ev::FileLoaded => Flow::Done,
        Ev::EndFile { .. } | Ev::Shutdown => Flow::Fail(Fail::Unplayable),
        Ev::Reply { id, error } if id == load && error < 0 => Flow::Fail(Fail::Unplayable),
        _ => Flow::Go,
    })?;
    // the first frame is up (paused): seeks before it would race it
    pump(s, deadline, cancelled, |ev| match ev {
        Ev::Restart => Flow::Done,
        Ev::EndFile { .. } | Ev::Shutdown => Flow::Fail(Fail::Unplayable),
        _ => Flow::Go,
    })?;
    std::fs::create_dir_all(scratch).map_err(|_| Fail::Unplayable)
}

/// What one grab does on `session` (loaded fresh, stopped by the caller).
fn run(
    s: &mut Session,
    path: &Path,
    scratch: &Path,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), Fail> {
    // (thumbnails: one decode thread, three films at once, little memory)
    open(s, c"1", path, scratch, deadline, cancelled)?;
    // no length known (a stream that does not say): the first frame is all there is
    let Some(times) = s.duration().map(positions) else {
        screenshot(s, scratch, deadline, cancelled).map(|bytes| {
            accept(&bytes);
        })?;
        return Ok(());
    };
    for t in times {
        seek(s, t, "absolute+exact", deadline, cancelled)?;
        let bytes = screenshot(s, scratch, deadline, cancelled)?;
        if accept(&bytes) {
            break;
        }
    }
    Ok(())
}

/// One frame at `secs` (a stream of unknown length gives its first frame).
fn run_at(
    s: &mut Session,
    path: &Path,
    scratch: &Path,
    secs: f64,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Fail> {
    // (one preview at a time, the pointer waiting: every core)
    open(s, c"0", path, scratch, deadline, cancelled)?;
    if let Some(d) = s.duration() {
        let to = secs.clamp(0.0, (d - 0.1).max(0.0));
        seek(s, to, "absolute+exact", deadline, cancelled)?;
    }
    screenshot(s, scratch, deadline, cancelled)
}

/// The seconds to try: 10 % of the length (1 s for a film under 10 s, but never past its middle),
/// then 25 % and 50 %.
fn positions(duration: f64) -> Vec<f64> {
    let first = match duration < 10.0 {
        true => 1.0f64.min(duration * 0.5),
        false => duration * SHARES[0],
    };
    [first, duration * SHARES[1], duration * SHARES[2]]
        .into_iter()
        .map(|t| (t * 1000.0).round() / 1000.0)
        .collect()
}

fn seek(
    s: &mut Session,
    secs: f64,
    mode: &str,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<(), Fail> {
    let at = CString::new(format!("{secs:.3}")).unwrap_or_default();
    let mode = CString::new(mode).unwrap_or_default();
    let id = s.ask(&[c"seek", &at, &mode]);
    let mut replied = false;
    pump(s, deadline, cancelled, |ev| match ev {
        Ev::Reply { id: r, error } if r == id => match error < 0 {
            true => Flow::Fail(Fail::Unplayable),
            false => {
                replied = true;
                Flow::Go
            }
        },
        Ev::Restart if replied => Flow::Done,
        Ev::EndFile { .. } | Ev::Shutdown => Flow::Fail(Fail::Unplayable),
        _ => Flow::Go,
    })
}

/// A fresh name for a frame file: `<scratch>/<this process, unpredictably named>/<random>.tmp.jpg`.
/// The folder is made for this process alone (owner only, mode 0700 on Unix) so nobody else can plant a
/// link at a name mpv will write to (mpv follows links); `.jpg` is what tells mpv the format.
// ponytail: the names come from `random_u64` (std's randomly keyed hasher plus the clock), enough
// to be unguessable from outside; a CSPRNG (getrandom) if a frame file ever holds more than a
// thumbnail.
/// The per-process folder [`frame_path`] last made.
static MADE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Removes this process's (empty) frame folder: the helper's tidying when it exits by itself. A
/// killed helper's empty folder is swept by the cache trim.
pub(crate) fn remove_scratch_folder() {
    if let Some(dir) = MADE.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = std::fs::remove_dir(dir);
    }
}

fn frame_path(scratch: &Path) -> Option<PathBuf> {
    static DIR: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let random = lucidra_core::helper::guard::random_u64;
    let dir =
        scratch.join(DIR.get_or_init(|| format!("p{}-{:016x}", std::process::id(), random())));
    let mut made = std::fs::DirBuilder::new();
    made.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut made, 0o700);
    made.create(&dir).ok()?;
    *MADE.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.clone());
    Some(dir.join(format!("{:016x}.tmp.jpg", random())))
}

/// Saves the shown frame as a JPEG in `scratch`, reads it (capped), removes it.
// ponytail: the frame makes a JPEG round trip (mpv encodes, the caller decodes it DCT-scaled to
// 320 px); `screenshot-raw` through `mpv_command_node` would skip both. Not worth the node
// plumbing before a number says so (docs/perf.md "Video thumbnails").
fn screenshot(
    s: &mut Session,
    scratch: &Path,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Fail> {
    let file = frame_path(scratch).ok_or(Fail::Unplayable)?;
    let name = path_c(&file);
    s.track(&file);
    let id = s.ask(&[c"screenshot-to-file", &name, c"video"]);
    let done = pump(s, deadline, cancelled, |ev| match ev {
        // (no picture to save: an audio-only file)
        Ev::Reply { id: r, error } if r == id => match error < 0 {
            true => Flow::Fail(Fail::Unplayable),
            false => Flow::Done,
        },
        Ev::EndFile { .. } | Ev::Shutdown => Flow::Fail(Fail::Unplayable),
        _ => Flow::Go,
    });
    // a grab that gave up (cancelled, timed out) leaves mpv with the screenshot still to write:
    // wait a moment for its answer, or the file appears after the delete below
    let answered = done.is_ok() || settle(s, id);
    let read = done.and_then(|()| {
        let mut bytes = Vec::new();
        std::fs::File::open(&file)
            .and_then(|f| f.take(MAX_FRAME + 1).read_to_end(&mut bytes))
            .map_err(|_| Fail::Unplayable)?;
        (bytes.len() as u64 <= MAX_FRAME)
            .then_some(bytes)
            .ok_or(Fail::Unplayable)
    });
    let _ = std::fs::remove_file(&file);
    if answered {
        s.forget(&file);
    }
    read
}

/// How long a gave-up screenshot may take to be answered before it is left to the handle's sweep.
const SETTLE: Duration = Duration::from_millis(500);

/// Waits (bounded, ignoring the cancel flag) for the answer to command `id`; `false` if none came.
fn settle(s: &mut Session, id: u64) -> bool {
    let end = Instant::now() + SETTLE;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        match s.wait(left.as_secs_f64()) {
            Ev::Reply { id: r, .. } if r == id => return true,
            Ev::Shutdown => return false,
            _ => {}
        }
    }
}

/// Stops the film (releases its file) and waits a moment for mpv to say so; `false` if it did
/// not (the handle is then freed, not reused).
fn stop(s: &mut Session) -> bool {
    if !s.busy() {
        return true;
    }
    s.ask(&[c"stop"]);
    let end = Instant::now() + Duration::from_millis(500);
    while s.busy() {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() || s.wait(left.as_secs_f64()) == Ev::Shutdown {
            return false;
        }
    }
    true
}

enum Flow {
    Go,
    Done,
    Fail(Fail),
}

/// Reads events until `on` says done or failed, the deadline passes or `cancelled`.
fn pump(
    s: &Session,
    deadline: Instant,
    cancelled: &dyn Fn() -> bool,
    mut on: impl FnMut(Ev) -> Flow,
) -> Result<(), Fail> {
    loop {
        if cancelled() {
            return Err(Fail::Cancelled);
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Fail::Timeout);
        }
        match on(s.wait(left.min(SLICE).as_secs_f64())) {
            Flow::Go => {}
            Flow::Done => return Ok(()),
            Flow::Fail(f) => return Err(f),
        }
    }
}
