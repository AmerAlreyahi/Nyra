// SPDX-License-Identifier: GPL-3.0-or-later
//! Out-of-process camera RAW decoder (`lucidra-raw`, ADR 0017, amending ADR 0005).
//!
//! All `rawler` execution (viewer open, full develop, EXIF metadata, and library thumbnails for
//! `Format::Raw`) runs inside lazily spawned, long-lived child processes (`lucidra
//! --raw-helper`: one for the viewer, one for library thumbnails). Hostile RAW files that trigger OOM, infinite IFD loops, allocation aborts, or
//! SIGSEGV inside `rawler` kill only the helper; the main process stays alive, returns
//! `Error::Damaged`, and lazily spawns a fresh helper on the next RAW request.
//!
//! Protocol: length-prefixed binary frames over stdin/stdout (`[u32 le_len][payload]`). Payloads
//! ≤ 4 MiB travel inline; larger pixel buffers (> 4 MiB, e.g. 24 MP = 96 MB RGBA8) are written by
//! the helper to a private, parent-created temp file unlinked via a `Drop` guard (~1.5× cheaper
//! than a pipe on 24 MP). A killed app leaves its file behind; the next run sweeps files older than
//! ten minutes or named for a dead pid. Without a usable temp dir the pixels take the pipe.
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use super::decode::{Error, Header, Rgba};
use super::meta::Meta;

mod client;
mod codec;
mod guard;
mod server;
#[cfg(test)]
mod tests;

pub use client::{full, helper_pid, open, shutdown, thumb, thumb_helper_pid};
pub use server::serve;

/// The helper's answer for a file that is not a RAW although its name says so (a JPEG named
/// `.nef`): the caller falls back to the normal in-process decode.
pub(super) const NOT_RAW: &str = "not a RAW file";

/// True when `e` is the helper's [`NOT_RAW`] answer.
pub(super) fn is_not_raw(e: &Error) -> bool {
    matches!(e, Error::Damaged(m) if m == NOT_RAW)
}

/// Default OS memory cap on the helper process (2 GiB).
pub(super) const DEFAULT_MEM_LIMIT_MB: u64 = 2048;
/// Default wall-clock timeout for preview / open / thumbnail requests (5 s).
pub(super) const DEFAULT_OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Default wall-clock timeout for full RAW develop requests (15 s).
pub(super) const DEFAULT_FULL_TIMEOUT: Duration = Duration::from_secs(15);

/// A helper that has had no request for this long exits (freeing its ~47 MB; the app starts a new
/// one, ~70 ms, on the next RAW): PLAN.md §2 idle RAM ≤ 80 MB.
pub(super) const DEFAULT_IDLE_EXIT: Duration = Duration::from_secs(30);

/// What [`open`] returns from the helper in a single round-trip.
#[derive(Debug)]
pub struct OpenReply {
    pub header: Header,
    pub meta: Meta,
    /// `None` when a neighbour RAW has no ≥ 640 px embedded preview (AC-RAW-5).
    pub pixels: Option<OpenPixels>,
}

#[derive(Debug)]
pub enum OpenPixels {
    Screen(Rgba),
    Full(Rgba),
}

// --- Configuration & global lazy client ---

pub(super) struct ExecSpec {
    exe: PathBuf,
    args: Vec<String>,
}

pub(super) static EXEC_OVERRIDE: Mutex<Option<ExecSpec>> = Mutex::new(None);

/// Overrides the helper executable and arguments (used by integration tests to point to
/// `CARGO_BIN_EXE_lucidra-raw` or `CARGO_BIN_EXE_lucidra --raw-helper`). Also stops any running
/// helper so the next request spawns the new executable.
pub fn set_executable(exe: PathBuf, args: Vec<String>) {
    *EXEC_OVERRIDE.lock().unwrap_or_else(|e| e.into_inner()) = Some(ExecSpec { exe, args });
    shutdown();
}

/// A test hook read from the environment: only in `testing` builds (and unit tests), never in the
/// shipped app (round 3, finding 9).
#[cfg(any(test, feature = "testing"))]
pub(super) fn hook(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}
#[cfg(not(any(test, feature = "testing")))]
pub(super) fn hook(_name: &str) -> Option<String> {
    None
}

/// True when RAW decoding should route through the `lucidra-raw` helper process.
/// Always `true` in the shipped binary and integration tests; inside `lucidra-media --lib` unit
/// tests (where `current_exe()` is the test runner), `true` once `set_executable` or
/// `LUCIDRA_RAW_HELPER` is set. `LUCIDRA_RAW_IN_PROCESS` (testing builds) turns it off to time the
/// in-process path.
pub fn use_helper() -> bool {
    #[cfg(not(test))]
    let on = true;
    #[cfg(test)]
    let on = EXEC_OVERRIDE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
        || hook("LUCIDRA_RAW_HELPER").is_some();
    on && hook("LUCIDRA_RAW_IN_PROCESS").is_none()
}

pub(super) fn resolve_command() -> Result<(PathBuf, Vec<String>), Error> {
    if let Some(spec) = EXEC_OVERRIDE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return Ok((spec.exe.clone(), spec.args.clone()));
    }
    if let Some(env_exe) = hook("LUCIDRA_RAW_HELPER") {
        return Ok((PathBuf::from(env_exe), Vec::new()));
    }
    let exe = std::env::current_exe().map_err(|e| Error::Io(e.to_string()))?;
    Ok((exe, vec!["--raw-helper".into()]))
}

/// The helper's memory cap (read by the parent for the Windows job and by the helper itself, which
/// gets the hook through [`HELPER_HOOKS`] in testing builds).
pub(super) fn mem_limit_bytes() -> u64 {
    let mb = hook("LUCIDRA_RAW_MEM_LIMIT_MB")
        .and_then(|s| s.parse::<u64>().ok())
        .map(|v| v.clamp(64, 16_384))
        .unwrap_or(DEFAULT_MEM_LIMIT_MB);
    mb * 1024 * 1024
}

pub(super) fn request_timeout(default: Duration) -> Duration {
    hook("LUCIDRA_RAW_TIMEOUT_MS")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(default)
}

/// How long an idle helper lives (read by the helper to exit, and by the app to know when a
/// helper it holds is gone).
pub(super) fn idle_exit() -> Duration {
    hook("LUCIDRA_RAW_IDLE_MS")
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(DEFAULT_IDLE_EXIT)
}

/// Pixel buffers up to this size travel inline in the reply frame; larger ones use the temp file.
pub(super) fn inline_pixel_limit() -> usize {
    hook("LUCIDRA_RAW_INLINE_LIMIT")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(codec::INLINE_PIXEL_LIMIT)
}

/// The only environment variables the helper child inherits (it is started with a cleared
/// environment): enough for the OS to find a temp directory and system DLLs. The `LUCIDRA_RAW_*`
/// hooks follow in testing builds.
pub(super) const HELPER_ENV: &[&str] = &["SystemRoot", "TMPDIR", "TMP", "TEMP"];
#[cfg(any(test, feature = "testing"))]
pub(super) const HELPER_HOOKS: &[&str] = &[
    "LUCIDRA_RAW_MEM_LIMIT_MB",
    "LUCIDRA_RAW_INLINE_LIMIT",
    "LUCIDRA_RAW_STAGE_DELAY_MS",
    "LUCIDRA_RAW_DEVELOP_DELAY_MS",
    "LUCIDRA_RAW_IDLE_MS",
];
#[cfg(not(any(test, feature = "testing")))]
pub(super) const HELPER_HOOKS: &[&str] = &[];
