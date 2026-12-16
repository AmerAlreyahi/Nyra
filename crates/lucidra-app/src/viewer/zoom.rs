// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's zoom and pan math (AC-VIEW-5), pure: no iced state; the clock only as the
//! instants a [`Glide`] (AC-MR-4) is given.
//!
//! Zoom `z` is device pixels per image pixel (100 % shows real pixels on any display); the
//! drawing scale in logical px is `z / scale_factor`. The pan is the image centre's offset from
//! the stage centre in logical px. Sizes passed in are the image as shown (after its quarter
//! turns).
use std::time::Instant;

use iced::{Point, Rectangle, Size, Vector};
use lucidra_kit::motion;

/// The zoom steps (+ / −, a wheel notch), as fractions.
pub const LADDER: [f32; 25] = [
    0.01, 0.02, 0.03, 0.05, 0.08, 0.10, 0.15, 0.20, 0.25, 0.33, 0.50, 0.67, 0.75, 1.0, 1.25, 1.5,
    2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0,
];
pub const MIN: f32 = LADDER[0];
pub const MAX: f32 = LADDER[LADDER.len() - 1];

/// How the zoom is chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// The whole image in the stage, never enlarged past 100 %.
    Fit,
    /// The stage covered (cropped at the long side).
    Fill,
    /// A set zoom (device px per image px).
    Scale(f32),
}

impl From<lucidra_core::settings::ViewerZoom> for Mode {
    fn from(z: lucidra_core::settings::ViewerZoom) -> Self {
        match z {
            lucidra_core::settings::ViewerZoom::Fit => Mode::Fit,
            lucidra_core::settings::ViewerZoom::Fill => Mode::Fill,
            lucidra_core::settings::ViewerZoom::Actual => Mode::Scale(1.0),
        }
    }
}

/// The current image's view: zoom mode and pan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub mode: Mode,
    pub pan: Vector,
}

impl Default for View {
    fn default() -> Self {
        View {
            mode: Mode::Fit,
            pan: Vector::ZERO,
        }
    }
}

/// The fit zoom of an `image`-px image in a `stage` (logical px) at `sf` device px per logical px.
pub fn fit(image: Size, stage: Size, sf: f32) -> f32 {
    if image.width <= 0.0 || image.height <= 0.0 {
        return 1.0;
    }
    (stage.width * sf / image.width)
        .min(stage.height * sf / image.height)
        .min(1.0)
}

/// The fill zoom (covers the stage).
pub fn fill(image: Size, stage: Size, sf: f32) -> f32 {
    if image.width <= 0.0 || image.height <= 0.0 {
        return 1.0;
    }
    (stage.width * sf / image.width).max(stage.height * sf / image.height)
}

impl View {
    /// The zoom shown (device px per image px).
    pub fn zoom(&self, image: Size, stage: Size, sf: f32) -> f32 {
        match self.mode {
            Mode::Fit => fit(image, stage, sf),
            Mode::Fill => fill(image, stage, sf),
            Mode::Scale(z) => z.clamp(MIN, MAX),
        }
    }

    /// The image's rectangle in the stage (logical px, relative to the stage's top-left).
    pub fn rect(&self, image: Size, stage: Size, sf: f32) -> Rectangle {
        let s = self.zoom(image, stage, sf) / sf.max(0.01);
        let (w, h) = (image.width * s, image.height * s);
        let pan = clamp_pan(self.pan, Size::new(w, h), stage);
        Rectangle {
            x: stage.width / 2.0 + pan.x - w / 2.0,
            y: stage.height / 2.0 + pan.y - h / 2.0,
            width: w,
            height: h,
        }
    }

    /// Larger than the stage on either side (panning and the minimap make sense).
    pub fn overflows(&self, image: Size, stage: Size, sf: f32) -> bool {
        let r = self.rect(image, stage, sf);
        r.width > stage.width + 0.5 || r.height > stage.height + 0.5
    }

    /// Sets zoom `to` keeping the image point under `at` (stage px from its top-left) still.
    pub fn zoom_to(&mut self, to: f32, at: Point, image: Size, stage: Size, sf: f32) {
        let from = self.zoom(image, stage, sf);
        let to = to.clamp(MIN, MAX);
        let s = self.rect(image, stage, sf);
        let pan = Vector::new(
            s.x + s.width / 2.0 - stage.width / 2.0,
            s.y + s.height / 2.0 - stage.height / 2.0,
        );
        let p = Vector::new(at.x - stage.width / 2.0, at.y - stage.height / 2.0);
        let k = to / from.max(f32::EPSILON);
        let pan = p - (p - pan) * k;
        let size = Size::new(image.width * to / sf, image.height * to / sf);
        self.mode = Mode::Scale(to);
        self.pan = clamp_pan(pan, size, stage);
    }

    /// One step up (`+`) or down the ladder from the zoom shown, about `at`.
    pub fn step(&mut self, up: bool, at: Point, image: Size, stage: Size, sf: f32) {
        let z = self.zoom(image, stage, sf);
        self.zoom_to(step_from(z, up), at, image, stage, sf);
    }

    /// Fit or Fill (the pan resets).
    pub fn set(&mut self, mode: Mode) {
        self.mode = mode;
        self.pan = Vector::ZERO;
    }

    /// Moves the image by `by` logical px (clamped).
    pub fn pan_by(&mut self, by: Vector, image: Size, stage: Size, sf: f32) {
        let r = self.rect(image, stage, sf);
        if let Mode::Fit | Mode::Fill = self.mode {
            // panning a filled image freezes its zoom
            self.mode = Mode::Scale(self.zoom(image, stage, sf));
        }
        self.pan = clamp_pan(self.pan + by, r.size(), stage);
    }

