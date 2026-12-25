// SPDX-License-Identifier: GPL-3.0-or-later
//! Request and reply layout of the grab helper. Request: `[id u64][OP_GRAB][film path][scratch
//! path][timeout ms u32]`, or `[id][OP_AT][film path][scratch path][timeout ms u32][secs f64]` for one
//! frame at a time (the scrubber's seek previews). Reply: part frames (`wire::part_frame`, one JPEG each), then
//! `[id][STATUS_OK][result u8]`.
use std::path::{Path, PathBuf};
use std::time::Duration;

use lucidra_core::helper::wire::{self, Decoder, Encoder, STATUS_OK};

use super::super::Fail;

pub(super) const OP_GRAB: u8 = 1;
pub(super) const OP_AT: u8 = 2;
/// Memory cap on the helper (address space on Linux, the job's limit on Windows). Measured peak of
/// one grab: ~230 MB resident (8K HEVC the most); the rest is address space libmpv and FFmpeg map.
pub(super) const MEM_LIMIT: u64 = 4 << 30;
/// An idle helper exits (frees libmpv's ~60 MB and FFmpeg's heap); the app starts one in ~100 ms.
pub(super) const IDLE_EXIT: std::time::Duration = std::time::Duration::from_secs(30);
/// Bumped whenever the frames change.
const PROTOCOL: u32 = 3;
/// The largest frame: a JPEG at [`super::super::MAX_FRAME`] plus slack.
pub(super) const MAX_FRAME: usize = super::super::MAX_FRAME as usize + (1 << 20);

pub(super) fn hello() -> Vec<u8> {
    wire::hello_frame(
        PROTOCOL,
        env!("CARGO_PKG_VERSION"),
        lucidra_build_id::BUILD_ID,
    )
}

pub(super) fn request(id: u64, film: &Path, scratch: &Path, timeout: Duration) -> Vec<u8> {
    head(id, OP_GRAB, film, scratch, timeout).buf
}

/// The request for one frame at `secs`.
pub(super) fn request_at(
    id: u64,
    film: &Path,
    scratch: &Path,
    timeout: Duration,
    secs: f64,
) -> Vec<u8> {
    let mut enc = head(id, OP_AT, film, scratch, timeout);
    enc.f64(secs);
    enc.buf
}

fn head(id: u64, op: u8, film: &Path, scratch: &Path, timeout: Duration) -> Encoder {
    let mut enc = Encoder::new();
    enc.u64(id);
    enc.u8(op);
    enc.path(film);
    enc.path(scratch);
    enc.u32(timeout.as_millis().min(u128::from(u32::MAX)) as u32);
    enc
}

pub(super) struct Request {
    pub(super) id: u64,
    pub(super) film: PathBuf,
    pub(super) scratch: PathBuf,
    pub(super) timeout: Duration,
    /// `Some(secs)`: one frame at that time ([`OP_AT`]); `None`: the thumbnail grab.
    pub(super) at: Option<f64>,
}

/// `None` for anything that is not a well-formed grab request.
pub(super) fn parse(buf: &[u8]) -> Option<Request> {
    let mut dec = Decoder::new(buf);
    let id = dec.u64()?;
    let op = dec.u8()?;
    let film = dec.path()?;
    let scratch = dec.path()?;
    let timeout = Duration::from_millis(u64::from(dec.u32()?));
    let at = match op {
        OP_GRAB => None,
        // (a trust boundary: a NaN, an infinity or a negative time is no request)
        OP_AT => Some(dec.f64().filter(|t| t.is_finite() && *t >= 0.0)?),
        _ => return None,
    };
    Some(Request {
        id,
        film,
        scratch,
        timeout,
        at,
    })
}

// The grab's outcome on the wire: 0 is a normal end (every picture the app wanted was given, or
// the film has no more); 6 is "stopped because the app said so" (its verdict or its cancel).
pub(super) fn reply(id: u64, result: Result<(), Fail>) -> Vec<u8> {
    let code = match result {
        Ok(()) => 0,
        Err(Fail::NoLibrary) => 1,
        Err(Fail::NotAFile) => 2,
        Err(Fail::Unplayable) => 3,
        Err(Fail::Timeout) => 4,
        Err(Fail::Stuck) => 5,
        Err(Fail::Cancelled) => 6,
        // (never sent: only the app's side can tell the helper would not start)
        Err(Fail::Unavailable) => 7,
    };
    let mut enc = Encoder::new();
    enc.u64(id);
    enc.u8(STATUS_OK);
    enc.u8(code);
    enc.buf
}

/// The outcome in a final frame of request `id`; `None` if the frame is not a reply to it.
pub(super) fn outcome(id: u64, frame: &[u8]) -> Option<Result<(), Fail>> {
    let mut dec = Decoder::new(frame);
    (dec.u64()? == id && dec.u8()? == STATUS_OK).then_some(())?;
    Some(match dec.u8()? {
        0 => Ok(()),
        1 => Err(Fail::NoLibrary),
        2 => Err(Fail::NotAFile),
        3 => Err(Fail::Unplayable),
        4 => Err(Fail::Timeout),
        5 => Err(Fail::Stuck),
        6 => Err(Fail::Cancelled),
        7 => Err(Fail::Unavailable),
        _ => return None,
    })
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
