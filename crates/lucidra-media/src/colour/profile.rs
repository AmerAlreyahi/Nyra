// SPDX-License-Identifier: GPL-3.0-or-later
//! Finding and reading an embedded ICC profile: the JPEG APP2 chunks (ICC_PROFILE, possibly split
//! over several segments), and the parse that keeps only what [`super::transform`] can use.
use moxcms::{ColorProfile, DataColorSpace, ParsingOptions, ProfileClass};

/// The largest profile read (spec AC-CM-4: a 100 MB "profile" is a bomb, not a colour space; real
/// ones are 0.5-600 KB).
pub const MAX_BYTES: usize = 4 << 20;

const SIGNATURE: &[u8; 12] = b"ICC_PROFILE\0";

/// The ICC profile of a JPEG: the APP2 `ICC_PROFILE` segments before the first scan, joined in
/// sequence order. `None`: none, or the chain is inconsistent (a missing or duplicated part, a
/// different part count, more than [`MAX_BYTES`]).
pub fn from_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.get(..2)? != [0xFF, 0xD8] {
        return None;
    }
    let mut parts: Vec<(u8, &[u8])> = Vec::new();
    let mut total_parts = None;
    let mut kept = 0usize;
    let mut at = 2;
    while bytes.get(at) == Some(&0xFF) {
        let marker = *bytes.get(at + 1)?;
        match marker {
            // fill byte, stand-alone markers (no length)
            0xFF => at += 1,
            0x01 | 0xD0..=0xD8 => at += 2,
            // end of image, start of scan: the profile is always before the first scan
            0xD9 | 0xDA => break,
            _ => {
                let len = u16::from_be_bytes(bytes.get(at + 2..at + 4)?.try_into().ok()?) as usize;
                let segment = bytes.get(at + 4..(at + 2 + len).max(at + 4))?;
                if marker == 0xE2 && segment.len() > 14 && segment.starts_with(SIGNATURE) {
                    let (seq, count) = (segment[12], segment[13]);
                    if count == 0 || *total_parts.get_or_insert(count) != count {
                        return None;
                    }
                    // one part too many, or already past the limit: stop reading, never collect more
                    kept += segment.len() - 14;
                    if parts.len() >= count as usize || kept > MAX_BYTES {
                        return None;
                    }
                    parts.push((seq, &segment[14..]));
                }
                at += 2 + len;
            }
        }
    }
    let count = total_parts? as usize;
    parts.sort_unstable_by_key(|p| p.0);
    // exactly 1..=count, each once
    if parts.len() != count || parts.iter().enumerate().any(|(i, p)| p.0 as usize != i + 1) {
        return None;
    }
    let size: usize = parts.iter().map(|p| p.1.len()).sum();
    if size == 0 || size > MAX_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    parts.iter().for_each(|p| out.extend_from_slice(p.1));
    Some(out)
}

/// The profile when it is one this build converts: an RGB device profile (matrix/shaper or LUT) of
/// a class that describes colours of an image. `None` for CMYK, grey, Lab, named colour, abstract,
/// device link, v5/iccMAX and anything that does not parse within the size limits.
pub fn parse(icc: &[u8]) -> Option<ColorProfile> {
    let options = ParsingOptions {
        max_profile_size: MAX_BYTES,
        ..ParsingOptions::default()
    };
    let profile = ColorProfile::new_from_slice_with_options(icc, options).ok()?;
    let usable = profile.color_space == DataColorSpace::Rgb
        && matches!(
            profile.profile_class,
            ProfileClass::DisplayDevice
                | ProfileClass::InputDevice
                | ProfileClass::OutputDevice
                | ProfileClass::ColorSpace
        );
    usable.then_some(profile)
}
