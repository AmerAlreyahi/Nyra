// SPDX-License-Identifier: GPL-3.0-or-later
//! The wallpaper copy (docs/specs/wallpaper.md AC-WP-2): the photo as the Viewer shows it (upright,
//! converted to sRGB, through the same decode path), cut down to what the screen can use and written
//! as a JPEG in Lucidra's own folder. The photo itself is only read (AGENTS rule 6). Blocking and
//! CPU-heavy: run on a worker thread.
use std::path::Path;

use super::decode::{self, Error, Rgba, Source};
use super::{resample, thumb};

/// The copy's JPEG quality (spec WP: q92; a wallpaper is looked at for hours, a thumbnail for a second).
pub const QUALITY: u8 = 92;

/// The size the copy is cut to for a screen of `room` px: never larger than the photo, and never
/// more pixels than the screen's Fill can show 1:1, that is the photo scaled until it covers the
/// screen. (Fitting inside the screen instead would make a portrait photo a thin strip that the
/// OS then stretches to the screen's width.)
pub fn cut(width: u32, height: u32, room: (u32, u32)) -> (u32, u32) {
    let k = (f64::from(room.0.max(1)) / f64::from(width))
        .max(f64::from(room.1.max(1)) / f64::from(height))
        .min(1.0);
    (
        ((f64::from(width) * k).round() as u32).max(1),
        ((f64::from(height) * k).round() as u32).max(1),
    )
}

/// Writes the wallpaper copy of the photo at `photo` for a screen of `room` px to `dest` (its folder
/// is made; the file appears whole or not at all). The size it was cut to.
// ponytail: a RAW photo is cut from its embedded preview when it has one of at least 640 px (what
// the Viewer shows first), not from a full develop: a soft wallpaper on a big screen. Develop the
// RAW at the screen's size when an owner test shows it.
pub fn write_copy(photo: &Path, room: (u32, u32), dest: &Path) -> Result<(u32, u32), Error> {
    let src = decode::read(photo)?;
    let header = decode::header(&src)?;
    let want = cut(header.width, header.height, room);
    let (px, size) = shown(src, &header, want)?;
    let bytes = thumb::jpeg(&px, QUALITY).ok_or_else(|| Error::Damaged("jpeg encode".into()))?;
    let io = |e: std::io::Error| Error::Io(e.to_string());
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    // (the OS may read the file the moment it is named: write beside it, then rename)
    let tmp = dest.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(io)?;
    std::fs::rename(&tmp, dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        io(e)
    })?;
    Ok(size)
}

/// The photo upright, in sRGB, exactly `want` px, opaque (transparency is laid on black).
fn shown(
    src: Source,
    header: &decode::Header,
    want: (u32, u32),
) -> Result<(Rgba, (u32, u32)), Error> {
    let mut px = decode::screen(&src, header, want)?;
    // (the file's bytes are not needed again: the reduction below is the memory peak)
    drop(src);
    // opaque first: a filter must not smear a transparent pixel's colour into its neighbours
    if decode::has_alpha(&px) {
        for p in px.pixels.as_chunks_mut::<4>().0 {
            let a = u16::from(p[3]);
            for c in &mut p[..3] {
                *c = ((u16::from(*c) * a + 127) / 255) as u8;
            }
            p[3] = 255;
        }
    }
    if (px.width, px.height) != want && px.width >= want.0 && px.height >= want.1 {
        // halve with the library's area average only while the result stays at least twice the
        // target (a box filter aliases near 1:1: a zone plate lost 2.8 dB, moire on fabric), then
        // the last step is a streaming Lanczos-3 (`resample`): `image`'s own resize took 245 MB of
        // f32 scratch and 400 ms for 24 MP -> 4K
        px = decode::halve_to(px, Some((want.0 * 2, want.1 * 2)), u32::MAX);
        if (px.width, px.height) != want {
            px = resample::reduce(&px, want.0, want.1);
        }
    }
    let size = (px.width, px.height);
    Ok((px, size))
}

#[cfg(test)]
#[path = "wallpaper_tests.rs"]
mod tests;
