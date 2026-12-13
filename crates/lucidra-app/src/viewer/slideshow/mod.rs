// SPDX-License-Identifier: GPL-3.0-or-later
//! Viewer slideshow: state, playback order, and message routing (`docs/specs/slideshow.md`).

mod order;
mod state;
mod update;

pub use self::order::Order;
pub use self::state::{SlideFrame, Slideshow};
pub use self::update::Msg;
