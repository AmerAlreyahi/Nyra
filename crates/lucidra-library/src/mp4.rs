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
pub(crate) mod tests {
    use super::*;
    use std::io::Cursor;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    /// A tiny MP4 skeleton: ftyp, (mdat), moov with mvhd (`ms` at timescale 1000) and a video
    /// tkhd of `w × h`; `moov_last` puts moov after mdat (a file that was not "fast started").
    pub(crate) fn mp4(ms: u32, w: u32, h: u32, moov_last: bool) -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&ms.to_be_bytes());
        let mut tkhd = vec![0u8; 84];
        tkhd[76..80].copy_from_slice(&(w << 16).to_be_bytes());
        tkhd[80..84].copy_from_slice(&(h << 16).to_be_bytes());
        let trak = boxed(b"trak", &boxed(b"tkhd", &tkhd));
        let moov = boxed(b"moov", &[boxed(b"mvhd", &mvhd), trak].concat());
        let ftyp = boxed(b"ftyp", b"isom\0\0\0\0isom");
        let mdat = boxed(b"mdat", &[0u8; 64]);
        match moov_last {
            false => [ftyp, moov, mdat].concat(),
            true => [ftyp, mdat, moov].concat(),
        }
    }

    fn run(bytes: &[u8]) -> Option<Video> {
        probe(&mut Cursor::new(bytes), bytes.len() as u64)
    }

    #[test]
    fn ac_lib_3_mp4_duration_and_size_wherever_moov_is() {
        for last in [false, true] {
            let v = run(&mp4(42_000, 1920, 1080, last)).expect("parses");
            assert_eq!(v.duration_ms, Some(42_000));
            assert_eq!(v.size, Some((1920, 1080)));
        }
    }

    #[test]
    fn review_a_rotated_phone_video_is_portrait() {
        for (b, c) in [(0x0001_0000u32, 0xFFFF_0000u32), (0xFFFF_0000, 0x0001_0000)] {
            let mut bytes = mp4(1000, 1920, 1080, false);
            // the tkhd body: after the box headers; its matrix at 40..76 (version 0)
            let at = bytes.windows(4).position(|w| w == b"tkhd").unwrap() + 4;
            let m = at + 40;
            bytes[m..m + 4].copy_from_slice(&0u32.to_be_bytes());
            bytes[m + 4..m + 8].copy_from_slice(&b.to_be_bytes());
            bytes[m + 12..m + 16].copy_from_slice(&c.to_be_bytes());
            bytes[m + 16..m + 20].copy_from_slice(&0u32.to_be_bytes());
            assert_eq!(run(&bytes).unwrap().size, Some((1080, 1920)));
        }
        // the identity matrix (and the all-zero one of old writers): as stored
        assert_eq!(
            run(&mp4(1000, 1920, 1080, false)).unwrap().size,
            Some((1920, 1080))
        );
    }

    #[test]
    fn ac_lib_3_truncated_or_junk_video_never_panics() {
        let full = mp4(1000, 640, 360, true);
        for cut in 0..full.len() {
            let _ = run(&full[..cut]);
        }
        assert_eq!(run(b"not a video at all, just text"), None);
        // a box claiming more than the file
        let mut bad = full.clone();
        bad[3] = 0xFF;
        let _ = run(&bad);
        // random bytes
        let mut x = 12345u32;
        let junk: Vec<u8> = (0..4096)
            .map(|_| {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (x >> 16) as u8
            })
            .collect();
        let _ = run(&junk);
    }
}
