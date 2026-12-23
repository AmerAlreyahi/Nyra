// SPDX-License-Identifier: GPL-3.0-or-later
//! The levels of a decode as pictures: handles, mirroring.

use super::*;

/// `px` as a level on its way to the GPU (on the pool: the histogram and the alpha scan too).
pub(super) fn level(
    path: &Path,
    generation: u64,
    stage: Stage,
    px: media::Rgba,
    turn: Turn,
    screen: bool,
) -> Done {
    let (alpha, histogram) = match screen {
        true => (
            Some(media::decode::has_alpha(&px)),
            Some(Histogram::of_rgba(&px.pixels)),
        ),
        false => (None, None),
    };
    let px = unturned(px, turn.saved);
    let px = match turn.flip {
        true => mirror(px),
        false => px,
    };
    // the chrome's glass frosts a small copy (≤ 1024 px: ~1 ms for a screen level, here on the
    // pool); the full level keeps showing the screen level's
    let backdrop = (stage != Stage::Full)
        .then(|| lucidra_kit::glass::backdrop_copy(&px.pixels, px.width, px.height));
    Done::Level {
        path: path.to_path_buf(),
        generation,
        level: Level {
            stage,
            width: px.width,
            height: px.height,
            handle: lucidra_kit::upload::handle(px.width, px.height, px.pixels),
            flipped: turn.flip,
            alloc: None,
            backdrop,
        },
        alpha,
        histogram,
    }
}

/// `px` of a file that has since been turned `saved` quarters, as the photo was before.
fn unturned(px: media::Rgba, saved: u8) -> media::Rgba {
    let back = media::orient::Orientation::UPRIGHT.turned((4 - saved % 4) % 4);
    let (pixels, width, height) = back.apply(px.pixels, px.width, px.height);
    media::Rgba {
        width,
        height,
        pixels,
    }
}

/// `header` of such a file, likewise.
pub(super) fn header_unturned(header: Header, saved: u8) -> Header {
    match saved % 2 {
        1 => Header {
            width: header.height,
            height: header.width,
            ..header
        },
        _ => header,
    }
}

/// The picture on screen for Copy image (owner 2026-12-12): the drawn level's size and its
/// RGBA bytes (shared with the texture: a reference count, no copy). `None`: nothing decoded
/// yet, or an error card.
// ponytail: the level on screen (screen-sized unless the zoom asked for the full level), upright
// and mirrored as drawn, without the view's quarter turns; decode the full level for the copy
// (within the decode budget) and apply the turn if full resolution is wanted.
pub fn picture(v: &Viewer) -> Option<(u32, u32, impl AsRef<[u8]> + Send + 'static)> {
    let slot = v.slot()?;
    if slot.error.is_some() {
        return None;
    }
    // (the grid's thumbnail is not the picture)
    let level = slot.level.as_ref().filter(|l| l.stage > Stage::Thumb)?;
    match &level.handle {
        Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } => Some((*width, *height, pixels.clone())),
        _ => None,
    }
}

/// `px` mirrored left to right (in place).
pub(super) fn mirror(mut px: media::Rgba) -> media::Rgba {
    media::orient::mirror(&mut px.pixels, px.width);
    px
}

/// A mirrored copy of `level` (its pixels are read back from the handle; `None`: not RGBA).
pub(super) fn mirrored(level: &Level) -> Option<Level> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = &level.handle
    else {
        return None;
    };
    let px = mirror(media::Rgba {
        width: *width,
        height: *height,
        pixels: pixels.to_vec(),
    });
    // (a full level too: it has no screen level beside it that is mirrored with it, and without
    // a copy the chrome's glass drops to its flat cool fill; the pool pays ~10 ms, not the UI)
    let backdrop = Some(lucidra_kit::glass::backdrop_copy(
        &px.pixels, px.width, px.height,
    ));
    Some(Level {
        stage: level.stage,
        handle: lucidra_kit::upload::handle(px.width, px.height, px.pixels),
        width: px.width,
        height: px.height,
        flipped: !level.flipped,
        alloc: None,
        backdrop,
    })
}
