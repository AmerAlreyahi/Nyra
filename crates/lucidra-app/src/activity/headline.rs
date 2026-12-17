// SPDX-License-Identifier: GPL-3.0-or-later
//! The one function that orders what the status surfaces say (ADR 0027 §5): the pill, its
//! tooltip and the card's sections all read it; no view re-decides.
use super::model::{Activity, Run};
use super::upd::Update;

/// What the pill says (the share is 0..=1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Headline {
    /// Open notices of severity Error.
    Error(u32),
    /// An update is downloaded and waits for a restart.
    UpdateReady,
    SaverPaused(f32),
    /// An update downloads (its share).
    Downloading(f32),
    Indexing(f32),
    Paused(f32),
    Done,
    Idle,
}

/// `Error > UpdateReady > SaverPaused > Downloading > Indexing | Paused > Done > Idle`.
pub fn headline(a: &Activity) -> Headline {
    let errors = a.notices.errors();
    let run = a.indexing.as_ref().map(|i| (i.run, i.share));
    if errors > 0 {
        return Headline::Error(errors);
    }
    if let Some((Run::Failed { problems }, _)) = run {
        return Headline::Error(problems.max(1));
    }
    if matches!(a.update, Update::Ready { .. }) {
        return Headline::UpdateReady;
    }
    match run {
        Some((Run::SaverPaused, share)) => Headline::SaverPaused(share),
        _ if matches!(a.update, Update::Downloading { .. }) => {
            Headline::Downloading(a.update.share())
        }
        Some((Run::Running, share)) => Headline::Indexing(share),
        Some((Run::Paused, share)) => Headline::Paused(share),
        Some((Run::Done { .. }, _)) => Headline::Done,
        _ => Headline::Idle,
    }
}

#[cfg(test)]
#[path = "headline_tests.rs"]
mod tests;
