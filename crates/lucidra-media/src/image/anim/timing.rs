// SPDX-License-Identifier: GPL-3.0-or-later
//! Animated image frame timing and loop counts (`docs/specs/animated.md`, AC-AN-1, AC-AN-4).
use std::time::Duration;

/// Minimum frame delay before browser-compatible clamping kicks in (20 ms).
pub const MIN_DELAY_MS: u64 = 20;
/// Fallback frame delay when a frame declares `< 20 ms` (including 0 ms), matching browsers.
pub const FALLBACK_DELAY: Duration = Duration::from_millis(100);

/// How many times an animation plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LoopCount {
    /// Loop forever (the default when a file specifies infinite or omits a loop count).
    #[default]
    Infinite,
    /// Play a fixed number of full passes (`1` = play once and hold the last frame).
    Finite(u32),
}

/// Normalises a frame's declared delay: anything under 20 ms (including 0 ms) becomes 100 ms,
/// matching browser behaviour (AC-AN-1, AC-AN-4).
pub fn normalize_delay(delay: Duration) -> Duration {
    if delay < Duration::from_millis(MIN_DELAY_MS) {
        FALLBACK_DELAY
    } else {
        delay
    }
}

/// Converts an `image::Delay` into a normalised [`Duration`].
pub fn from_image_delay(delay: image::Delay) -> Duration {
    normalize_delay(Duration::from(delay))
}

#[cfg(test)]
#[path = "timing_tests.rs"]
mod tests;
