// SPDX-License-Identifier: GPL-3.0-or-later
//! Streaming animation decoding for GIF, WebP and APNG (`docs/specs/animated.md`).
pub mod decode;
pub mod timing;

pub use decode::{
    AnimDecoder, AnimFrame, AnimInfo, FrameStep, is_animated, probe_info, screen_frame_size,
};
pub use timing::{FALLBACK_DELAY, LoopCount, MIN_DELAY_MS, from_image_delay, normalize_delay};
