// SPDX-License-Identifier: GPL-3.0-or-later
//! The profile-to-sRGB transform and its application to RGBA8 pixels.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use moxcms::{ColorProfile, Layout, RenderingIntent, Transform8BitExecutor, TransformOptions};

/// Pixels converted per step: a 64 KB scratch copy instead of a second full-size image
/// (AC-CM-3: no extra full-size allocation).
const CHUNK_PX: usize = 16 * 1024;

/// Images of at least this many pixels are converted on several threads (24 MP: 28 ms -> ~9 ms).
const PARALLEL_PX: usize = 4_000_000;
const PARALLEL_WAYS: usize = 4;

/// A built transform from one profile to sRGB.
pub struct Converter {
    exec: Arc<Transform8BitExecutor>,
}

/// Colours that a wide-gamut or oddly-curved profile moves and sRGB does not: a profile whose
/// transform leaves all of them within 1/255 is sRGB for our purposes and is not applied
/// (AC-CM-1: no cost). Saturated primaries are no use (P3 red clips to sRGB red).
const PROBES: [[u8; 4]; 5] = [
    [200, 60, 40, 255],
    [40, 180, 90, 255],
    [70, 90, 210, 255],
    [230, 200, 30, 255],
    [128, 128, 128, 255],
];

impl Converter {
    /// The transform for `profile`, or `None` when it cannot be built or changes nothing.
    pub fn new(profile: &ColorProfile) -> Option<Converter> {
        let options = TransformOptions {
            // photographic default; matrix profiles ignore the intent, LUT ones pick their table
            rendering_intent: RenderingIntent::Perceptual,
            ..TransformOptions::default()
        };
        // a parse that passed can still trip the library on a malformed table: never a crash
        let built = catch_unwind(AssertUnwindSafe(|| {
            profile.create_transform_8bit(
                Layout::Rgba,
                &ColorProfile::new_srgb(),
                Layout::Rgba,
                options,
            )
        }));
        let converter = Converter {
            exec: built.ok()?.ok()?,
        };
        let mut probe: Vec<u8> = PROBES.concat();
        let before = probe.clone();
        converter.apply_chunks(&mut probe)?;
        let moved = probe.iter().zip(&before).any(|(a, b)| a.abs_diff(*b) > 1);
        moved.then_some(converter)
    }

    /// Converts `pixels` (RGBA8) in place. False (pixels untouched or, if the library panicked
    /// part-way, partly converted: never reached by a valid transform) when it did not.
    pub fn apply(&self, pixels: &mut [u8]) -> bool {
        if pixels.len() < PARALLEL_PX * 4 {
            return self.apply_chunks(pixels).is_some();
        }
        // ponytail: fixed 4-way split of one image (scoped threads, no pool); the Viewer decodes
        // one full level at a time. Share the decode pool's threads if that stops being true.
        let part = pixels.len().div_ceil(PARALLEL_WAYS) / 4 * 4;
        std::thread::scope(|s| {
            let jobs: Vec<_> = pixels
                .chunks_mut(part)
                .map(|c| s.spawn(|| self.apply_chunks(c).is_some()))
                .collect();
            jobs.into_iter().all(|j| j.join().unwrap_or(false))
        })
    }

    fn apply_chunks(&self, pixels: &mut [u8]) -> Option<()> {
        if !pixels.len().is_multiple_of(4) {
            return None;
        }
        let mut scratch = vec![0u8; pixels.len().min(CHUNK_PX * 4)];
        catch_unwind(AssertUnwindSafe(|| {
            for chunk in pixels.chunks_mut(CHUNK_PX * 4) {
                let from = &mut scratch[..chunk.len()];
                from.copy_from_slice(chunk);
                self.exec.transform(from, chunk).ok()?;
            }
            Some(())
        }))
        .ok()?
    }
}
