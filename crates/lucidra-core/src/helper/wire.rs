// SPDX-License-Identifier: GPL-3.0-or-later
//! Wire format shared by every helper: `[u32 le_len][payload]` frames, a little-endian
//! encoder/decoder, and the frames the plumbing itself sends. A payload starts with the request id
//! (`u64`, never reused) and then an op (request) or a status (reply).
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// `[id 0][OP_CANCEL][target id u64]`: stop the running request with that id. Ops 1 and 2 are the
/// job's own; this one belongs to the plumbing.
pub const OP_CANCEL: u8 = 3;

pub const STATUS_OK: u8 = 0;
pub const STATUS_ERR: u8 = 1;
/// The first frame a helper writes: `[id 0][STATUS_HELLO][job's own bytes]`.
pub const STATUS_HELLO: u8 = 2;
/// `[id][STATUS_UNSTOPPABLE]`: sent once, before a stage a Cancel cannot stop. From there the app
/// kills the helper instead of waiting for it (about 70 ms to respawn).
pub const STATUS_UNSTOPPABLE: u8 = 3;
/// `[id][STATUS_PART][bytes]`: one piece of the answer, before the final OK/ERR frame (a frame
/// grab sends each picture as it is made). The app's callback may stop the rest by returning
/// `false`: that sends a Cancel.
pub const STATUS_PART: u8 = 4;

/// Writes one frame.
pub fn write_frame<W: Write + ?Sized>(w: &mut W, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "frame too large"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(payload)?;
    w.flush()
}

/// Reads one frame (`Ok(None)` at a clean end of stream). A frame over `max` or cut short is
/// `InvalidData`.
pub fn read_frame(r: &mut impl Read, max: usize) -> std::io::Result<Option<Vec<u8>>> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
    if len > max {
        return Err(bad("helper frame exceeds limit"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)
        .map_err(|_| bad("truncated helper frame"))?;
    Ok(Some(buf))
}

/// `[id 0][STATUS_HELLO][protocol u32][version][build id]`: the helper's first frame; the app only
/// talks to a helper whose hello equals its own (same protocol, version and build).
pub fn hello_frame(protocol: u32, version: &str, build_id: &str) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(0);
    enc.u8(STATUS_HELLO);
    enc.u32(protocol);
    enc.bytes(version.as_bytes());
    enc.bytes(build_id.as_bytes());
    enc.buf
}

pub fn cancel_frame(target: u64) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(0);
    enc.u8(OP_CANCEL);
    enc.u64(target);
    enc.buf
}

/// The id a Cancel frame points at (`None` for any other frame).
pub fn cancel_target(frame: &[u8]) -> Option<u64> {
    let mut dec = Decoder::new(frame);
    (dec.u64()? == 0 && dec.u8()? == OP_CANCEL).then(|| dec.u64())?
}

pub fn unstoppable_frame(req_id: u64) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_UNSTOPPABLE);
    enc.buf
}

pub fn part_frame(req_id: u64, bytes: &[u8]) -> Vec<u8> {
    let mut enc = Encoder::new();
    enc.u64(req_id);
    enc.u8(STATUS_PART);
    enc.buf.extend_from_slice(bytes);
    enc.buf
}

/// The bytes of a [`part_frame`] for `req_id` (`None` for any other frame).
pub fn part_of(frame: &[u8], req_id: u64) -> Option<&[u8]> {
    let mut dec = Decoder::new(frame);
    (dec.u64()? == req_id && dec.u8()? == STATUS_PART).then(|| &frame[9..])
}

pub struct Encoder {
    pub buf: Vec<u8>,
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Encoder {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(256),
        }
    }
    pub fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    pub fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f64(&mut self, v: f64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    pub fn bytes(&mut self, b: &[u8]) {
        self.u32(b.len() as u32);
        self.buf.extend_from_slice(b);
    }
    pub fn opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(v) => {
                self.u8(1);
                self.bytes(v.as_bytes());
            }
            None => self.u8(0),
        }
    }
    pub fn opt_f64(&mut self, v: Option<f64>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.f64(x);
            }
            None => self.u8(0),
        }
    }
    pub fn opt_u32(&mut self, v: Option<u32>) {
        match v {
            Some(x) => {
                self.u8(1);
                self.u32(x);
            }
            None => self.u8(0),
        }
    }
    pub fn path(&mut self, p: &Path) {
        let raw = path_to_bytes(p);
        self.bytes(&raw);
    }
}

pub struct Decoder<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Decoder<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    pub fn f64(&mut self) -> Option<f64> {
        Some(f64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        self.take(len)
    }
    pub fn opt_str(&mut self) -> Option<Option<String>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(String::from_utf8_lossy(self.bytes()?).into_owned())),
            _ => None,
        }
    }
    pub fn opt_f64(&mut self) -> Option<Option<f64>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.f64()?)),
            _ => None,
        }
    }
    pub fn opt_u32(&mut self) -> Option<Option<u32>> {
        match self.u8()? {
            0 => Some(None),
            1 => Some(Some(self.u32()?)),
            _ => None,
        }
    }
    pub fn path(&mut self) -> Option<PathBuf> {
        bytes_to_path(self.bytes()?)
    }
}

#[cfg(unix)]
pub fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    p.as_os_str().as_bytes().to_vec()
}

#[cfg(unix)]
pub fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(PathBuf::from(OsString::from(std::ffi::OsStr::from_bytes(
        b,
    ))))
}

#[cfg(windows)]
pub fn path_to_bytes(p: &Path) -> Vec<u8> {
    use std::os::windows::ffi::OsStrExt;
    p.as_os_str()
        .encode_wide()
        .flat_map(|w| w.to_le_bytes())
        .collect()
}

#[cfg(windows)]
pub fn bytes_to_path(b: &[u8]) -> Option<PathBuf> {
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
