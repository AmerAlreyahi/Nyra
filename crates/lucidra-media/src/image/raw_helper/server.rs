// SPDX-License-Identifier: GPL-3.0-or-later
//! The helper process's side (`lucidra --raw-helper`): the request loop.
use std::io::{BufReader, BufWriter};

use super::codec::*;
use super::guard::install_process_guards;
use crate::image::decode::{self, Error};
use crate::image::format::Format;
use crate::image::raw;

// --- Helper server loop (`lucidra --raw-helper`) ---

/// Runs the `lucidra-raw` helper loop on stdin/stdout until stdin closes, then exits 0.
/// Never returns.
pub fn serve() -> ! {
    install_process_guards();
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());
    while let Ok(Some(req_buf)) = read_frame(&mut reader) {
        let resp_buf = handle_request(&req_buf);
        if write_frame(&mut writer, &resp_buf).is_err() {
            break;
        }
    }
    std::process::exit(0);
}

fn handle_request(buf: &[u8]) -> Vec<u8> {
    let mut dec = Decoder::new(buf);
    let Some(req_id) = dec.u64() else {
        return encode_err(0, &Error::Damaged("malformed helper request".into()));
    };
    let Some(op) = dec.u8() else {
        return encode_err(req_id, &Error::Damaged("malformed helper op".into()));
    };
    let result = match op {
        OP_OPEN => handle_open(&mut dec),
        OP_FULL => handle_full(&mut dec),
        _ => Err(Error::Damaged("unknown helper op".into())),
    };
    match result {
        Ok(ok) => encode_ok(req_id, &ok),
        Err(e) => encode_err(req_id, &e),
    }
}

fn handle_open(dec: &mut Decoder<'_>) -> Result<ServerOk, Error> {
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
        return Err(Error::Damaged("not a RAW file".into()));
    }
    let header = raw::header(&src)?;
    if thumb_only {
        let Some(prev) = raw::preview(&src, &header, (room_w, room_h))? else {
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
    let pixels = match raw::preview(&src, &header, (room_w, room_h)) {
        Ok(Some(px)) => Some((STAGE_SCREEN, px, temp_path)),
        Ok(None) | Err(_) if allow_develop => {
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

fn handle_full(dec: &mut Decoder<'_>) -> Result<ServerOk, Error> {
    let path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing path".into()))?;
    let temp_path = dec
        .path()
        .ok_or_else(|| Error::Damaged("missing temp_path".into()))?;
    let src = decode::read(&path)?;
    if src.format != Format::Raw {
        return Err(Error::Damaged("not a RAW file".into()));
    }
    let header = raw::header(&src)?;
    let dev = raw::develop(&src, &header)?;
    Ok(ServerOk {
        header: Some(header),
        meta: None,
        pixels: Some((STAGE_FULL, dev, temp_path)),
    })
}
