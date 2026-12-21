// SPDX-License-Identifier: GPL-3.0-or-later
//! The app's side of the tagging helper (ADR 0022 §1–6): one lazily spawned child
//! (`nyra --tag-helper --cache <dir> --models <dir>`), one image at a time, in a hub of the shared
//! helper plumbing. The driver in `lucidra-library` is its only caller.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lucidra_core::helper::client::{Failure, Hub, Request, Spec};

use crate::wire::{self, Op, Reply};

/// Where the helper looks: the thumbnail cache and the models folder.
#[derive(Clone)]
struct Dirs {
    cache: PathBuf,
    models: PathBuf,
}

static DIRS: Mutex<Option<Dirs>> = Mutex::new(None);
/// Tests point the hub at another executable (`nyra`, `lucidra-tag`).
static EXEC_OVERRIDE: Mutex<Option<(PathBuf, Vec<String>)>> = Mutex::new(None);
static HUB: Hub = Hub::new();
static NEXT: AtomicU64 = AtomicU64::new(1);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Says where the cache and the models are (before the first request; a change stops the helper).
pub fn configure(cache: PathBuf, models: PathBuf) {
    let now = Dirs { cache, models };
    let changed = lock(&DIRS)
        .replace(now.clone())
        .is_some_and(|old| old.cache != now.cache || old.models != now.models);
    if changed {
        shutdown();
    }
}

/// Tests: run `exe args…` as the helper instead of this executable's `--tag-helper`.
pub fn set_executable(exe: PathBuf, args: Vec<String>) {
    *lock(&EXEC_OVERRIDE) = Some((exe, args));
    shutdown();
}

/// Kills and reaps the helper (Stop, a switch turned off, the end of a run, quit): no process is
/// left. The next request starts a new one.
pub fn shutdown() {
    HUB.stop();
}

/// The helper's process id while one runs.
pub fn pid() -> Option<u32> {
    HUB.pid()
}

/// How long one request may take (the first includes the model load).
const TIMEOUT: Duration = Duration::from_secs(10);
/// How long an idle helper lives (ADR 0022 §1; it frees ~200 MiB).
const IDLE: Duration = Duration::from_secs(30);
const MEM_LIMIT: u64 = 1 << 30;

#[cfg(feature = "testing")]
const HOOKS: &[&str] = &[
    "LUCIDRA_TAG_FAKE",
    "LUCIDRA_TAG_CRASH_ON",
    "LUCIDRA_TAG_HANG_ON",
    "LUCIDRA_TAG_DELAY_MS",
    "LUCIDRA_TAG_IDLE_MS",
];
#[cfg(not(feature = "testing"))]
const HOOKS: &[&str] = &[];

/// The helper's file name (`nyra-tag`, `nyra-tag.exe`).
pub const HELPER: &str = if cfg!(windows) {
    "nyra-tag.exe"
} else {
    "nyra-tag"
};

/// Where the helper is: beside the running executable (every installer puts it there; ADR 0022).
pub fn helper_path() -> std::io::Result<PathBuf> {
    Ok(std::env::current_exe()?.with_file_name(HELPER))
}

/// Whether the helper can be started (it is installed beside the app, or a test points at one).
pub fn helper_present() -> bool {
    lock(&EXEC_OVERRIDE).is_some() || helper_path().is_ok_and(|p| p.is_file())
}

fn command() -> std::io::Result<(PathBuf, Vec<String>)> {
    let dirs = lock(&DIRS)
        .clone()
        .ok_or_else(|| std::io::Error::other("tagging helper: no folders configured"))?;
    let (exe, mut args) = match lock(&EXEC_OVERRIDE).clone() {
        Some(x) => x,
        None => (helper_path()?, Vec::new()),
    };
    for (flag, dir) in [("--cache", &dirs.cache), ("--models", &dirs.models)] {
        args.push(flag.into());
        args.push(
            dir.to_str()
                .ok_or_else(|| std::io::Error::other("non-UTF-8 folder"))?
                .into(),
        );
    }
    Ok((exe, args))
}

fn idle() -> Duration {
    #[cfg(feature = "testing")]
    if let Some(ms) = std::env::var("LUCIDRA_TAG_IDLE_MS")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        return Duration::from_millis(ms);
    }
    IDLE
}

static SPEC: Spec = Spec {
    name: "tagging",
    command,
    env: || {
        ["SystemRoot", "TMPDIR", "TMP", "TEMP"]
            .iter()
            .chain(HOOKS)
            .filter_map(|n| Some((OsString::from(n), std::env::var_os(n)?)))
            .collect()
    },
    hello: wire::encode_hello,
    mem_limit: || MEM_LIMIT,
    idle_exit: idle,
    max_frame: wire::MAX_FRAME,
    prepare: || {},
};

/// Why a request got no reply.
#[derive(Debug, PartialEq, Eq)]
pub enum Failed {
    /// The caller cancelled it.
    Cancelled,
    /// The helper died or timed out on this request.
    Died,
    /// The helper was stopped under it (Stop, a switch): not the item's fault.
    Stopped,
    /// No helper could be started (its words).
    Unavailable(String),
}

fn call(op: Op, cancelled: &dyn Fn() -> bool) -> Result<Reply, Failed> {
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let payload = wire::encode_request(&wire::Request { id, op });
    let req = Request {
        id,
        priority: 0,
        payload: &payload,
        timeout: TIMEOUT,
        cancelled,
        retire: None,
    };
    match HUB.call(&SPEC, &req, None) {
        Ok(frame) => wire::decode_reply(id, &frame)
            .ok_or_else(|| Failed::Unavailable("unreadable reply".into())),
        Err(Failure::Cancelled) => Err(Failed::Cancelled),
        Err(Failure::Timeout | Failure::Dead) => Err(Failed::Died),
        Err(Failure::Stopped) => Err(Failed::Stopped),
        Err(Failure::Unavailable(m)) => Err(Failed::Unavailable(m)),
    }
}

/// Tags the cached thumbnail at `thumb` (`want`: the `wire::WANT_*` bits).
pub fn tag(
    thumb: &Path,
    old_phash: Option<u64>,
    want: u8,
    hi: Option<(&Path, u32)>,
    cancelled: &dyn Fn() -> bool,
) -> Result<Reply, Failed> {
    call(
        Op::Tag {
            thumb: thumb.to_path_buf(),
            old_phash,
            want,
            hi: hi.map(|(p, s)| (p.to_path_buf(), s)),
        },
        cancelled,
    )
}

/// What the helper says of itself (priority, threads).
pub fn info() -> Result<wire::Info, Failed> {
    match call(Op::Info, &|| false)? {
        Reply::Info(i) => Ok(i),
        other => Err(Failed::Unavailable(format!("unexpected reply {other:?}"))),
    }
}
