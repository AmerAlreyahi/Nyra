// SPDX-License-Identifier: GPL-3.0-or-later
//! Out-of-process camera RAW decoder (`lucidra-raw`, ADR 0017, amending ADR 0005).
//!
//! All `rawler` execution (viewer open, full develop, EXIF metadata, and library thumbnails for
//! `Format::Raw`) runs inside a single lazily spawned, long-lived child process (`lucidra
//! --raw-helper`). Hostile RAW files that trigger OOM, infinite IFD loops, allocation aborts, or
//! SIGSEGV inside `rawler` kill only the helper; the main process stays alive, returns
//! `Error::Damaged`, and lazily spawns a fresh helper on the next RAW request.
//!
//! Protocol: length-prefixed binary frames over stdin/stdout (`[u32 le_len][payload]`). Payloads
//! ≤ 4 MiB travel inline; larger pixel buffers (> 4 MiB, e.g. 24 MP = 96 MB RGBA8) are written by
//! the helper to a parent-owned temp file unlinked via a `Drop` guard (3.0× faster than a pipe on
//! 24 MP, zero leaked files even on SIGKILL).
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

pub use client::{full, helper_pid, open, shutdown, thumb};
pub use server::serve;

/// Default OS memory cap on the helper process (2 GiB; overridable via `LUCIDRA_RAW_MEM_LIMIT_MB`).
pub(super) const DEFAULT_MEM_LIMIT_MB: u64 = 2048;
/// Default wall-clock timeout for preview / open / thumbnail requests (5 s).
pub(super) const DEFAULT_OPEN_TIMEOUT: Duration = Duration::from_secs(5);
/// Default wall-clock timeout for full RAW develop requests (15 s).
pub(super) const DEFAULT_FULL_TIMEOUT: Duration = Duration::from_secs(15);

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

/// True when RAW decoding should route through the `lucidra-raw` helper process.
/// Always `true` in the shipped binary and integration tests; inside `lucidra-media --lib` unit
/// tests (where `current_exe()` is the test runner), `true` once `set_executable` or
/// `LUCIDRA_RAW_HELPER` is set.
pub fn use_helper() -> bool {
    #[cfg(not(test))]
    {
        true
    }
    #[cfg(test)]
    {
        EXEC_OVERRIDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
            || std::env::var_os("LUCIDRA_RAW_HELPER").is_some_and(|v| !v.is_empty())
    }
}

pub(super) fn resolve_command() -> Result<(PathBuf, Vec<String>), Error> {
    if let Some(spec) = EXEC_OVERRIDE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return Ok((spec.exe.clone(), spec.args.clone()));
    }
    if let Ok(env_exe) = std::env::var("LUCIDRA_RAW_HELPER")
        && !env_exe.is_empty()
    {
        return Ok((PathBuf::from(env_exe), Vec::new()));
    }
    let exe = std::env::current_exe().map_err(|e| Error::Io(e.to_string()))?;
    Ok((exe, vec!["--raw-helper".into()]))
}

pub(super) fn mem_limit_bytes() -> u64 {
    let mb = std::env::var("LUCIDRA_RAW_MEM_LIMIT_MB")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|v| v.clamp(64, 16_384))
        .unwrap_or(DEFAULT_MEM_LIMIT_MB);
    mb * 1024 * 1024
}

pub(super) fn request_timeout(default: Duration) -> Duration {
    std::env::var("LUCIDRA_RAW_TIMEOUT_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&ms| ms > 0)
        .map(Duration::from_millis)
        .unwrap_or(default)
}
