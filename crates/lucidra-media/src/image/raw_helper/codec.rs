// SPDX-License-Identifier: GPL-3.0-or-later
//! Wire format of the `lucidra-raw` helper: length-prefixed frames, the little-endian
//! encoder/decoder, request/response layout.
use std::ffi::OsString;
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
/// `[id 0][OP_CANCEL][target id u64]`: stop the running request with that id between stages.
pub(super) const OP_CANCEL: u8 = 3;

pub(super) const FLAG_ALLOW_DEVELOP: u8 = 1 << 0;
pub(super) const FLAG_THUMB_ONLY: u8 = 1 << 1;

pub(super) const STATUS_OK: u8 = 0;
pub(super) const STATUS_ERR: u8 = 1;
/// The first frame a helper writes: `[id 0][STATUS_HELLO][protocol u32][version][build id]`.
pub(super) const STATUS_HELLO: u8 = 2;
/// `[id][STATUS_DEVELOPING]`: sent once, before the long develop stage of a request. A Cancel that
/// reaches a request past this point kills the helper (a develop does not stop between stages).
pub(super) const STATUS_DEVELOPING: u8 = 3;
/// Bumped whenever the frames change.
pub(super) const PROTOCOL: u32 = 1;

pub(super) const PIXEL_NONE: u8 = 0;
pub(super) const PIXEL_INLINE: u8 = 1;
pub(super) const PIXEL_TEMP_FILE: u8 = 2;

pub(super) const STAGE_SCREEN: u8 = 1;
pub(super) const STAGE_FULL: u8 = 2;

// --- Framing & binary codec ---

pub(super) fn write_frame(w: &mut impl Write, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

pub(super) fn read_frame(r: &mut impl Read) -> Result<Option<Vec<u8>>, Error> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(Error::Io(e.to_string())),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > MAX_FRAME {
        return Err(Error::Damaged("helper frame exceeds limit".into()));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)
        .map_err(|_| Error::Damaged("truncated helper frame".into()))?;
    Ok(Some(buf))
}

pub(super) struct Encoder {
    pub(super) buf: Vec<u8>,
}

impl Encoder {
    pub(super) fn new() -> Self {
        Self {
            buf: Vec::with_capacity(256),
        }
    }
    pub(super) fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    pub(super) fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub(super) fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub(super) fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub(super) fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.buf.extend_from_slice(b);
    }
    pub(super) fn opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(v) => {
                self.u8(1);
                self.bytes(v.as_bytes());
            }
            None => self.u8(0),
        }
    }
    pub(super) fn opt_f64(&mut self, v: Option<f64>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.f64(x);
            }
            None => self.u8(0),
        }
    }
    pub(super) fn opt_u32(&mut self, v: Option<u32>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.u32(x);
            }
            None => self.u8(0),
        }
    }
    pub(super) fn path(&mut self, p: &Path) {
        let raw = path_to_bytes(p);
        self.bytes(&raw);
    }
}

pub(super) struct Decoder<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Decoder<'a> {
    pub(super) fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub(super) fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
    pub(super) fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub(super) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub(super) fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    pub(super) fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    pub(super) fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
    pub(super) fn opt_str(&mut self) -> Option<Option<String>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(String::from_utf8_lossy(self.bytes()?).into_owned())),
            _ => None,
        }
    }
    pub(super) fn opt_f64(&mut self) -> Option<Option<f64>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.f64()?)),
            _ => None,
        }
    }
    pub(super) fn opt_u32(&mut self) -> Option<Option<u32>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.u32()?)),
            _ => None,
        }
    }
    pub(super) fn path(&mut self) -> Option<PathBuf> {
        bytes_to_path(self.bytes()?)
    }
}

#[cfg(unix)]
pub(super) fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
pub(super) fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(OsString::from(std::ffi::OsStr::from_bytes(
        b,
    ))))
}

#[cfg(windows)]
pub(super) fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(|w| w.to_le_bytes())
        .collect()
}

#[cfg(windows)]
pub(super) fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let wide: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    Some(PathBuf::from(OsString::from_wide(&wide)))
}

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
    let mut enc = Encoder::new();
    enc.u64(0);
    enc.u8(STATUS_HELLO);
    enc.u32(PROTOCOL);
    enc.bytes(env!("CARGO_PKG_VERSION").as_bytes());
    enc.bytes(env!("LUCIDRA_BUILD_ID").as_bytes());
    enc.buf
}

/// True when `frame` is a hello from a helper of this very build (same protocol, version and
/// build id).
pub(super) fn is_current_hello(frame: &[u8]) -> bool {
    frame == encode_hello()
}

pub(super) fn encode_developing(req_id: u64) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_DEVELOPING);
    enc.buf
}

/// True when `frame` is the develop notice of request `req_id`.
pub(super) fn is_developing(frame: &[u8], req_id: u64) -> bool {
    frame == encode_developing(req_id)
}

/// The id a Cancel frame points at (`None` for any other frame).
pub(super) fn cancel_target(frame: &[u8]) -> Option<u64> {
    let mut dec = Decoder::new(frame);
    (dec.u64()? == 0 && dec.u8()? == OP_CANCEL).then(|| dec.u64())?
}
