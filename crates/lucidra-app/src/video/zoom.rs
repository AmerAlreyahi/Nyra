// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's free zoom and pan (docs/specs/video-zoom.md AC-VZ-1, AC-VZ-4), pure: no iced state;
//! the clock only as the instants a glide is given. The numbers go to mpv (`video-zoom`,
//! `video-pan-x/y`), which draws them: nothing here costs a frame.
//!
//! Sizes are logical px. The pan is the picture centre's offset from the stage centre. The
//! picture is the film as its size preset (Fit, Fill, Stretch, 100 %) lays it out, before zoom.
use std::time::Instant;

use iced::Size;
use lucidra_kit::motion::{self, Curve};
use lucidra_player::{VideoSize, View};

/// The zoom steps (a wheel notch, Alt+= / Alt+−): 100 % to 800 %.
pub const LADDER: [f32; 8] = [1.0, 1.25, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
pub const MIN: f32 = LADDER[0];
pub const MAX: f32 = LADDER[LADDER.len() - 1];
/// A zoom this near 1 is none.
const EPS: f32 = 1e-3;

/// The zoom and where the picture sits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub z: f32,
    pub x: f32,
    pub y: f32,
}

impl Pose {
    pub const REST: Pose = Pose {
        z: 1.0,
        x: 0.0,
        y: 0.0,
    };
}

/// `notches` steps up (positive) or down the ladder from `z`.
pub fn step(mut z: f32, notches: i32) -> f32 {
    for _ in 0..notches.unsigned_abs().min(LADDER.len() as u32) {
        z = match notches > 0 {
            true => LADDER.iter().copied().find(|r| *r > z + EPS).unwrap_or(MAX),
            false => LADDER
                .iter()
                .rev()
                .copied()
                .find(|r| *r < z - EPS)
                .unwrap_or(MIN),
        };
    }
    z
}

/// The film's size on the stage at zoom 1 (`video`: its display size; `sf`: device px per logical).
pub fn picture(size: VideoSize, video: (u32, u32), stage: Size, sf: f32) -> Size {
    let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
    let ratio = (stage.width / vw, stage.height / vh);
    match size {
        VideoSize::Stretch => stage,
        VideoSize::Actual => Size::new(vw / sf.max(0.01), vh / sf.max(0.01)),
        VideoSize::Fit => scaled(vw, vh, ratio.0.min(ratio.1)),
        VideoSize::Fill => scaled(vw, vh, ratio.0.max(ratio.1)),
    }
}

fn scaled(w: f32, h: f32, s: f32) -> Size {
    Size::new(w * s, h * s)
}

/// `pose` held so the picture never leaves an empty gap: on each axis the zoomed picture covers
/// the stage, or, where it is smaller than the stage, stays centred.
pub fn clamp(p: Pose, pic: Size, stage: Size) -> Pose {
    let z = if p.z.is_finite() {
        p.z.clamp(MIN, MAX)
    } else {
        MIN
    };
    let room = |pic: f32, stage: f32| ((pic * z - stage) / 2.0).max(0.0);
    let (rx, ry) = (room(pic.width, stage.width), room(pic.height, stage.height));
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    Pose {
        z,
        x: fin(p.x).clamp(-rx, rx),
        y: fin(p.y).clamp(-ry, ry),
    }
}

/// `p` zoomed to `to`, the picture point under `at` (px from the stage centre) held still.
pub fn about(p: Pose, to: f32, at: (f32, f32), pic: Size, stage: Size) -> Pose {
    let to = to.clamp(MIN, MAX);
    let k = to / p.z.max(f32::EPSILON);
    clamp(
        Pose {
            z: to,
            x: at.0 - (at.0 - p.x) * k,
            y: at.1 - (at.1 - p.y) * k,
        },
        pic,
        stage,
    )
}

/// The engine's view for `pose` (mpv's pan is a fraction of the zoomed picture).
pub fn view(size: VideoSize, p: Pose, pic: Size) -> View {
    let frac = |off: f32, side: f32| match side * p.z > 0.0 {
        true => f64::from(off / (side * p.z)),
        false => 0.0,
    };
    View {
        size,
        zoom: f64::from(p.z),
        pan: (frac(p.x, pic.width), frac(p.y, pic.height)),
    }
}

/// The zoom state: zoom mode (Z: the wheel zooms), and the pose the picture glides to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zoom {
    pub mode: bool,
    from: Pose,
    to: Pose,
    since: Option<Instant>,
}

impl Default for Zoom {
    fn default() -> Self {
        Zoom {
            mode: false,
            from: Pose::REST,
            to: Pose::REST,
            since: None,
        }
    }
}

impl Zoom {
    /// Where the picture is going (where it rests).
    pub fn target(&self) -> Pose {
        self.to
    }

    /// Zoomed in (the pill shows, panning works).
    pub fn zoomed(&self) -> bool {
        self.to.z > MIN + EPS
    }

    /// The zoom, in percent (the pill's number).
    pub fn percent(&self) -> u32 {
        (self.to.z * 100.0).round() as u32
    }

    /// A glide runs (the frame clock is wanted, only then).
    pub fn gliding(&self) -> bool {
        self.since.is_some()
    }

    /// The pose drawn at `now`: the zoom by its logarithm (a step is a ratio), the pan following
    /// the zoom linearly, so the point a step is anchored on stays under it all the way, and
    /// both inside the rest pose's clamp (the clamp's room is linear in the zoom).
    pub fn at(&self, now: Instant) -> Pose {
        let Some(since) = self.since else {
            return self.to;
        };
        let e = motion::progress(since, now, motion::ZOOM, Curve::Ease);
        if e >= 1.0 {
            return self.to;
        }
        let (a, b) = (self.from, self.to);
        let z = motion::lerp(a.z.ln(), b.z.ln(), e).exp();
        let f = match (b.z - a.z).abs() > 1e-4 {
            true => (z - a.z) / (b.z - a.z),
            false => e,
        };
        Pose {
            z,
            x: motion::lerp(a.x, b.x, f),
            y: motion::lerp(a.y, b.y, f),
        }
    }

    /// Goes to `to` from the pose drawn at `now`: gliding, or at once (a drag, a resize; reduced
    /// motion and the CPU renderer, which draws a frame at a time anyway).
    pub fn go(&mut self, to: Pose, now: Instant, glide: bool) {
        self.from = self.at(now);
        self.to = to;
        let still = (self.from.z - to.z).abs() < 1e-4
            && (self.from.x - to.x).abs() + (self.from.y - to.y).abs() < 0.01;
        self.since =
            (glide && !still && !motion::reduced() && !lucidra_kit::fade::cpu()).then_some(now);
        if self.since.is_none() {
            self.from = to;
        }
    }

    /// A frame of the clock: the glide ends when its time is up.
    pub fn tick(&mut self, now: Instant) {
        if let Some(since) = self.since
            && motion::done(since, now, motion::ZOOM) >= 1.0
        {
            self.since = None;
            self.from = self.to;
        }
    }

    /// 100 %, centred, zoom mode off (a new film, Esc).
    pub fn clear(&mut self) {
        *self = Zoom::default();
    }
}
