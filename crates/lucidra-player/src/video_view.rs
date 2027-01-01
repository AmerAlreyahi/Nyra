// SPDX-License-Identifier: GPL-3.0-or-later
//! How the film sits in the stage (docs/specs/video-zoom.md AC-VZ-4, AC-VZ-6): the size preset
//! (Fit, Fill, Stretch, 100 %) and the free zoom and pan on top of it. All of it is mpv's own
//! geometry (`panscan`, `keepaspect`, `video-unscaled`, `video-zoom`, `video-pan-x/y`): no extra
//! decode and nothing per frame once set. No toolkit here.

/// The size presets (Video size menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VideoSize {
    /// The whole film in the stage, its aspect kept (mpv `panscan` 0).
    #[default]
    Fit,
    /// The stage covered, the long side cropped (`panscan` 1).
    Fill,
    /// Both axes filled, the aspect ignored (`keepaspect` no).
    Stretch,
    /// One video pixel per screen pixel (`video-unscaled`).
    Actual,
}

/// The size preset, the free zoom (a factor, 1 = none) and the pan (fractions of the zoomed
/// picture, mpv's unit; positive moves the picture right / down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub size: VideoSize,
    /// The picture's width and height times this (1: as the preset lays it out): a change of size on
    /// its way. mpv ignores it for [`VideoSize::Stretch`].
    pub scale: (f64, f64),
    pub zoom: f64,
    pub pan: (f64, f64),
}

impl Default for View {
    fn default() -> Self {
        View {
            size: VideoSize::Fit,
            scale: (1.0, 1.0),
            zoom: 1.0,
            pan: (0.0, 0.0),
        }
    }
}

impl View {
    /// Fit with no zoom: the engine renders the picture at its fitted size, as it always did.
    /// Anything else is drawn at the stage's size (mpv fills the stage itself).
    // ponytail: a zoomed or sized picture is drawn at the whole stage's size (a 4K stage colour-
    // converts 4K a frame); cap the buffer at the film's own size times the zoom when measured slow.
    pub fn is_default(&self) -> bool {
        self.size == VideoSize::Fit && self.zoom <= 1.0 + 1e-6 && self.scale == (1.0, 1.0)
    }

    /// mpv's `video-scale-x` and `video-scale-y`.
    pub fn mpv_scale(&self) -> (f64, f64) {
        let held = |v: f64| match v.is_finite() {
            true => v.clamp(0.01, 100.0),
            false => 1.0,
        };
        (held(self.scale.0), held(self.scale.1))
    }

    /// mpv's `video-zoom` (log2 of the factor).
    pub fn mpv_zoom(&self) -> f64 {
        match self.zoom.is_finite() {
            true => self.zoom.clamp(1.0, 8.0).log2(),
            false => 0.0,
        }
    }

    /// mpv's `panscan`, `keepaspect` and `video-unscaled` for the size preset.
    pub fn mpv_size(&self) -> (f64, bool, bool) {
        match self.size {
            VideoSize::Fit => (0.0, true, false),
            VideoSize::Fill => (1.0, true, false),
            VideoSize::Stretch => (0.0, false, false),
            VideoSize::Actual => (0.0, true, true),
        }
    }
}

#[cfg(test)]
#[path = "video_view_tests.rs"]
mod tests;
