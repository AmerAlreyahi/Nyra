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
use std::ffi::OsString;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lucidra_core::helper::client::{Failure, Hub, Request, Spec};

use super::codec::*;
use super::guard::TempGuard;
use super::{
    DEFAULT_FULL_TIMEOUT, DEFAULT_OPEN_TIMEOUT, HELPER_ENV, HELPER_HOOKS, OpenPixels, OpenReply,
    idle_exit, mem_limit_bytes, request_timeout, resolve_command,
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

// --- The RAW helper's hubs ---

/// How the RAW helper is started and recognised (the process plumbing is `lucidra_core::helper`).
static SPEC: Spec = Spec {
    name: "RAW",
    command: || resolve_command().map_err(|e| std::io::Error::other(e.to_string())),
    env: || {
        HELPER_ENV
            .iter()
            .chain(HELPER_HOOKS)
            .filter_map(|n| Some((OsString::from(n), std::env::var_os(n)?)))
            .collect()
    },
    hello: encode_hello,
    mem_limit: mem_limit_bytes,
    idle_exit,
    max_frame: MAX_FRAME,
    // First helper of this run: also clears the files a killed earlier run left behind.
    prepare: || {
        let _ = super::guard::private_dir();
    },
};

fn round_trip(
    slot: Slot,
    priority: u8,
    id: u64,
    payload: &[u8],
    temp_path: &Path,
    timeout: Duration,
    ticket: &Ticket,
) -> Result<DecodedResponse, Error> {
    let cancelled = || ticket.cancelled();
    let req = Request {
        id,
        priority,
        payload,
        timeout,
        cancelled: &cancelled,
        retire: None,
    };
    match hub(slot).call(&SPEC, &req, None) {
        Ok(frame) => decode_response(id, &frame, temp_path),
        Err(Failure::Cancelled) => Err(Error::Io("cancelled".into())),
        Err(Failure::Timeout) => Err(Error::Damaged("RAW decode timed out".into())),
        // (a shutdown under a request ends it as before: RAW's callers expect Damaged)
        Err(Failure::Dead | Failure::Stopped) => {
            Err(Error::Damaged("corrupt or unsupported RAW file".into()))
        }
        Err(Failure::Unavailable(m)) => Err(Error::Io(m)),
    }
}
