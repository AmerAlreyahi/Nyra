// SPDX-License-Identifier: GPL-3.0-or-later
//! Wire format of the `lucidra-raw` helper: length-prefixed frames, the little-endian
//! encoder/decoder, request/response layout.
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::image::decode::{Error, Header, Rgba};
use crate::image::format::Format;
use crate::image::meta::Meta;
use crate::image::orient::Orientation;

/// Pixel buffers up to this size travel inline in the stdout frame; larger ones use the
/// parent-created temp file (~1.5× cheaper than the pipe for 24 MP RGBA8, ADR 0017).
pub(super) const INLINE_PIXEL_LIMIT: usize = 4 << 20;
/// Maximum temp-file pixel payload the parent will read back (8192 × 8192 × 4 = 256 MiB).
pub(super) const MAX_TEMP_PIXELS: u64 = 268_435_456;
/// Maximum stdout/stdin frame size: the largest pixel payload plus slack. Payloads over
/// `INLINE_PIXEL_LIMIT` use the temp file; they travel in a frame only when there is none
/// (the private directory is unusable): slower, but it works.
pub(super) const MAX_FRAME: usize = MAX_TEMP_PIXELS as usize + (1 << 20);

pub(super) const OP_OPEN: u8 = 1;
pub(super) const OP_FULL: u8 = 2;

pub(super) const FLAG_ALLOW_DEVELOP: u8 = 1 << 0;
pub(super) const FLAG_THUMB_ONLY: u8 = 1 << 1;

/// Reply statuses and the hello/cancel/unstoppable frames are the plumbing's (`wire`).
/// Bumped whenever the frames change.
pub(super) const PROTOCOL: u32 = 1;

pub(super) const PIXEL_NONE: u8 = 0;
pub(super) const PIXEL_INLINE: u8 = 1;
pub(super) const PIXEL_TEMP_FILE: u8 = 2;

pub(super) const STAGE_SCREEN: u8 = 1;
pub(super) const STAGE_FULL: u8 = 2;

// --- Framing & binary codec (shared with every helper: `lucidra_core::helper::wire`) ---

use lucidra_core::helper::wire::{self, STATUS_ERR, STATUS_OK};
pub(super) use lucidra_core::helper::wire::{Decoder, Encoder};

/// What the helper returns for a successful request.
pub(super) struct ServerOk {
    pub(super) header: Option<Header>,
    pub(super) meta: Option<Meta>,
    pub(super) pixels: Option<(u8, Rgba, PathBuf)>,
}

pub(super) fn encode_ok(req_id: u64, ok: &ServerOk) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_OK);
    match ok.header {
        Some(h) => {
            enc.u8(1);
            enc.u32(h.width);
            enc.u32(h.height);
            enc.u8(h.orientation.tag());
            enc.u64(h.file_bytes);
        }
        None => enc.u8(0),
    }
    match &ok.meta {
        Some(m) => {
            enc.u8(1);
            enc.opt_str(m.taken.as_deref());
            enc.opt_str(m.camera.as_deref());
            enc.opt_str(m.lens.as_deref());
            enc.opt_f64(m.f_number);
            enc.opt_f64(m.exposure);
            enc.opt_u32(m.iso);
            enc.opt_f64(m.focal_mm);
            match m.gps {
                Some((lat, lon)) => {
                    enc.u8(1);
                    enc.f64(lat);
                    enc.f64(lon);
                }
                None => enc.u8(0),
            }
        }
        None => enc.u8(0),
    }
    match &ok.pixels {
        None => enc.u8(PIXEL_NONE),
        Some((stage, rgba, temp_path)) => {
            // Over the inline limit the temp file is used when the app made one and it takes the
            // pixels; otherwise they go in the frame (the pipe), never an error.
            let in_temp = rgba.pixels.len() > super::inline_pixel_limit()
                && !temp_path.as_os_str().is_empty()
                && super::guard::open_for_write(temp_path)
                    .and_then(|mut f| f.write_all(&rgba.pixels))
                    .is_ok();
            if in_temp {
                enc.u8(PIXEL_TEMP_FILE);
                enc.u8(*stage);
                enc.u32(rgba.width);
                enc.u32(rgba.height);
                enc.u64(rgba.pixels.len() as u64);
            } else {
                enc.u8(PIXEL_INLINE);
                enc.u8(*stage);
                enc.u32(rgba.width);
                enc.u32(rgba.height);
                enc.bytes(&rgba.pixels);
            }
        }
    }
    enc.buf
}

pub(super) fn encode_err(req_id: u64, err: &Error) -> Vec<u8> {
    let (code, msg): (u8, &str) = match err {
        Error::Missing => (0, ""),
        Error::Denied => (1, ""),
        Error::Io(s) => (2, s),
        Error::Empty => (3, ""),
        Error::Unsupported(s) => (4, s),
        Error::Damaged(s) => (5, s),
        Error::TooLarge => (6, ""),
        Error::Crashed => (7, ""),
        // (HEIC never goes through the RAW helper: this arm is for the match to be total)
        Error::NoDecoder(_) => (5, "no HEIC decoder"),
    };
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_ERR);
    enc.u8(code);
    enc.bytes(msg.as_bytes());
    enc.buf
}

