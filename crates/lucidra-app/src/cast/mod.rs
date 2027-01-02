// SPDX-License-Identifier: GPL-3.0-or-later
//! A film on a TV (docs/specs/cast.md): what the TV can take as it is and what is made for it ([`plan`]), the
//! subtitles it is given ([`words`]), the thread that runs it all ([`show`]), and the engine that stands in the
//! Player's while the film is there, so every control works the TV ([`engine`]).
pub mod engine;
pub mod plan;
pub mod show;
pub mod words;

pub use plan::Film;
pub use show::{Order, Over, Show, Told};

/// What a TV tells the Player, by the cast it belongs to.
pub static EVENTS: crate::jobs::Slot<(u64, Told)> = crate::jobs::Slot::new();
