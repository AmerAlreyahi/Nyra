// SPDX-License-Identifier: GPL-3.0-or-later
//! One selection for every grid (docs/specs/selection.md, ADR 0023): which tiles are picked, how a
//! press, a range, a rectangle or a key changes that, what the bars do with it, and the one
//! confirm and Undo path of Move to Trash.
//!
//! One part per file (ADR 0019): `state` the set and its pure operations (no widgets, so a range
//! reaches rows that were never built), `update` the messages and the press rules, `keys` the
//! focused tile's keys, `drag` the rectangle's maths, `actions` Favorite and Move to Trash, `view`
//! the mode bar, the action bar, the day heads' words and the confirm card.
mod actions;
mod drag;
mod keys;
mod state;
mod update;
pub mod view;

pub use self::actions::{Ask, Target};
pub use self::drag::Sweeping;
pub use self::keys::Act;
pub use self::state::{Key, Selection};
pub use self::update::Msg;

#[cfg(test)]
#[path = "select_tests.rs"]
mod tests;
