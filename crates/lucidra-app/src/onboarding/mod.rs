// SPDX-License-Identifier: GPL-3.0-or-later
//! The welcome guide, What's new and the 6-mark tour (docs/specs/onboarding.md). This module is the
//! guide's own logic and state; `app/guide.rs` drives it from the shell's `update`, and
//! `view/onboarding/` draws it.
use std::path::PathBuf;

use iced::Rectangle;
use lucidra_core::folders::Found;
use lucidra_core::settings::GlassStyle;

pub mod anchor;
pub mod apply;
#[cfg(test)]
#[path = "apply_tests.rs"]
mod apply_tests;
pub mod count;
#[cfg(test)]
#[path = "count_tests.rs"]
mod count_tests;
pub mod model;
pub mod steps;
pub mod tour;
pub mod whats_new;
pub mod when;
#[cfg(test)]
#[path = "when_tests.rs"]
mod when_tests;

pub use self::model::Guide;
pub use self::steps::Step;
pub use self::tour::{Anchor, Tour};
pub use self::when::Show;

/// What the guide, the tour and What's new are told.
#[derive(Debug, Clone)]
pub enum Msg {
    /// A press on the dim: nothing (the guide closes only by its own buttons).
    Noop,
    Next,
    Back,
    Skip,
    /// Enter: the primary action of whatever shows (Next, Start, Continue, Got it).
    Enter,
    Start,
    TakeTour,
    /// The detection of step 2 finished (off the UI thread).
    Detected(Vec<Found>),
    /// A folder's count: the walk it was asked in, the folder, what was found.
    Counted(u64, PathBuf, count::Count),
    Toggle(PathBuf),
    AddFolder,
    Added(Option<PathBuf>),
    Categories(bool),
    Background(bool),
    /// The faces switch was pressed (on opens the confirm card).
    Faces(bool),
    FacesConfirmed,
    FacesCancelled,
    UpdateCheck(bool),
    /// Settings › Network & privacy: applies as Skip, then opens that page.
    NetworkLink,
    Theme(&'static str),
    Glass(GlassStyle),
    /// ← / → on the Look step: the previous (-1) or next (+1) preview as seen on screen.
    Arrow(i32),
    /// Where to point the tour: ask the window for its anchors now.
    Query,
    Anchors(Vec<(Anchor, Rectangle)>),
    TourNext,
    TourBack,
    /// Skip tour, the tour's end, or the coach mark's Got it.
    TourEnd,
    /// What's new: Continue, and Full changelog.
    Continue,
    Changelog,
}