    /// Double-click: fit when zoomed, else 100 % about `at`.
    pub fn toggle(&mut self, at: Point, image: Size, stage: Size, sf: f32) {
        let z = self.zoom(image, stage, sf);
        let f = fit(image, stage, sf);
        if self.mode == Mode::Fit || (z - f).abs() < 1e-3 {
            if (f - 1.0).abs() < 1e-3 {
                return; // already real pixels
            }
            self.zoom_to(1.0, at, image, stage, sf);
        } else {
            self.set(Mode::Fit);
        }
    }

    /// The part of the image in view (0..1 of its width and height): the minimap's mark.
    pub fn visible(&self, image: Size, stage: Size, sf: f32) -> Rectangle {
        let r = self.rect(image, stage, sf);
        let x0 = (-r.x).max(0.0) / r.width;
        let y0 = (-r.y).max(0.0) / r.height;
        let x1 = (stage.width - r.x).min(r.width) / r.width;
        let y1 = (stage.height - r.y).min(r.height) / r.height;
        Rectangle {
            x: x0,
            y: y0,
            width: (x1 - x0).max(0.0),
            height: (y1 - y0).max(0.0),
        }
    }
}

/// The view as numbers: the zoom (device px per image px) and the image centre's offset from the
/// stage centre (logical px, as drawn: clamped).
pub type Pose = (f32, Vector);

impl View {
    /// Where the image is drawn now.
    pub fn pose(&self, image: Size, stage: Size, sf: f32) -> Pose {
        let r = self.rect(image, stage, sf);
        (
            self.zoom(image, stage, sf),
            Vector::new(
                r.x + r.width / 2.0 - stage.width / 2.0,
                r.y + r.height / 2.0 - stage.height / 2.0,
            ),
        )
    }

    /// A view set at `pose` (a frame of a glide).
    pub fn posed((zoom, pan): Pose) -> View {
        View {
            mode: Mode::Scale(zoom),
            pan,
        }
    }
}

/// A zoom step gliding from one pose to the next (`motion::ZOOM`, a spring; AC-MR-4): the zoom
/// moves by the spring on its **logarithm** (a step is a ratio: 8x to Fit is a factor of 40, and
/// a spring on the raw value dips under its end by a third of the way and shrinks the photo to
/// a dot), zooming out never goes past its end (an exit spring), and the pan follows the zoom
/// **linearly**, so the point a step is anchored on (the pointer, the centre) stays under it all
/// the way, also while the spring is a little past its end.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glide {
    from: Pose,
    to: Pose,
    k: motion::Spring,
}

impl Glide {
    /// From `from` to `to` starting at `now`; `None` when nothing moves, or motion is reduced
    /// or the renderer is the CPU's (the step is instant then).
    pub fn new(from: Pose, to: Pose, now: Instant) -> Option<Glide> {
        let same = (from.0 - to.0).abs() < 1e-4
            && (from.1 - to.1).x.abs() + (from.1 - to.1).y.abs() < 0.01;
        (!same && !motion::reduced() && !lucidra_kit::fade::cpu()).then_some(Glide {
            from,
            to,
            k: {
                let mut k = motion::Spring::at_rest(0.0, now);
                let mv = match to.0 < from.0 {
                    true => motion::Move::exit(motion::ZOOM),
                    false => motion::Move::spring(motion::ZOOM),
                };
                k.retarget(1.0, mv, now);
                k
            },
        })
    }

    /// The pose at `now`.
    pub fn at(&self, now: Instant) -> Pose {
        if self.done(now) {
            return self.to;
        }
        let k = self.k.at(now);
        let (z0, z1) = (self.from.0, self.to.0);
        if (z1 - z0).abs() < 1e-4 {
            // a pan only
            return (z1, self.pan_at(k));
        }
        let z = motion::lerp(z0.ln(), z1.ln(), k).exp().clamp(MIN, MAX);
        let f = (z - z0) / (z1 - z0);
        (z, self.pan_at(f))
    }

    /// The pan `f` of the way from the start pose's to the end pose's.
    fn pan_at(&self, f: f32) -> Vector {
        let (a, b) = (self.from.1, self.to.1);
        Vector::new(motion::lerp(a.x, b.x, f), motion::lerp(a.y, b.y, f))
    }

    /// Done at `now` (the frame clock stops).
    pub fn done(&self, now: Instant) -> bool {
        !self.k.moving(now)
    }
}

/// The next ladder step above (or below) `z` (a zoom between steps goes to the nearest one on
/// that side).
pub fn step_from(z: f32, up: bool) -> f32 {
    match up {
        true => LADDER.into_iter().find(|&s| s > z * 1.01).unwrap_or(MAX),
        false => LADDER
            .into_iter()
            .rev()
            .find(|&s| s < z * 0.99)
            .unwrap_or(MIN),
    }
}

/// `pan` so that an image of `size` never leaves a gap where it is larger than `stage`, and is
/// centred where it is smaller.
pub fn clamp_pan(pan: Vector, size: Size, stage: Size) -> Vector {
    let axis = |p: f32, d: f32, v: f32| match d > v {
        true => {
            let room = (d - v) / 2.0;
            p.clamp(-room, room)
        }
        false => 0.0,
    };
    Vector::new(
        axis(pan.x, size.width, stage.width),
        axis(pan.y, size.height, stage.height),
    )
}

/// The readout: `89%`, `100%`, `1.5%`.
pub fn percent(z: f32) -> String {
    let p = z * 100.0;
    match p < 10.0 && (p - p.round()).abs() > 0.05 {
        true => format!("{p:.1}%"),
        false => format!("{}%", p.round()),
    }
}

#[cfg(test)]
#[path = "zoom_tests.rs"]
mod tests;
