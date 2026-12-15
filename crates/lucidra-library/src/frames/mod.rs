// SPDX-License-Identifier: GPL-3.0-or-later
//! A film's thumbnail from its frames (docs/specs/video-thumbnails.md AC-VT-1): the library asks a
//! [`Source`] for frames of the film (10 %, 25 %, 50 % of its length, in turn; the app's source is
//! the headless libmpv grab in `lucidra-player`, which this crate must not depend on, PLAN.md §3)
//! and keeps the first that is not nearly black, or else the brightest it was given.
use std::path::Path;

use lucidra_media::image::{Rgba, thumb};

/// A frame whose mean luma is below this is "nearly black" (0–255).
pub const DARK_BELOW: f32 = 16.0;

/// Gives frames of a film to a callback (`film`, a scratch folder the source may write in, and
/// the callback, which takes a frame's JPEG bytes and says whether it is good enough to stop).
/// Blocking; gives nothing for a film it cannot read (no libmpv, no picture, a timeout). It returns
/// `true` when it could not try at all just now (its machinery is stuck) and the film should be asked
/// again later, `false` otherwise.
pub type SourceFn = dyn Fn(&Path, &Path, &mut dyn FnMut(&[u8]) -> bool) -> bool;

/// A borrowed source (it may borrow from its caller).
pub type Source<'a> = &'a (dyn Fn(&Path, &Path, &mut dyn FnMut(&[u8]) -> bool) -> bool + 'a);

/// The source of a machine with no frame grabber: no frames (the tile keeps its placeholder).
pub fn none(_film: &Path, _scratch: &Path, _accept: &mut dyn FnMut(&[u8]) -> bool) -> bool {
    false
}

/// The film's thumbnail (at most [`thumb::SIDE`] px) from `source`'s frames: the first that is not
/// nearly black, else the brightest.
pub fn best(source: Source, film: &Path, scratch: &Path) -> Found {
    best_at(source, film, scratch, thumb::SIDE)
}

/// [`best`] fitted into `side` px (a tier of [`thumb::TIERS`]; the frame is grabbed at its own size
/// whatever the tier, so a larger tier is one more grab and a bigger decode, AC-TT-4).
pub fn best_at(source: Source, film: &Path, scratch: &Path, side: u32) -> Found {
    let mut best: Option<(f32, Rgba)> = None;
    let later = source(film, scratch, &mut |bytes| {
        let Ok(frame) = thumb::from_bytes_fit(bytes.to_vec(), side) else {
            return false;
        };
        let luma = mean_luma(&frame);
        let good = luma >= DARK_BELOW;
        if best.as_ref().is_none_or(|(b, _)| luma > *b) {
            best = Some((luma, frame));
        }
        good
    });
    match (best, later) {
        (Some((_, frame)), _) => Found::Frame(frame),
        (None, true) => Found::Later,
        (None, false) => Found::None,
    }
}

/// What [`best`] found.
#[derive(Debug)]
pub enum Found {
    Frame(Rgba),
    /// The source gave no usable frame: final for this session.
    None,
    /// The source could not try just now: not final.
    Later,
}

/// The mean luma (Rec. 601 weights, 0–255) of `px`, from every 4th pixel (a thumbnail is
/// at most 320 × 180: ~14,000 samples).
pub fn mean_luma(px: &Rgba) -> f32 {
    let (mut sum, mut n) = (0u64, 0u64);
    for p in px.pixels.as_chunks::<4>().0.iter().step_by(4) {
        sum += u64::from(p[0]) * 299 + u64::from(p[1]) * 587 + u64::from(p[2]) * 114;
        n += 1;
    }
    match n {
        0 => 0.0,
        n => sum as f32 / (n * 1000) as f32,
    }
}

#[cfg(test)]
mod tests;
