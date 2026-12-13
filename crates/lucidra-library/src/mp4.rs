// SPDX-License-Identifier: GPL-3.0-or-later
//! A video's duration and frame size from its ISO-BMFF boxes (MP4, M4V, MOV, 3GP: `moov/mvhd` and
//! the first `trak/tkhd` with a size), without mpv (ADR 0013 §4: probing through mpv costs an
//! engine per file). Reads box headers only, skipping `mdat`; `moov` (where it is, start or end)
//! is read whole up to [`MAX_MOOV`]. Anything malformed gives `None`, never a panic.
// ponytail: Matroska / WebM / AVI / MPEG-TS give no duration or size yet (tile without a
// duration badge); add an EBML reader for MKV / WebM (the common case after MP4) when wanted.
use std::io::{Read, Seek, SeekFrom};

/// The most `moov` bytes read (a 3-hour film's index is a few MB).
pub const MAX_MOOV: u64 = 16 << 20;
/// The most top-level boxes looked at before giving up.
const MAX_BOXES: usize = 64;

/// What the boxes say.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Video {
    pub duration_ms: Option<u64>,
    pub size: Option<(u32, u32)>,
}

/// The facts of an ISO-BMFF file of `len` bytes (`None`: not one, or no `moov`).
pub fn probe<F: Read + Seek>(file: &mut F, len: u64) -> Option<Video> {
    let mut at = 0u64;
    for _ in 0..MAX_BOXES {
        if at + 8 > len {
            return None;
        }
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut head = [0u8; 16];
        file.read_exact(&mut head[..8]).ok()?;
        let mut size = u64::from(u32::from_be_bytes(head[..4].try_into().ok()?));
        let kind: [u8; 4] = head[4..8].try_into().ok()?;
        let kind = &kind;
        let mut body = 8u64;
        if size == 1 {
            file.read_exact(&mut head[8..16]).ok()?;
            size = u64::from_be_bytes(head[8..16].try_into().ok()?);
            body = 16;
        } else if size == 0 {
            size = len - at;
        }
        if size < body || at.checked_add(size)? > len {
            return None;
        }
        if at == 0 && kind != b"ftyp" && kind != b"moov" && kind != b"wide" && kind != b"mdat" {
            return None;
        }
        if kind == b"moov" {
            let n = size - body;
            if n > MAX_MOOV {
                return None;
            }
            let mut moov = Vec::with_capacity(n as usize);
            file.take(n).read_to_end(&mut moov).ok()?;
            return Some(parse_moov(&moov));
        }
        at += size;
    }
    None
}

/// The children of a box body: (type, body).
fn boxes(mut b: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        if b.len() < 8 {
            return None;
        }
        let size = u32::from_be_bytes(b[..4].try_into().ok()?) as usize;
        let (head, size) = match size {
            1 if b.len() >= 16 => (
                16,
                usize::try_from(u64::from_be_bytes(b[8..16].try_into().ok()?)).ok()?,
            ),
            0 => (8, b.len()),
            s => (8, s),
        };
        if size < head || size > b.len() {
            return None;
        }
        let kind = &b[4..8];
        let body = &b[head..size];
        b = &b[size..];
        Some((kind, body))
    })
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

fn parse_moov(moov: &[u8]) -> Video {
    let mut v = Video::default();
    for (kind, body) in boxes(moov) {
        match kind {
            b"mvhd" => v.duration_ms = mvhd(body),
            b"trak" if v.size.is_none() => {
                v.size = boxes(body)
                    .find(|(k, _)| *k == b"tkhd")
                    .and_then(|(_, t)| tkhd(t));
            }
            _ => {}
        }
    }
    v
}

/// The movie's duration in ms (version 0: 32-bit fields, 1: 64-bit).
fn mvhd(b: &[u8]) -> Option<u64> {
    let (scale, duration) = match *b.first()? {
        0 => (be32(b, 12)?, u64::from(be32(b, 16)?)),
        1 => (be32(b, 20)?, be64(b, 24)?),
        _ => return None,
    };
    if scale == 0 || duration == u64::from(u32::MAX) || duration == u64::MAX {
        return None;
    }
    u64::try_from(u128::from(duration) * 1000 / u128::from(scale)).ok()
}

/// The track's display size (16.16 fixed point at the box's end), turned by its matrix: a phone
/// video filmed upright is stored landscape with a 90° (or 270°) matrix, and is shown portrait.
/// `None` for 0 × 0 (audio).
fn tkhd(b: &[u8]) -> Option<(u32, u32)> {
    let at = match *b.first()? {
        0 => 76,
        1 => 88,
        _ => return None,
    };
    let (w, h) = (be32(b, at)? >> 16, be32(b, at + 4)? >> 16);
    if !(w > 0 && h > 0 && w <= 65_535 && h <= 65_535) {
        return None;
    }
    // the matrix { a b u / c d v / x y w } sits just before the size; a quarter turn has a = d = 0
    let m = at - 36;
    let (a, bb, c, d) = (
        be32(b, m)?,
        be32(b, m + 4)?,
        be32(b, m + 12)?,
        be32(b, m + 16)?,
    );
    let quarter = a == 0 && d == 0 && bb != 0 && c != 0;
    Some(if quarter { (h, w) } else { (w, h) })
}

#[cfg(test)]
#[path = "mp4_tests.rs"]
pub(crate) mod tests;
