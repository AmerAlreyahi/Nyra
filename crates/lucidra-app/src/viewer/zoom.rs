// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's zoom and pan math (AC-VIEW-5), pure: no iced state; the clock only as the
//! instants a [`Glide`] (AC-MR-4) is given.
//!
//! Zoom `z` is device pixels per image pixel (100 % shows real pixels on any display); the
//! drawing scale in logical px is `z / scale_factor`. The pan is the image centre's offset from
//! the stage centre in logical px. Sizes passed in are the image as shown (after its quarter
//! turns).
use std::time::{Duration, Instant};

use iced::{Point, Rectangle, Size, Vector};
use lucidra_kit::motion;

/// The zoom steps (+ / −, a wheel notch), as fractions.
pub const LADDER: [f32; 25] = [
    0.01, 0.02, 0.03, 0.05, 0.08, 0.10, 0.15, 0.20, 0.25, 0.33, 0.50, 0.67, 0.75, 1.0, 1.25, 1.5,
    2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 24.0, 32.0,
];
pub const MIN: f32 = LADDER[0];
pub const MAX: f32 = LADDER[LADDER.len() - 1];
/// Snap window around Fit and Fill (±4 %, docs/specs/zoom-snap.md AC-ZS-1).
pub const SNAP_WINDOW: f32 = 0.04;
/// Dwell time on a snapped Fit/Fill before continued input passes (AC-ZS-2).
pub const SNAP_DWELL: Duration = motion::ZOOM_SNAP_DWELL;

/// What asks for a Viewer zoom step (AC-ZS-3: every wheel, pinch and key input uses this).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StepInput {
    /// `+` / `−` key, toolbar button, or discrete wheel notch (`true` = zoom in).
    Ladder(bool),
    /// Continuous trackpad scroll or pinch delta in fractional notches (positive = zoom in).
    Continuous(f32),
}

impl StepInput {
    /// Direction of the step (`Some(true)` = zoom in, `Some(false)` = zoom out, `None` = zero/invalid).
    pub fn up(self) -> Option<bool> {
        match self {
            StepInput::Ladder(up) => Some(up),
            StepInput::Continuous(n) if n.is_finite() && n != 0.0 => Some(n > 0.0),
            StepInput::Continuous(_) => None,
        }
    }
}

/// Which window-relative preset a zoom step snapped onto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapTarget {
    Fit,
    Fill,
}

impl SnapTarget {
    pub fn mode(self) -> Mode {
        match self {
            SnapTarget::Fit => Mode::Fit,
            SnapTarget::Fill => Mode::Fill,
        }
    }

    pub fn zoom(self, image: Size, stage: Size, sf: f32) -> f32 {
        match self {
            SnapTarget::Fit => fit(image, stage, sf),
            SnapTarget::Fill => fill(image, stage, sf),
        }
    }
}

enum StepResult {
    Hold,
    Snap(SnapTarget),
    Zoom(f32),
}

/// Non-blocking snap dwell state for Fit/Fill (docs/specs/zoom-snap.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Snap {
    #[default]
    Idle,
    /// Paused gently on `target` since `at` while zooming in direction `up`.
    Holding {
        target: SnapTarget,
        at: Instant,
        up: bool,
    },
    /// Released past `target` in direction `up`; skips re-snapping inside its window.
    Passed { target: SnapTarget, up: bool },
}

impl Snap {
    /// Clears any active dwell or pass state (explicit mode pick, navigation, pan, resize, rotate).
    pub fn reset(&mut self) {
        *self = Snap::Idle;
    }

