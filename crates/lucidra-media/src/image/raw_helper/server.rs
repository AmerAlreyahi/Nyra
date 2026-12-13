// SPDX-License-Identifier: GPL-3.0-or-later
//! The helper process's side (`lucidra --raw-helper`): the request loop.
use std::io::{BufReader, BufWriter};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;

use super::codec::*;
use super::guard::{install_process_guards, millis_since_start, spawn_watchdog};
use crate::image::decode::{self, Error};
use crate::image::format::Format;
use crate::image::raw;

/// The id the app asked to cancel last (see `OP_CANCEL`); the running request checks it between
/// its stages. Request ids are never reused, so a late cancel for a finished request is harmless.
static CANCELLED: AtomicU64 = AtomicU64::new(0);
/// Milliseconds since start (+1) when the running request began; 0 while idle (the watchdog's
/// self-imposed deadline reads it).
static REQUEST_STARTED: AtomicU64 = AtomicU64::new(0);

/// Testing builds can slow every stage, to give a Cancel something to interrupt.
fn stage_delay() {
    if let Some(ms) = super::hook("LUCIDRA_RAW_STAGE_DELAY_MS").and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn check(req_id: u64) -> Result<(), Error> {
    stage_delay();
    if CANCELLED.load(Ordering::Relaxed) == req_id {
        return Err(Error::Io("cancelled".into()));
    }
    Ok(())
}

/// Runs the `lucidra-raw` helper loop on stdin/stdout until stdin closes, then exits 0.
/// A reader thread takes frames off stdin so a Cancel is seen while a request is running; the
/// requests themselves run one at a time on this thread. Never returns.
pub fn serve() -> ! {
    install_process_guards();
    let watchdog = spawn_watchdog(&REQUEST_STARTED);
    let stdout = std::io::stdout();
    let mut writer = BufWriter::new(stdout.lock());
    if write_frame(&mut writer, &encode_hello()).is_err() {
        std::process::exit(0);
    }
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let _ = std::thread::Builder::new()
        .name("lucidra-raw-stdin".into())
        .spawn(move || {
            let stdin = std::io::stdin();
            let mut reader = BufReader::new(stdin.lock());
            while let Ok(Some(frame)) = read_frame(&mut reader) {
                match cancel_target(&frame) {
                    Some(id) => CANCELLED.store(id, Ordering::Relaxed),
                    None => {
                        if tx.send(frame).is_err() {
                            break;
                        }
                    }
                }
            }
            std::process::exit(0);
        });
    // No request for `idle_exit()`: exit, the app starts a new helper when a RAW comes again.
    while let Ok(req_buf) = rx.recv_timeout(super::idle_exit()) {
        REQUEST_STARTED.store(millis_since_start() + 1, Ordering::Relaxed);
        if let Some(w) = &watchdog {
            w.unpark();
        }
        let resp_buf = handle_request(&req_buf, &mut writer);
        REQUEST_STARTED.store(0, Ordering::Relaxed);
        if write_frame(&mut writer, &resp_buf).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

/// Tells the app the long develop stage begins: from here a Cancel cannot stop the request
/// between stages, so the app kills this helper instead of waiting (about 70 ms to respawn).
fn announce_develop(req_id: u64, w: &mut impl std::io::Write) {
    let _ = write_frame(w, &encode_developing(req_id));
    // (testing builds: a develop that takes long enough to cancel)
    if let Some(ms) = super::hook("LUCIDRA_RAW_DEVELOP_DELAY_MS").and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn handle_request(buf: &[u8], w: &mut impl std::io::Write) -> Vec<u8> {
    let mut dec = Decoder::new(buf);
    let Some(req_id) = dec.u64() else {
        return encode_err(0, &Error::Damaged("malformed helper request".into()));
    };
    let Some(op) = dec.u8() else {
        return encode_err(req_id, &Error::Damaged("malformed helper op".into()));
    };
    let result = match op {
        OP_OPEN => handle_open(req_id, &mut dec, w),
        OP_FULL => handle_full(req_id, &mut dec, w),
        _ => Err(Error::Damaged("unknown helper op".into())),
    };
    match result {
        Ok(ok) => encode_ok(req_id, &ok),
        Err(e) => encode_err(req_id, &e),
    }
}

fn handle_open(
    req_id: u64,
    dec: &mut Decoder<'_>,
    w: &mut impl std::io::Write,
) -> Result<ServerOk, Error> {
    let path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing path".into()))?;
    let room_w = dec
        .u32()
        .ok_or_else(|| Error::Damaged("missing room_w".into()))?;
    let room_h = dec
        .u32()
        .ok_or_else(|| Error::Damaged("missing room_h".into()))?;
    let flags = dec
        .u8()
        .ok_or_else(|| Error::Damaged("missing flags".into()))?;
    let temp_path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing temp_path".into()))?;
    let allow_develop = (flags & FLAG_ALLOW_DEVELOP) != 0;
    let thumb_only = (flags & FLAG_THUMB_ONLY) != 0;

    let src = decode::read(&path)?;
    if src.format != Format::Raw {
        return Err(Error::Damaged(super::NOT_RAW.into()));
    }
    check(req_id)?;
    let header = raw::header(&src)?;
    check(req_id)?;
    if thumb_only {
        // The smallest embedded preview that covers the tile (round 3, owner decision on item 5).
        let Some(prev) = raw::thumb_preview(&src, &header, room_w.max(1))? else {
            return Err(Error::Unsupported("raw".into()));
        };
        let fitted = decode::halve_to(prev, None, room_w.max(1));
        return Ok(ServerOk {
            header: Some(header),
            meta: None,
            pixels: Some((STAGE_SCREEN, fitted, temp_path)),
        });
    }
    let meta = raw::meta(&src).unwrap_or_default();
    check(req_id)?;
    let pixels = match raw::preview(&src, &header, (room_w, room_h)) {
        Ok(Some(px)) => Some((STAGE_SCREEN, px, temp_path)),
        Ok(None) | Err(_) if allow_develop => {
            check(req_id)?;
            announce_develop(req_id, w);
            let dev = raw::develop(&src, &header)?;
            Some((STAGE_FULL, dev, temp_path))
        }
        Ok(None) | Err(_) => None,
    };
    Ok(ServerOk {
        header: Some(header),
        meta: Some(meta),
        pixels,
    })
}

fn handle_full(
    req_id: u64,
    dec: &mut Decoder<'_>,
    w: &mut impl std::io::Write,
) -> Result<ServerOk, Error> {
    let path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing path".into()))?;
    let temp_path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing temp_path".into()))?;
    let src = decode::read(&path)?;
    if src.format != Format::Raw {
        return Err(Error::Damaged(super::NOT_RAW.into()));
    }
    check(req_id)?;
    let header = raw::header(&src)?;
    check(req_id)?;
    announce_develop(req_id, w);
    let dev = raw::develop(&src, &header)?;
    Ok(ServerOk {
        header: Some(header),
        meta: None,
        pixels: Some((STAGE_FULL, dev, temp_path)),
    })
}
