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
        let (kind, body, size) = head(file, at, len)?;
        let kind = &kind;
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

/// A film written in pieces (a fragmented MP4: what screen recorders and cameras write, so a crash
/// loses only the last seconds) without a table of them at the front. A player that wants the table
/// reads the head of every piece, thousands across the whole file, before it shows anything.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pieces {
    /// How long the film says it is, in seconds. `None`: it does not say, or says it only of the part
    /// before the first piece.
    pub length: Option<f64>,
    /// Where the pieces start, in file order, from the table some writers leave at the end. Only the
    /// places: the times beside them are wrong in recordings Windows' own writer made (2 s off,
    /// 2026-12-24), so nothing may seek by them.
    pub at: Vec<u64>,
}

/// More pieces than this are not listed (a table is untrusted input; 8 h of 1 s pieces is 28,800).
const MAX_PIECES: usize = 200_000;
/// The largest table read at the end of a file.
const MAX_TABLE: u64 = 8 << 20;

/// [`Pieces`] of an ISO-BMFF file of `len` bytes; `None`: not one in pieces, or one with its table
/// at the front (`sidx`), which opens fast by itself. Reads the first few box heads, `moov` and the
/// table at the end.
pub fn pieces<F: Read + Seek>(file: &mut F, len: u64) -> Option<Pieces> {
    let mut at = 0u64;
    let mut length = None;
    let mut in_pieces = false;
    for _ in 0..MAX_BOXES {
        let (kind, body, size) = head(file, at, len)?;
        match &kind {
            b"moov" => {
                let n = size - body;
                if n > MAX_MOOV {
                    return None;
                }
                let mut moov = Vec::with_capacity(n as usize);
                file.take(n).read_to_end(&mut moov).ok()?;
                in_pieces = boxes(&moov).any(|(k, _)| k == b"mvex");
                length = (!has_samples(&moov))
                    .then(|| parse_moov(&moov).duration_ms)
                    .flatten()
                    .filter(|ms| *ms > 0)
                    .map(|ms| ms as f64 / 1000.0);
            }
            b"moof" if in_pieces => {
                return Some(Pieces {
                    length,
                    at: table(file, len).unwrap_or_default(),
                });
            }
            b"sidx" => return None,
            _ if at == 0 && &kind != b"ftyp" => return None,
            _ => {}
        }
        at += size;
    }
    None
}

/// The box at `at`: its type, its head's size and its whole size; the file stands at its body.
fn head<F: Read + Seek>(file: &mut F, at: u64, len: u64) -> Option<([u8; 4], u64, u64)> {
    if at.checked_add(8)? > len {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut head = [0u8; 16];
    file.read_exact(&mut head[..8]).ok()?;
    let mut size = u64::from(be32(&head, 0)?);
    let mut body = 8;
    if size == 1 {
        file.read_exact(&mut head[8..]).ok()?;
        size = be64(&head, 8)?;
        body = 16;
    } else if size == 0 {
        size = len - at;
    }
    if size < body || at.checked_add(size)? > len {
        return None;
    }
    Some((head[4..8].try_into().ok()?, body, size))
}

/// `moov` lists samples itself (any track's `stts` has entries): its length is of those alone.
fn has_samples(moov: &[u8]) -> bool {
    fn child<'a>(b: &'a [u8], kind: &[u8]) -> Option<&'a [u8]> {
        boxes(b).find(|(k, _)| *k == kind).map(|(_, b)| b)
    }
    boxes(moov).filter(|(k, _)| *k == b"trak").any(|(_, t)| {
        [&b"mdia"[..], b"minf", b"stbl", b"stts"]
            .iter()
            .try_fold(t, |b, k| child(b, k))
            .and_then(|stts| be32(stts, 4))
            .is_none_or(|entries| entries > 0)
    })
}

/// The places in the `mfra` table that ends the file (its last four bytes are its size).
fn table<F: Read + Seek>(file: &mut F, len: u64) -> Option<Vec<u64>> {
    file.seek(SeekFrom::Start(len.checked_sub(4)?)).ok()?;
    let mut size = [0u8; 4];
    file.read_exact(&mut size).ok()?;
    let size = u64::from(u32::from_be_bytes(size));
    if size > MAX_TABLE {
        return None;
    }
    let (kind, body, whole) = head(file, len.checked_sub(size)?, len)?;
    if &kind != b"mfra" || whole != size {
        return None;
    }
    let mut mfra = Vec::with_capacity((size - body) as usize);
    file.take(size - body).read_to_end(&mut mfra).ok()?;
    let mut at = Vec::new();
    for (_, t) in boxes(&mfra).filter(|(k, _)| *k == b"tfra") {
        let wide = *t.first()? == 1;
        // (three 2-bit fields: how many bytes each of the entry's three numbers takes, less one)
        let lens = be32(t, 8)?;
        let tail = (0..3)
            .map(|i| ((lens >> (2 * i)) & 3) as usize + 1)
            .sum::<usize>();
        let (skip, step) = if wide { (8, 16 + tail) } else { (4, 8 + tail) };
        for e in t.get(16..)?.chunks_exact(step).take(be32(t, 12)? as usize) {
            let place = match wide {
                true => be64(e, skip)?,
                false => u64::from(be32(e, skip)?),
            };
            if place < len && at.len() < MAX_PIECES {
                at.push(place);
            }
        }
    }
    at.sort_unstable();
    at.dedup();
    Some(at)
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
mod tests;
