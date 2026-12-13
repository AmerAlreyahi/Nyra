// SPDX-License-Identifier: GPL-3.0-or-later
//! The grab helper's side (`lucidra --grab-helper`): runs the in-process grab for each request and
//! sends every picture back as a part frame.
use std::io::Write;
use std::time::Duration;

use lucidra_core::helper::server::{self as shared, wait_cancelled};
use lucidra_core::helper::wire::{part_frame, write_frame};

use super::super::{Fail, Limits, frames_within};
use super::codec;

/// Memory cap on the helper (address space on Linux, the job's limit on Windows). Measured peak of
/// one grab: ~230 MB resident (8K HEVC the most); the rest is address space libmpv and FFmpeg map.
const MEM_LIMIT: u64 = 4 << 30;
/// An idle helper exits (frees libmpv's ~60 MB and FFmpeg's heap); the app starts one in ~100 ms.
const IDLE_EXIT: Duration = Duration::from_secs(30);
/// A request running this long ends the helper (the app's own limit is the grab's 5 s plus a
/// margin: it acts first; this is the net when the app is hung or gone).
const SELF_DEADLINE_MS: u64 = 20_000;
/// How long the helper waits, after sending a picture, for the app's verdict ("enough" is a Cancel)
/// before it goes on to the next position. The app decodes the JPEG and measures it meanwhile
/// (a few ms); a slower verdict only costs one wasted seek.
const VERDICT: Duration = Duration::from_millis(40);

/// Runs the grab helper loop on stdin/stdout until stdin closes. Never returns.
pub fn serve() -> ! {
    // before any thread: mpv needs the C numeric locale, and its threads leave many arenas
    crate::mpv::use_c_numeric_locale();
    crate::limit_heap_arenas();
    let spec = shared::Spec {
        hello: codec::hello,
        mem_limit: || MEM_LIMIT,
        idle_exit: || IDLE_EXIT,
        max_frame: 1 << 16,
        self_deadline_ms: SELF_DEADLINE_MS,
    };
    shared::serve(&spec, handle)
}

fn handle(buf: &[u8], w: &mut dyn Write) -> Vec<u8> {
    let Some(req) = codec::parse(buf) else {
        return codec::reply(0, Err(Fail::Unplayable));
    };
    let id = req.id;
    let limits = Limits {
        timeout: req.timeout,
        ..Limits::default()
    };
    let result = frames_within(
        &req.film,
        &req.scratch,
        limits,
        &|| shared::cancelled(id),
        &mut |jpeg| {
            // a dead pipe means the app is gone: the next read ends the loop
            let _ = write_frame(w, &part_frame(id, jpeg));
            wait_cancelled(id, VERDICT)
        },
    );
    codec::reply(id, result)
}
