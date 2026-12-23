// SPDX-License-Identifier: GPL-3.0-or-later
//! A photo file turned by quarters (owner 2026-12-23: "fully changed, even using different app"),
//! with nothing of the picture lost: a JPEG and a HEIC keep every compressed byte and only say
//! the new way up (the EXIF orientation, the `irot` property: what cameras write and every app
//! reads); a PNG has no such note other apps follow, so its pixels are turned, which is lossless.
//! Pure (bytes in, bytes out); the result is read back and checked before it is given. The caller
//! puts it in the file's place (`lucidra_platform::replace`).
use std::path::Path;

use super::Format;
use super::heic::sniff;
use super::orient::Orientation;
use super::probe::{Probe, probe};

mod png;

/// Why a file cannot be turned (it is left as it is).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// This kind of picture cannot say it is turned, or not without losing quality or its frames.
    Unsupported,
    /// The file is not what its kind promises, or the turned one did not read back right.
    Damaged(&'static str),
}

impl Orientation {
    /// This orientation, then `quarters` clockwise as seen.
    pub fn turned(self, quarters: u8) -> Orientation {
        const UPRIGHT: [u32; 4] = [1, 6, 3, 8];
        const MIRRORED: [u32; 4] = [2, 7, 4, 5];
        let tag = u32::from(self.tag());
        let ring = if UPRIGHT.contains(&tag) {
            UPRIGHT
        } else {
            MIRRORED
        };
        let at = ring.iter().position(|t| *t == tag).unwrap_or(0);
        Orientation::new(ring[(at + usize::from(quarters)) % 4])
    }

    /// The picture is seen mirrored (2, 4, 5, 7).
    fn mirrored(self) -> bool {
        matches!(self.tag(), 2 | 4 | 5 | 7)
    }
}

/// `file` (the bytes of `path`) as it must be to show `quarters` (clockwise) further.
// ponytail: WebP, TIFF, BMP, GIF, JPEG XL and RAW are refused (the turn is then the view's only);
// add a kind here when someone misses it.
pub fn turned(file: &[u8], path: &Path, quarters: u8) -> Result<Vec<u8>, Refused> {
    let quarters = quarters % 4;
    let format = Format::detect(file, path).ok_or(Refused::Unsupported)?;
    let before = probe(file, path).ok_or(Refused::Damaged("not readable"))?;
    let out = match format {
        Format::Jpeg => jpeg(
            file,
            Orientation::new(before.orientation.into()).turned(quarters),
        )?,
        Format::Heic => heic(file, quarters)?,
        Format::Png => {
            // (pixels under a mirroring note turn the other way to be seen turning this way)
            let seen = Orientation::new(before.orientation.into());
            let pixels = if seen.mirrored() {
                (4 - quarters) % 4
            } else {
                quarters
            };
            png::turned(file, pixels)?
        }
        _ => return Err(Refused::Unsupported),
    };
    let after = probe(&out, path).ok_or(Refused::Damaged("the turned file does not read"))?;
    match same_photo_turned(file, &out, &before, &after, format, quarters) {
        true => Ok(out),
        false => Err(Refused::Damaged("the turned file does not match")),
    }
}

/// The new file is the old photo, turned: its size, its way up, when and with what it was taken.
fn same_photo_turned(
    old: &[u8],
    new: &[u8],
    before: &Probe,
    after: &Probe,
    format: Format,
    quarters: u8,
) -> bool {
    let turn = |(w, h): (u32, u32)| if quarters % 2 == 1 { (h, w) } else { (w, h) };
    let way_up = match format {
        Format::Jpeg => {
            let want = Orientation::new(before.orientation.into()).turned(quarters);
            after.orientation == want.tag()
        }
        Format::Heic => match (sniff::info(old), sniff::info(new)) {
            (Some(a), Some(b)) => {
                let was = Orientation::new(a.exif_orientation.into());
                (b.width, b.height) == turn((a.width, a.height))
                    && Orientation::new(b.exif_orientation.into()) == was.turned(quarters)
            }
            _ => false,
        },
        _ => after.orientation == before.orientation,
    };
    way_up
        && after.format == before.format
        && after.size == before.size.map(turn)
        && (after.taken_secs, &after.camera) == (before.taken_secs, &before.camera)
}

const EXIF: &[u8] = b"Exif\0\0";
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// A segment's length field counts itself and is 16 bits.
const MAX_SEGMENT: usize = 0xffff;

