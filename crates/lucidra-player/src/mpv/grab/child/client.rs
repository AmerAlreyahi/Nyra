// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's side of the grab helper: a small pool of children, each doing one grab at a time.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use lucidra_core::helper::client::{Failure, Hub, Request, Spec};

use super::super::{Fail, Limits};
use super::codec;

/// Helpers grabbing at once: the three thumbnail threads of the library.
const HUBS: usize = 3;
static POOL: [Hub; HUBS] = [Hub::new(), Hub::new(), Hub::new()];
/// What the app allows a helper beyond the grab's own deadline (the child's reply, its start).
const MARGIN: Duration = Duration::from_millis(1500);
/// Environment the helper gets (it starts with none): where libmpv is found and where temp files go.
const ENV: &[&str] = &[
    "LUCIDRA_LIBMPV",
    "LD_LIBRARY_PATH",
    "DYLD_LIBRARY_PATH",
    "DYLD_FALLBACK_LIBRARY_PATH",
    "PATH",
    "SystemRoot",
    "TMPDIR",
    "TMP",
    "TEMP",
];

static EXEC: Mutex<Option<(PathBuf, Vec<String>)>> = Mutex::new(None);
/// No helper can start or libmpv is missing: no grab tries again this run.
static NO_LIBRARY: AtomicBool = AtomicBool::new(false);
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

static SPEC: Spec = Spec {
    name: "frame grab",
    command,
    env: || {
        ENV.iter()
            .filter_map(|n| Some((OsString::from(n), std::env::var_os(n)?)))
            .collect()
    },
    hello: codec::hello,
    mem_limit: || codec::MEM_LIMIT,
    idle_exit: || codec::IDLE_EXIT,
    max_frame: codec::MAX_FRAME,
    prepare: || {},
};

fn command() -> std::io::Result<(PathBuf, Vec<String>)> {
    if let Some(spec) = EXEC.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Ok(spec.clone());
    }
    Ok((std::env::current_exe()?, vec!["--grab-helper".into()]))
}

/// Starts helpers from `exe args` from now on (the tests point at `lucidra-grab`; the app's default
/// is itself with `--grab-helper`). Stops the running ones.
pub fn set_executable(exe: PathBuf, args: Vec<String>) {
    *EXEC.lock().unwrap_or_else(|e| e.into_inner()) = Some((exe, args));
    NO_LIBRARY.store(false, Ordering::Relaxed);
    shutdown();
}

/// Kills the helpers, if any (the app at exit, tests).
pub fn shutdown() {
    for hub in &POOL {
        hub.stop();
    }
}

/// The running helpers' process ids.
pub fn helper_pids() -> Vec<u32> {
    POOL.iter().filter_map(Hub::pid).collect()
}

/// The same contract as [`super::super::frames`], done by a helper process.
pub fn frames(
    path: &Path,
    scratch: &Path,
    cancelled: &dyn Fn() -> bool,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), Fail> {
    frames_within(path, scratch, Limits::default(), cancelled, accept)
}

/// [`frames`] with its clock given (`limits.idle_for` is the helper's own and is not sent).
pub fn frames_within(
    path: &Path,
    scratch: &Path,
    limits: Limits,
    cancelled: &dyn Fn() -> bool,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> Result<(), Fail> {
    if NO_LIBRARY.load(Ordering::Relaxed) {
        return Err(Fail::NoLibrary);
    }
    if cancelled() {
        return Err(Fail::Cancelled);
    }
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let payload = codec::request(id, path, scratch, limits.timeout);
    let req = Request {
        id,
        priority: 0,
        payload: &payload,
        timeout: limits.timeout + MARGIN,
        cancelled,
        // the child has handles that will not close: a new one starts clean, before anyone queued
        // behind this grab can be given the old one
        retire: Some(&|frame| matches!(codec::outcome(id, frame), Some(Err(Fail::Stuck)))),
    };
    // the app said "enough": the helper is told to stop and its last frame still comes
    let mut enough = false;
    let mut part = |jpeg: &[u8]| {
        if enough {
            return false;
        }
        enough = accept(jpeg);
        !enough
    };
    let hub = POOL.iter().min_by_key(|h| h.load()).unwrap_or(&POOL[0]);
    let answer = hub.call(&SPEC, &req, Some(&mut part));
    match answer {
        Ok(frame) => match codec::outcome(id, &frame) {
            Some(Err(Fail::Cancelled)) if enough => Ok(()),
            Some(Err(Fail::NoLibrary)) => Err(unavailable()),
            Some(done) => done,
            None => Err(Fail::Unplayable),
        },
        Err(Failure::Cancelled) if enough => Ok(()),
        Err(Failure::Cancelled | Failure::Stopped) => Err(Fail::Cancelled),
        Err(Failure::Timeout) => Err(Fail::Timeout),
        // (it died on this film: a crash, over its memory cap)
        Err(Failure::Dead) => Err(Fail::Unplayable),
        // (no child could start or be understood just now: the film is asked again, nothing is
        // concluded about libmpv, which only the child can say is missing)
        Err(Failure::Unavailable(_)) => Err(Fail::Cancelled),
    }
}

fn unavailable() -> Fail {
    NO_LIBRARY.store(true, Ordering::Relaxed);
    Fail::NoLibrary
}
