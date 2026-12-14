// SPDX-License-Identifier: GPL-3.0-or-later
//! HEIC / HEIF through the operating system's decoder (spec HC, ADR 0020): WIC on Windows,
//! ImageIO on macOS, the system libheif loaded at run time on Linux. Lucidra never ships an HEVC
//! decoder. Everything here blocks and runs on the decode pool, never on the UI thread; each
//! platform returns upright RGBA8.
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub mod sniff;
#[cfg(windows)]
mod windows;

use super::decode::Rgba;
pub use sniff::{Info, info, is_heif};

#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(windows)]
use windows as os;

/// What the OS lacks to decode a HEIC (AC-HC-5): the card says what to install.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Missing {
    /// No HEIF decoder at all (Windows: the "HEIF Image Extensions"; Linux: libheif).
    Codec,
    /// The container opens but HEVC does not (Windows: the "HEVC Video Extensions").
    Hevc,
}

/// Why a HEIC did not decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Missing(Missing),
    /// The decoder refused the file (its words).
    Damaged(String),
    /// Past the allocation cap, or a size the container and the decoder do not agree on.
    TooLarge,
}

/// A thumbnail's own size, checked before its pixels: within [`sniff::MAX_THUMB_SIDE`] and the
/// size the container names for it (turned or not).
pub(super) fn check_thumb_size(w: u32, h: u32, expected: (u32, u32)) -> Result<(), Failure> {
    let long = w.max(h);
    if w == 0 || h == 0 || long > sniff::MAX_THUMB_SIDE {
        return Err(Failure::TooLarge);
    }
    match (w, h) == expected || (h, w) == expected {
        true => Ok(()),
        false => Err(Failure::TooLarge),
    }
}

/// The primary image's embedded `thmb` thumbnail through the same OS decoder, small and upright:
/// the first frame while the full image decodes, and the library tile's source (AC-HC-1).
/// `None`: the file has none (the container says so), it is not usable (another aspect than the
/// image), or the OS cannot give it. Never an error: the full decode follows anyway.
pub fn thumbnail(bytes: &[u8], info: Option<Info>) -> Option<Rgba> {
    let i = info?;
    i.thumb?;
    if forced().is_some() {
        return None;
    }
    let (mut rgba, icc) = os::thumbnail(bytes, i).ok().flatten()?;
    // (a 320 px thumbnail is converted here: it is the first frame as the image is)
    if let Some(icc) = icc {
        crate::colour::to_srgb(&mut rgba, &icc);
    }
    // a thumbnail of another aspect than the image would jump when the image replaces it
    let (a, b) = (
        f64::from(rgba.width) / f64::from(rgba.height),
        f64::from(i.width) / f64::from(i.height),
    );
    ((a / b - 1.0).abs() < 0.05).then_some(rgba)
}

/// The decoder's own size of the image, checked BEFORE it decodes a pixel: within the cap
/// (`MAX_ALLOC` as RGBA) and equal to the container's own reading: cropped or coded, turned or not. A file that
/// shows our sniff one size and the decoder another is refused, never decoded.
pub(super) fn check_size(w: u32, h: u32, info: Option<Info>) -> Result<(), Failure> {
    if w == 0 || h == 0 {
        return Err(Failure::Damaged("no pixels".into()));
    }
    if u64::from(w) * u64::from(h) * 4 > super::decode::MAX_ALLOC {
        return Err(Failure::TooLarge);
    }
    let agrees = |i: Info| {
        [(i.width, i.height), i.unturned, i.coded]
            .iter()
            .any(|&(a, b)| (w, h) == (a, b) || (h, w) == (a, b))
    };
    match info {
        Some(i) if !agrees(i) => Err(Failure::TooLarge),
        _ => Ok(()),
    }
}

/// Pixels and the ICC profile they still need (`None`: they are display-ready or have none).
pub type WithProfile = (Rgba, Option<Vec<u8>>);

/// Decodes the primary image of `bytes`, upright, at most about `max_side` px on its long side
/// where the OS can scale while decoding (macOS); other platforms decode whole and the caller
/// halves. `info` is the container's own view of the size (checked against the decoder's).
pub fn decode(bytes: &[u8], info: Option<Info>, max_side: u32) -> Result<Rgba, Failure> {
    decode_icc(bytes, info, max_side).map(|(rgba, _)| rgba)
}

/// [`decode`] and the ICC profile the pixels still need (ADR 0021 §5): libheif and WIC return the
/// pixels as stored (an iPhone's are Display P3), so the caller converts them to sRGB with it;
/// ImageIO returns display-ready pixels and no profile.
pub fn decode_icc(bytes: &[u8], info: Option<Info>, max_side: u32) -> Result<WithProfile, Failure> {
    if let Some(m) = forced() {
        return Err(Failure::Missing(m));
    }
    os::decode(bytes, info, max_side)
}

/// The forced "not available" hook (AC-HC-7): the missing-decoder path on every OS.
#[cfg(any(test, feature = "testing"))]
static FORCED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Forces every HEIC decode to fail as `missing` (`None`: the real decoder again).
#[cfg(any(test, feature = "testing"))]
pub fn force_missing(missing: Option<Missing>) {
    let v = match missing {
        None => 0,
        Some(Missing::Codec) => 1,
        Some(Missing::Hevc) => 2,
    };
    FORCED.store(v, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(any(test, feature = "testing"))]
fn forced() -> Option<Missing> {
    match FORCED.load(std::sync::atomic::Ordering::SeqCst) {
        1 => Some(Missing::Codec),
        2 => Some(Missing::Hevc),
        _ => None,
    }
}

#[cfg(not(any(test, feature = "testing")))]
fn forced() -> Option<Missing> {
    None
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