/// The JPEG with its EXIF orientation set (its EXIF is added when it has none). Every byte from
/// the first table to the end is the old one.
fn jpeg(file: &[u8], to: Orientation) -> Result<Vec<u8>, Refused> {
    let damaged = Refused::Damaged("a JPEG with a broken header");
    if !file.starts_with(&[0xff, 0xd8]) {
        return Err(damaged);
    }
    let mut out = Vec::with_capacity(file.len() + 64);
    out.extend_from_slice(&file[..2]);
    let (mut at, mut said) = (2, false);
    // (a new EXIF segment goes first, but after a JFIF one, where readers look for it)
    let mut insert = 2;
    loop {
        let head = file.get(at..at + 4).ok_or(damaged.clone())?;
        if head[0] != 0xff {
            return Err(damaged);
        }
        // (fill bytes before a marker)
        if head[1] == 0xff {
            out.push(0xff);
            at += 1;
            continue;
        }
        // the application segments only: the picture starts after them
        let app = (0xe0..=0xef).contains(&head[1]) || head[1] == 0xfe;
        if !app {
            break;
        }
        let len = usize::from(u16::from_be_bytes([head[2], head[3]]));
        let body = (file.get(at + 4..at + 2 + len)).ok_or(damaged.clone())?;
        let new = match (head[1], said) {
            (0xe1, false) if body.starts_with(EXIF) => {
                said = true;
                let tiff = tiff_oriented(&body[EXIF.len()..], to).ok_or(damaged.clone())?;
                [EXIF, &tiff].concat()
            }
            (0xe1, _) if body.starts_with(XMP) => xmp_oriented(body, to),
            _ => body.to_vec(),
        };
        push_segment(&mut out, head[1], &new)?;
        at += 2 + len;
        if head[1] == 0xe0 && insert == 2 {
            insert = out.len();
        }
    }
    if !said {
        let mut segment = Vec::new();
        let tiff = tiff_oriented(b"MM\0*\0\0\0\x08\0\0\0\0\0\0", to).ok_or(damaged)?;
        push_segment(&mut segment, 0xe1, &[EXIF, &tiff].concat())?;
        out.splice(insert..insert, segment);
    }
    out.extend_from_slice(&file[at..]);
    Ok(out)
}

fn push_segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) -> Result<(), Refused> {
    let len = body.len() + 2;
    if len > MAX_SEGMENT {
        return Err(Refused::Unsupported);
    }
    out.extend_from_slice(&[0xff, marker]);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(body);
    Ok(())
}

/// The EXIF block (a small TIFF) with its orientation set: in place when it has one, else with a
/// copy of its first directory at the end that has it (nothing else moves, so every offset holds).
fn tiff_oriented(tiff: &[u8], to: Orientation) -> Option<Vec<u8>> {
    const ORIENTATION: u16 = 0x0112;
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |at: usize| {
        let b: [u8; 2] = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let u32_at = |at: usize| {
        let b: [u8; 4] = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    };
    let b16 = |v: u16| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let b32 = |v: u32| {
        if little {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let mut entry = [0u8; 12];
    entry[..2].copy_from_slice(&b16(ORIENTATION));
    entry[2..4].copy_from_slice(&b16(3)); // SHORT
    entry[4..8].copy_from_slice(&b32(1));
    entry[8..10].copy_from_slice(&b16(to.tag().into()));

    let first = u32_at(4)? as usize;
    let count = usize::from(u16_at(first)?);
    let entries = tiff.get(first + 2..first + 2 + count * 12)?;
    let mut out = tiff.to_vec();
    if let Some(i) = (0..count).find(|i| u16_at(first + 2 + i * 12) == Some(ORIENTATION)) {
        let at = first + 2 + i * 12;
        out[at..at + 12].copy_from_slice(&entry);
        return Some(out);
    }
    // (a directory is kept in the order of its tags)
    let before = (0..count)
        .take_while(|i| u16_at(first + 2 + i * 12).is_some_and(|t| t < ORIENTATION))
        .count();
    let next = u32_at(first + 2 + count * 12)?;
    if out.len() % 2 == 1 {
        out.push(0);
    }
    let at = out.len() as u32;
    out.extend_from_slice(&b16(count as u16 + 1));
    out.extend_from_slice(&entries[..before * 12]);
    out.extend_from_slice(&entry);
    out.extend_from_slice(&entries[before * 12..]);
    out.extend_from_slice(&b32(next));
    out[4..8].copy_from_slice(&b32(at));
    Some(out)
}

/// An XMP packet that repeats the orientation says the new one too (Adobe's apps may read it).
fn xmp_oriented(body: &[u8], to: Orientation) -> Vec<u8> {
    let mut out = body.to_vec();
    for key in [
        &b"tiff:Orientation=\""[..],
        b"tiff:Orientation='",
        b"<tiff:Orientation>",
    ] {
        let found = body.windows(key.len()).position(|w| w == key);
        if let Some(at) = found.map(|i| i + key.len())
            && body.get(at).is_some_and(|c| (b'1'..=b'8').contains(c))
            && body.get(at + 1).is_some_and(|c| b"\"'<".contains(c))
        {
            out[at] = b'0' + to.tag();
        }
    }
    out
}

/// The HEIC with its turn property (`irot`) changed: one byte for the photo, its thumbnail and
/// its depth or gain map alike. A file without the property, with a mirror, or whose turns differ
/// is refused (a new property would move every offset in the file).
fn heic(file: &[u8], quarters: u8) -> Result<Vec<u8>, Refused> {
    let turns = sniff::turns(file).ok_or(Refused::Unsupported)?;
    let angle = file[turns[0]] & 3;
    if turns.iter().any(|at| file[*at] & 3 != angle) {
        return Err(Refused::Unsupported);
    }
    let mut out = file.to_vec();
    for at in turns {
        // (the property counts quarters counter-clockwise)
        out[at] = (out[at] & !3) | ((angle + 4 - quarters) % 4);
    }
    Ok(out)
}

/// The most memory a PNG's pixels may take (they are held twice: the old and the turned ones).
const MAX_PIXELS: usize = 1 << 30;

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
