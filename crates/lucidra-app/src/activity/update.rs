// SPDX-License-Identifier: GPL-3.0-or-later
//! The card's messages. What they do to the model is in `feed` (`pause`, `stop`, …); what they
//! ask of the rest of the app (the library, Settings) is done by `app/activity.rs`.
use std::path::PathBuf;
use std::time::Instant;

/// The popover cards: one open at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Card {
    /// From the title bar's pill, at the content card's top end.
    Activity,
    /// From the sidebar's Storage row, at its bottom start.
    Storage,
}

impl Card {
    /// The focus id of what opens it: closing the card gives the focus back there.
    pub fn opener(self) -> &'static str {
        match self {
            Card::Activity => "act-pill",
            Card::Storage => "storage-row",
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The pill or the Storage row was pressed: opens its card, or closes it when it is open.
    Toggle(Card),
    /// Esc or a press outside.
    Close,
    Pause,
    Resume,
    Stop,
    /// Saver holds the run; this one goes on (the next run obeys Saver again).
    RunAnyway,
    /// After a failure, and "Index again" after a finished run.
    TryAgain,
    /// "Close" on the finished banner.
    CloseDone,
    /// Details / Less on the indexing section.
    Details,
    /// A notice's own button (Show, Details, Try again).
    Act(u64),
    /// A notice's ✕ in the history, and "Clear all".
    Dismiss(u64),
    ClearAll,
    /// "Show in folder" on a listed file.
    Reveal(PathBuf),
    /// The banner's ✕: the banner goes, the history keeps the entry.
    HideBanner(u64),
    /// A button of the updates section or line.
    Update(super::upd::Act),
    /// The slow beat while "done" or a toast is up.
    Beat(Instant),
}
