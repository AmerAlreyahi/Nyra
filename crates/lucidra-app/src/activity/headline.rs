// SPDX-License-Identifier: GPL-3.0-or-later
//! The one function that orders what the status surfaces say (ADR 0027 §5): the pill, its
//! tooltip and the card's sections all read it; no view re-decides.
use super::model::{Activity, Run};

/// What the pill says (the share is 0..=1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Headline {
    /// Open notices of severity Error.
    Error(u32),
    SaverPaused(f32),
    Indexing(f32),
    Paused(f32),
    Done,
    Idle,
}

/// `Error > SaverPaused > Indexing | Paused > Done > Idle`.
// seam: UPD (PR #73) adds `UpdateReady` after `Error` and `Downloading` after `SaverPaused`
// (ADR 0027 §5), with the update model beside `indexing`.
pub fn headline(a: &Activity) -> Headline {
    let errors = a.notices.errors();
    let Some(i) = &a.indexing else {
        return match errors {
            0 => Headline::Idle,
            n => Headline::Error(n),
        };
    };
    match (errors, i.run) {
        (n, _) if n > 0 => Headline::Error(n),
        (_, Run::Failed { problems }) => Headline::Error(problems.max(1)),
        (_, Run::SaverPaused) => Headline::SaverPaused(i.share),
        (_, Run::Running) => Headline::Indexing(i.share),
        (_, Run::Paused) => Headline::Paused(i.share),
        (_, Run::Done { .. }) => Headline::Done,
    }
}

#[cfg(test)]
#[path = "headline_tests.rs"]
mod tests;
