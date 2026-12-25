// SPDX-License-Identifier: GPL-3.0-or-later
//! How long a film is and how large its picture, from the head of its file: Matroska (`.mkv`, `.webm`) and AVI, the
//! formats films come in besides MP4 (`mp4`). A few small reads; nothing is decoded, and nothing a file says is
//! trusted beyond its size.
// ponytail: the facts are looked for before the first cluster, where every muxer in use puts them; a file that has
// them at its end (they are then in its seek head) stays without a length.
use std::io::{Read, Seek, SeekFrom};

use crate::mp4::Video;

/// Parts of the file looked at, at most.
const MOST: usize = 256;

/// The facts of the film in `r`, `size` bytes long, if it is one of these formats.
pub fn probe<R: Read + Seek>(r: &mut R, size: u64) -> Option<Video> {
    let mut head = [0u8; 12];
    r.seek(SeekFrom::Start(0)).ok()?;
    r.read_exact(&mut head).ok()?;
    match &head {
        [0x1A, 0x45, 0xDF, 0xA3, ..] => matroska(r, size),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'A', b'V', b'I', b' '] => avi(r),
        _ => None,
    }
}

/// A Matroska number: its length is in its first byte. `id`: the marker stays in it.
fn number<R: Read>(r: &mut R, id: bool) -> Option<(u64, u64)> {
    let mut first = [0u8];
    r.read_exact(&mut first).ok()?;
    let len = first[0].leading_zeros() as usize + 1;
    if len > if id { 4 } else { 8 } {
        return None;
    }
    let mark = if id { 0 } else { 0x80u8 >> (len - 1) };
    let mut value = u64::from(first[0] & !mark);
    let mut rest = [0u8; 7];
    r.read_exact(&mut rest[..len - 1]).ok()?;
    for b in &rest[..len - 1] {
        value = value << 8 | u64::from(*b);
    }
    // (all ones: the size is not known, a stream's)
    let unknown = !id && value == (1 << (7 * len)) - 1;
    Some((if unknown { u64::MAX } else { value }, len as u64))
}

/// Calls `f` with each part in `[at, end)`: its id, where its content is, how long. `false` ends it.
fn parts<R: Read + Seek>(
    r: &mut R,
    (mut at, end): (u64, u64),
    left: &mut usize,
    f: &mut dyn FnMut(&mut R, u64, u64, u64) -> bool,
) -> Option<()> {
    while at < end && *left > 0 {
        *left -= 1;
        r.seek(SeekFrom::Start(at)).ok()?;
        let (id, a) = number(r, true)?;
        let (len, b) = number(r, false)?;
        let from = at.checked_add(a + b)?;
        let len = len.min(end.saturating_sub(from));
        if !f(r, id, from, len) {
            return Some(());
        }
        at = from.checked_add(len)?;
    }
    Some(())
}

fn uint<R: Read + Seek>(r: &mut R, at: u64, len: u64) -> Option<u64> {
    let mut b = [0u8; 8];
    let len = usize::try_from(len).ok().filter(|n| (1..=8).contains(n))?;
    r.seek(SeekFrom::Start(at)).ok()?;
    r.read_exact(&mut b[8 - len..]).ok()?;
    Some(u64::from_be_bytes(b))
}

fn float<R: Read + Seek>(r: &mut R, at: u64, len: u64) -> Option<f64> {
    let bits = uint(r, at, len)?;
    match len {
        4 => Some(f64::from(f32::from_bits(bits as u32))),
        8 => Some(f64::from_bits(bits)),
        _ => None,
    }
}

fn matroska<R: Read + Seek>(r: &mut R, size: u64) -> Option<Video> {
    const SEGMENT: u64 = 0x1853_8067;
    const CLUSTER: u64 = 0x1F43_B675;
    const INFO: u64 = 0x1549_A966;
    const SCALE: u64 = 0x2A_D7B1;
    const DURATION: u64 = 0x4489;
    const TRACKS: u64 = 0x1654_AE6B;
    const TRACK: u64 = 0xAE;
    const VIDEO: u64 = 0xE0;
    const WIDTH: u64 = 0xB0;
    const HEIGHT: u64 = 0xBA;
    let mut left = MOST;
    let (mut scale, mut length) = (1_000_000u64, None);
    let (mut w, mut h) = (None, None);
    let mut segment = None;
    parts(r, (0, size), &mut left, &mut |_, id, at, len| {
        segment = (id == SEGMENT).then_some((at, at + len));
        segment.is_none()
    });
    let mut boxes = vec![segment?];
    // (the few that hold what is looked for are opened, one after the other)
    while let Some(range) = boxes.pop() {
        let mut inner = Vec::new();
        parts(r, range, &mut left, &mut |r, id, at, len| {
            match id {
                CLUSTER => return false,
                INFO | TRACKS | TRACK | VIDEO => inner.push((at, at + len)),
                SCALE => scale = uint(r, at, len).unwrap_or(scale),
                DURATION => length = float(r, at, len),
                WIDTH if w.is_none() => w = uint(r, at, len),
                HEIGHT if h.is_none() => h = uint(r, at, len),
                _ => {}
            }
            true
        });
        boxes.extend(inner.into_iter().rev());
    }
    let ms = length.map(|d| d * scale as f64 / 1_000_000.0);
    Some(facts(ms, w, h))
}

/// The main header of an AVI: `RIFF…AVI LIST…hdrl avih`, then its numbers.
fn avi<R: Read + Seek>(r: &mut R) -> Option<Video> {
    let mut b = [0u8; 72];
    r.seek(SeekFrom::Start(0)).ok()?;
    r.read_exact(&mut b).ok()?;
    (&b[12..16] == b"LIST" && &b[20..28] == b"hdrlavih").then_some(())?;
    let at = |i: usize| u64::from(u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]));
    let (frame_us, frames) = (at(32), at(48));
    let ms = frame_us as f64 * frames as f64 / 1000.0;
    Some(facts(Some(ms), Some(at(64)), Some(at(68))))
}

fn facts(ms: Option<f64>, w: Option<u64>, h: Option<u64>) -> Video {
    // (a year is longer than any film; a picture is no larger than this)
    let ms = ms.filter(|m| m.is_finite() && *m >= 1.0 && *m < 3.2e10);
    let side = |n: Option<u64>| n.filter(|n| (1..=65_535).contains(n)).map(|n| n as u32);
    Video {
        duration_ms: ms.map(|m| m as u64),
        size: side(w).zip(side(h)),
    }
}

#[cfg(test)]
#[path = "film_file_tests.rs"]
mod tests;