pub(super) struct DecodedResponse {
    pub(super) header: Option<Header>,
    pub(super) meta: Option<Meta>,
    pub(super) pixels: Option<(u8, Rgba)>,
}

pub(super) fn decode_response(
    expected_id: u64,
    buf: &[u8],
    temp_path: &Path,
) -> Result<DecodedResponse, Error> {
    let mut dec = Decoder::new(buf);
    let bad = || Error::Damaged("corrupt helper response".into());
    let req_id = dec.u64().ok_or_else(bad)?;
    if req_id != expected_id {
        return Err(bad());
    }
    let status = dec.u8().ok_or_else(bad)?;
    if status == STATUS_ERR {
        let code = dec.u8().ok_or_else(bad)?;
        let msg = String::from_utf8_lossy(dec.bytes().ok_or_else(bad)?).into_owned();
        return Err(match code {
            0 => Error::Missing,
            1 => Error::Denied,
            2 => Error::Io(msg),
            3 => Error::Empty,
            4 => Error::Unsupported(msg),
            5 => Error::Damaged(msg),
            6 => Error::TooLarge,
            _ => Error::Damaged(msg),
        });
    }
    if status != STATUS_OK {
        return Err(bad());
    }
    let header = match dec.u8().ok_or_else(bad)? {
        0 => None,
        1 => Some(Header {
            format: Format::Raw,
            width: dec.u32().ok_or_else(bad)?,
            height: dec.u32().ok_or_else(bad)?,
            orientation: Orientation::new(u32::from(dec.u8().ok_or_else(bad)?)),
            file_bytes: dec.u64().ok_or_else(bad)?,
        }),
        _ => return Err(bad()),
    };
    let meta = match dec.u8().ok_or_else(bad)? {
        0 => None,
        1 => Some(Meta {
            taken: dec.opt_str().ok_or_else(bad)?,
            camera: dec.opt_str().ok_or_else(bad)?,
            lens: dec.opt_str().ok_or_else(bad)?,
            f_number: dec.opt_f64().ok_or_else(bad)?,
            exposure: dec.opt_f64().ok_or_else(bad)?,
            iso: dec.opt_u32().ok_or_else(bad)?,
            focal_mm: dec.opt_f64().ok_or_else(bad)?,
            gps: match dec.u8().ok_or_else(bad)? {
                0 => None,
                1 => Some((dec.f64().ok_or_else(bad)?, dec.f64().ok_or_else(bad)?)),
                _ => return Err(bad()),
            },
        }),
        _ => return Err(bad()),
    };
    let pixels = match dec.u8().ok_or_else(bad)? {
        PIXEL_NONE => None,
        PIXEL_INLINE => {
            let stage = dec.u8().ok_or_else(bad)?;
            let width = dec.u32().ok_or_else(bad)?;
            let height = dec.u32().ok_or_else(bad)?;
            let px = dec.bytes().ok_or_else(bad)?.to_vec();
            let expected = (width as usize)
                .checked_mul(height as usize)
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(bad)?;
            if px.len() != expected {
                return Err(bad());
            }
            Some((
                stage,
                Rgba {
                    width,
                    height,
                    pixels: px,
                },
            ))
        }
        PIXEL_TEMP_FILE => {
            let stage = dec.u8().ok_or_else(bad)?;
            let width = dec.u32().ok_or_else(bad)?;
            let height = dec.u32().ok_or_else(bad)?;
            let len = dec.u64().ok_or_else(bad)?;
            let expected = u64::from(width)
                .checked_mul(u64::from(height))
                .and_then(|n| n.checked_mul(4))
                .ok_or_else(bad)?;
            if len != expected || len > MAX_TEMP_PIXELS {
                return Err(Error::TooLarge);
            }
            let f = File::open(temp_path).map_err(|e| Error::Io(e.to_string()))?;
            let mut px = Vec::with_capacity(len as usize);
            f.take(len + 1)
                .read_to_end(&mut px)
                .map_err(|e| Error::Io(e.to_string()))?;
            if px.len() as u64 != len {
                return Err(bad());
            }
            Some((
                stage,
                Rgba {
                    width,
                    height,
                    pixels: px,
                },
            ))
        }
        _ => return Err(bad()),
    };
    Ok(DecodedResponse {
        header,
        meta,
        pixels,
    })
}

pub(super) fn encode_hello() -> Vec<u8> {
    wire::hello_frame(
        PROTOCOL,
        env!("CARGO_PKG_VERSION"),
        lucidra_build_id::BUILD_ID,
    )
}

/// True when `frame` is a hello from a helper of this very build (same protocol, version and
/// build id). The hub compares the frame itself; this names the rule for the test.
#[cfg(all(test, unix))]
pub(super) fn is_current_hello(frame: &[u8]) -> bool {
    frame == encode_hello()
}
