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
mod bars;
mod crossfade;
mod expand;
mod follow;
#[cfg(any(test, feature = "testing"))]
pub mod gallery;
mod glide;
pub mod glow;
pub mod hint;
mod pick;
mod reactive;
pub mod ring;
mod slide;
mod stagger;
mod switch;

pub use appear::Appear;
pub use bars::{Edge, from_end, shift as bar_shift};
pub use crossfade::Crossfade;
pub use expand::{Expand, between, over};
pub use follow::Follow;
pub use glide::{Glide, Morph, Thumb};
pub use pick::Pick;
pub use reactive::{Look, Reactive, Track};
pub use slide::{Look as SlideLook, Slide};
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

/// Test probe: does what a content widget holds (a focused text field with the id `"field"`, a
/// scrollable with the id `"list"` scrolled by 50 px) survive from the frame at `a` to the frame
/// at `b` (the start or the end of a motion)? Returns (still focused, scrolled by).
#[cfg(test)]
pub(crate) fn state_kept(
    view: impl Fn(std::time::Instant) -> iced::Element<'static, ()>,
    a: std::time::Instant,
    b: std::time::Instant,
) -> (bool, f32) {
    use iced::advanced::widget::operation::{Focusable, Scrollable, focusable, scrollable};
    use iced::advanced::widget::{Id, Operation};
    use iced::{Rectangle, Size, Vector};
    use iced_runtime::user_interface::{Cache, UserInterface};

    struct Seen {
        focused: bool,
        scrolled: f32,
    }
    impl Operation for Seen {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn focusable(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
            self.focused |= state.is_focused();
        }
        fn scrollable(
            &mut self,
            _: Option<&Id>,
            _: Rectangle,
            _: Rectangle,
            translation: Vector,
            _: &mut dyn Scrollable,
        ) {
            self.scrolled = self.scrolled.max(translation.y);
        }
    }
    let size = Size::new(200.0, 160.0);
    let mut r = super::testing::shot::renderer();
    let mut ui = UserInterface::build(view(a), size, Cache::default(), &mut r);
    ui.operate(&r, &mut focusable::focus::<()>(Id::new("field")));
    ui.operate(
        &r,
        &mut scrollable::scroll_to::<()>(
            Id::new("list"),
            scrollable::AbsoluteOffset {
                x: None,
                y: Some(50.0),
            },
        ),
    );
    let mut ui = UserInterface::build(view(b), size, ui.into_cache(), &mut r);
    let mut seen = Seen {
        focused: false,
        scrolled: 0.0,
    };
    ui.operate(&r, &mut seen);
    (seen.focused, seen.scrolled)
}

/// Test content for [`state_kept`]: a text field and a scrollable taller than its box.
#[cfg(test)]
pub(crate) fn stateful<'a>() -> iced::Element<'a, ()> {
    use iced::widget::{Space, column, text_input};
    column![
        text_input("", "typed").id("field"),
        super::scroll::scroll(Space::new().width(100).height(600))
            .id("list")
            .height(80)
    ]
    .into()
}
