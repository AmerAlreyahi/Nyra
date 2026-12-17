// SPDX-License-Identifier: GPL-3.0-or-later
//! One activity model that every status surface reads (ADR 0027, spec ACT): the title bar's pill,
//! its tooltip, the Activity card, the page banner and the toasts. Plain data and pure functions:
//! the views are in `view/activity/`, the messages in `update`.
pub mod eta;
pub mod feed;
pub mod headline;
pub mod model;
pub mod notices;
pub mod upd;
pub mod update;

pub use headline::{Headline, headline};
pub use model::{Activity, Indexing, Run, Stage, StageKind, StageState};
pub use notices::{Action, Key, New, Notice, Notices, Severity, What};
pub use upd::Update;
pub use update::{Card, Msg};
