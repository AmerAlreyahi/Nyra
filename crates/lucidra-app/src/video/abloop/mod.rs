// SPDX-License-Identifier: GPL-3.0-or-later
//! A-B loop and file loop state and updates (`docs/specs/ab-loop.md`, AC-AB-1..5).

mod state;
mod update;

pub use self::state::AbLoop;
pub use self::update::{Action, apply, reset};