    /// True when `input` at `now` would remain held in an active dwell on Fit or Fill.
    pub fn holding(self, input: StepInput, now: Instant) -> bool {
        let Some(up) = input.up() else {
            return false;
        };
        matches!(
            self,
            Snap::Holding {
                at,
                up: hold_up,
                ..
            } if hold_up == up && now.saturating_duration_since(at) < SNAP_DWELL
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn resolve(
        &mut self,
        from: f32,
        raw_to: f32,
        up: bool,
        image: Size,
        stage: Size,
        sf: f32,
        now: Instant,
    ) -> StepResult {
        let z_fit = fit(image, stage, sf);
        let z_fill = fill(image, stage, sf);
        let fill_distinct = (z_fill - z_fit).abs() > z_fit * 1e-3;
        let ordered = match up {
            true => [SnapTarget::Fit, SnapTarget::Fill],
            false => [SnapTarget::Fill, SnapTarget::Fit],
        };

        match *self {
            Snap::Holding {
                target,
                at,
                up: hold_up,
            } if hold_up == up => {
                if now.saturating_duration_since(at) < SNAP_DWELL {
                    return StepResult::Hold;
                }
                *self = Snap::Passed { target, up };
            }
            Snap::Holding { .. } => {
                *self = Snap::Idle;
            }
            Snap::Passed { up: passed_up, .. } if passed_up != up => {
                *self = Snap::Idle;
            }
            Snap::Passed {
                target,
                up: passed_up,
            } => {
                let tz = target.zoom(image, stage, sf);
                let outside = match passed_up {
                    true => from > tz * (1.0 + SNAP_WINDOW),
                    false => from < tz * (1.0 - SNAP_WINDOW),
                };
                if outside {
                    *self = Snap::Idle;
                }
            }
            Snap::Idle => {}
        }

        for target in ordered {
            if target == SnapTarget::Fill && !fill_distinct {
                continue;
            }
            if matches!(*self, Snap::Passed { target: t, up: u } if t == target && u == up) {
                continue;
            }
            let tz = target.zoom(image, stage, sf);
            if !(MIN..=MAX).contains(&tz) {
                continue;
            }
            let hits = match up {
                true => from < tz * (1.0 - 1e-4) && raw_to >= tz * (1.0 - SNAP_WINDOW) - 1e-5,
                false => from > tz * (1.0 + 1e-4) && raw_to <= tz * (1.0 + SNAP_WINDOW) + 1e-5,
            };
            if hits {
                *self = Snap::Holding {
                    target,
                    at: now,
                    up,
                };
                return StepResult::Snap(target);
            }
        }

        StepResult::Zoom(raw_to)
    }
}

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

    /// The one place Viewer zoom steps are computed (AC-ZS-3): snaps gently to Fit/Fill within
    /// `SNAP_WINDOW` and dwells for `SNAP_DWELL`, returning `false` while holding on the snap.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_step(
        &mut self,
        input: StepInput,
        snap: &mut Snap,
        at: Point,
        image: Size,
        stage: Size,
        sf: f32,
        now: Instant,
    ) -> bool {
        let Some(up) = input.up() else {
            return false;
        };
        let z = self.zoom(image, stage, sf);
        let raw_to = match input {
            StepInput::Ladder(up) => step_from(z, up),
            StepInput::Continuous(notches) => z * 2f32.powf(notches / 2.0),
        };
        match snap.resolve(z, raw_to, up, image, stage, sf, now) {
            StepResult::Hold => false,
            StepResult::Snap(target) => {
                match target {
                    SnapTarget::Fit => self.set(Mode::Fit),
                    SnapTarget::Fill => {
                        self.zoom_to(target.zoom(image, stage, sf), at, image, stage, sf);
                        self.mode = Mode::Fill;
                    }
                }
                true
            }
            StepResult::Zoom(to) => {
                self.zoom_to(to, at, image, stage, sf);
                true
            }
        }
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

    /// Double click: the whole photo when zoomed, else closer about `at`: 100 %, or twice as large
    /// when that would hardly show (a photo that fits at 80 % or more).
    pub fn toggle(&mut self, at: Point, image: Size, stage: Size, sf: f32) {
        let z = self.zoom(image, stage, sf);
        let whole = (z - fit(image, stage, sf)).abs() < 1e-3;
        if whole || matches!(self.mode, Mode::Fit | Mode::Fill) {
            let to = if z < 0.8 { 1.0 } else { z * 2.0 };
            self.zoom_to(to, at, image, stage, sf);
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
