// SPDX-License-Identifier: GPL-3.0-or-later
//! The film's free zoom and pan (docs/specs/video-zoom.md AC-VZ-1, AC-VZ-4), pure: no iced state;
//! the clock only as the instants a glide is given. The numbers go to mpv (`video-zoom`,
//! `video-pan-x/y`), which draws them: nothing here costs a frame.
//!
//! Sizes are logical px. The pan is the picture centre's offset from the stage centre. The
//! picture is the film as its size preset (Fit, Fill, Stretch, 100 %) lays it out, before zoom.
use std::time::Instant;

use iced::{Size, Vector};
use lucidra_player::{VideoSize, View};

use crate::viewer::zoom::{self as photo, Glide};

/// The zoom range: 100 % to 800 %; the steps are the Viewer's ladder (one ladder in the app).
pub const MIN: f32 = 1.0;
pub const MAX: f32 = 8.0;
/// What one wheel notch multiplies the zoom by (Ctrl + wheel).
const WHEEL_FACTOR: f32 = 1.1;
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

/// `notches` steps up (positive) or down the Viewer's ladder from `z`, inside 100 %-800 %.
pub fn step(mut z: f32, notches: i32) -> f32 {
    for _ in 0..notches.unsigned_abs().min(16) {
        z = photo::step_from(z, notches > 0).clamp(MIN, MAX);
    }
    z
}

/// The zoom after `lines` wheel notches (fractional for a touchpad): ×[`WHEEL_FACTOR`] a notch,
/// held inside 100 %-800 %.
pub fn scale(z: f32, lines: f32) -> f32 {
    match lines.is_finite() {
        true => (z * WHEEL_FACTOR.powf(lines)).clamp(MIN, MAX),
        false => z,
    }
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
/// the stage, or, where it is smaller than the stage, stays centred (the Viewer's own clamp).
pub fn clamp(p: Pose, pic: Size, stage: Size) -> Pose {
    let z = if p.z.is_finite() {
        p.z.clamp(MIN, MAX)
    } else {
        MIN
    };
    let fin = |v: f32| if v.is_finite() { v } else { 0.0 };
    let pan = photo::clamp_pan(
        Vector::new(fin(p.x), fin(p.y)),
        Size::new(pic.width * z, pic.height * z),
        stage,
    );
    Pose {
        z,
        x: pan.x,
        y: pan.y,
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

/// The engine's view for `pose` (mpv's pan is a fraction of the zoomed picture). mpv draws the
/// film as stored and the surface turns it by the film's flag (`turns` quarter turns clockwise,
/// an iPhone's portrait film is 1): `p` and `pic` are as shown, so the pan is turned back into
/// the stored frame's axes (a push to the screen's right is mpv's push down for one turn).
pub fn view(size: VideoSize, p: Pose, pic: Size, turns: u8) -> View {
    let (off, side) = match turns % 4 {
        0 => ((p.x, p.y), (pic.width, pic.height)),
        1 => ((p.y, -p.x), (pic.height, pic.width)),
        2 => ((-p.x, -p.y), (pic.width, pic.height)),
        _ => ((-p.y, p.x), (pic.height, pic.width)),
    };
    let frac = |off: f32, side: f32| match side * p.z > 0.0 {
        true => f64::from(off / (side * p.z)),
        false => 0.0,
    };
    View {
        size,
        scale: (1.0, 1.0),
        zoom: f64::from(p.z),
        pan: (frac(off.0, side.0), frac(off.1, side.1)),
    }
}

/// The engine's view while the film goes from one size preset to another (AC-VZ-7): the fitted
/// picture (`fit`) drawn at the size it has on its way (`pic`, before zoom), whatever presets it
/// leaves and goes to. `turns`: as for [`view`].
pub fn between(p: Pose, pic: Size, fit: Size, turns: u8) -> View {
    let of = |a: f32, b: f32| match b > 0.0 {
        true => f64::from(a / b),
        false => 1.0,
    };
    let (w, h) = (of(pic.width, fit.width), of(pic.height, fit.height));
    View {
        scale: match turns % 2 {
            1 => (h, w),
            _ => (w, h),
        },
        ..view(VideoSize::Fit, p, pic, turns)
    }
}

impl Pose {
    fn glide_pose(self) -> photo::Pose {
        (self.z, Vector::new(self.x, self.y))
    }
}

/// The zoom state: the pose the picture glides to (the Viewer's [`Glide`]: a spring that never
/// crosses its end, instant under reduced motion and on the CPU renderer).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Zoom {
    pose: PoseOrRest,
    glide: Option<Glide>,
}

/// A pose that defaults to rest (`Pose` has no `Default`: its zoom is 1).
#[derive(Debug, Clone, Copy, PartialEq)]
struct PoseOrRest(Pose);

impl Default for PoseOrRest {
    fn default() -> Self {
        PoseOrRest(Pose::REST)
    }
}

impl Zoom {
    /// Where the picture is going (where it rests).
    pub fn target(&self) -> Pose {
        self.pose.0
    }

    /// Zoomed in (the pill shows, panning works).
    pub fn zoomed(&self) -> bool {
        self.pose.0.z > MIN + EPS
    }

    /// The zoom, in percent (the pill's number).
    pub fn percent(&self) -> u32 {
        (self.pose.0.z * 100.0).round() as u32
    }

    /// A glide runs (the shared frame clock is wanted, only then).
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// The pose drawn at `now`.
    pub fn at(&self, now: Instant) -> Pose {
        match self.glide {
            Some(g) => {
                let (z, pan) = g.at(now);
                Pose {
                    z,
                    x: pan.x,
                    y: pan.y,
                }
            }
            None => self.pose.0,
        }
    }

    /// Goes to `to` from the pose drawn at `now`: gliding, or at once (a drag, a resize).
    pub fn go(&mut self, to: Pose, now: Instant, glide: bool) {
        let from = self.at(now);
        self.pose = PoseOrRest(to);
        self.glide = match glide {
            true => Glide::new(from.glide_pose(), to.glide_pose(), now),
            false => None,
        };
    }

    /// A frame of the clock: the glide ends when its time is up.
    pub fn tick(&mut self, now: Instant) {
        if self.glide.is_some_and(|g| g.done(now)) {
            self.glide = None;
        }
    }

    /// 100 %, centred (a new film).
    pub fn clear(&mut self) {
        *self = Zoom::default();
    }
}
