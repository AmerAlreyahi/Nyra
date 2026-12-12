// SPDX-License-Identifier: GPL-3.0-or-later
//! The motion widgets (`docs/design/motion.md` §4, `docs/decisions/0016-motion-springs-and-widgets.md`):
//! everything that animates in Lucidra is one of these, driven by the tokens in [`super::motion`].
//! A component needs **one state field** (`Appear`, `Switch`, `Expand`, `Glide`, `Morph`,
//! `Crossfade`, `Stagger`) and **one wrapper call** in its view; the app lists the field in
//! `animating()` (via [`Moving`]) so the one shared frame clock runs while it moves and not after.
//!
//! All of them are pure in time (the view passes `now`: never a step per frame, a slow frame
//! lands where the clock is), `Clone`, allocation-free in their maths, instant under reduced
//! motion and on the CPU renderer ([`super::fade::cpu`]), and draw by [`super::fade`]'s scopes
//! (colours at the opacity, the subtree moved or scaled) so no offscreen texture is made.
//! [`Reactive`] (`Lift` + `Press`) is the one that needs no app state: it reads the pointer
//! itself and asks for its own frames (`Shell::request_redraw_at`) only while it moves.
//!
//! This directory is the one place (with `motion.rs`) where durations, curves and lerps of
//! visual values may be written (`lucidra-app/tests/motion_guard.rs`).
use iced::Point;

use super::fade::{self, Shift};
use super::motion::{Move, Spring};

mod appear;
mod crossfade;
mod expand;
#[cfg(any(test, feature = "testing"))]
pub mod gallery;
mod glide;
mod reactive;
mod stagger;
mod switch;

pub use appear::Appear;
pub use crossfade::Crossfade;
pub use expand::Expand;
pub use glide::{Glide, Morph};
pub use reactive::{Look, Reactive, Track, lift, press};
pub use stagger::Stagger;
pub use switch::Switch;

pub use super::motion::{Moving, any_moving};

/// Turns `spring` toward `to` by `mv` from where it is, or puts it there at once on the CPU
/// renderer (it has no frame to spare).
fn go(spring: &mut Spring, to: f32, mv: Move, now: std::time::Instant) {
    match fade::cpu() {
        true => spring.jump(to, now),
        false => {
            spring.retarget(to, mv, now);
        }
    }
}

/// The drawing shift of an entering pose `(scale, dx, dy)`: about `origin`, or the content's own
/// centre when there is none.
fn shift_of((scale, dx, dy): (f32, f32, f32), origin: Option<Point>) -> Shift {
    let shift = Shift {
        offset: iced::Vector::new(dx, dy),
        scale,
        origin: origin.unwrap_or(Point::ORIGIN),
        centre: false,
        clip: false,
    };
    match origin {
        Some(_) => shift,
        None => shift.centred(),
    }
}
