use std::io::Write;

use lucidra_core::helper::server::{self as shared, announce_unstoppable};

use super::codec::*;
use crate::image::decode::{self, Error};
use crate::image::format::Format;
use crate::image::raw;

/// A request running this long inside the helper ends it (above the parent's longest timeout, 15 s,
/// so the parent normally acts first; the net when the parent is hung or gone).
const SELF_DEADLINE_MS: u64 = 30_000;

/// Testing builds can slow every stage, to give a Cancel something to interrupt.
fn stage_delay() {
    if let Some(ms) = super::hook("LUCIDRA_RAW_STAGE_DELAY_MS").and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn check(req_id: u64) -> Result<(), Error> {
    stage_delay();
    if shared::cancelled(req_id) {
        return Err(Error::Io("cancelled".into()));
    }
    Ok(())
}

/// Runs the `lucidra-raw` helper loop on stdin/stdout until stdin closes, then exits 0 (the loop,
/// cancel, idle exit and guards are `lucidra_core::helper::server`). Never returns.
pub fn serve() -> ! {
    let spec = shared::Spec {
        hello: encode_hello,
        mem_limit: super::mem_limit_bytes,
        idle_exit: super::idle_exit,
        max_frame: MAX_FRAME,
        self_deadline_ms: SELF_DEADLINE_MS,
        on_exit: || {},
    };
    shared::serve(&spec, handle_request)
}

/// Tells the app the long develop stage begins: from here a Cancel cannot stop the request
/// between stages, so the app kills this helper instead of waiting (about 70 ms to respawn).
fn announce_develop(req_id: u64, w: &mut dyn Write) {
    announce_unstoppable(req_id, w);
    // (testing builds: a develop that takes long enough to cancel)
    if let Some(ms) = super::hook("LUCIDRA_RAW_DEVELOP_DELAY_MS").and_then(|v| v.parse().ok()) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

fn handle_request(buf: &[u8], w: &mut dyn Write) -> Vec<u8> {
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

fn handle_open(req_id: u64, dec: &mut Decoder<'_>, w: &mut dyn Write) -> Result<ServerOk, Error> {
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

fn handle_full(req_id: u64, dec: &mut Decoder<'_>, w: &mut dyn Write) -> Result<ServerOk, Error> {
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
