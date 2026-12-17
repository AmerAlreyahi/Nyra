// SPDX-License-Identifier: GPL-3.0-or-later
//! The choices Settings v0.2 added to General, Player and Viewer (docs/specs/settings-v02.md):
//! the messages they send and the little state they keep. The handlers are `update.rs`; the
//! update row's states and words are `updates_row.rs`.
use lucidra_core::settings::ViewerZoom;
use lucidra_core::settings_v02::{Close, OpenIn, ResumeMode};

pub mod langs;
pub mod update;
pub mod updates_row;

pub use updates_row::UpdateRow;

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// General › Open Nyra when you log in. The OS entry is written on a worker.
    OpenAtLogin(bool),
    /// The worker answered: the switch, and whether the entry was written.
    LoginDone(bool, bool),
    /// General › When you close the window.
    Close(Close),
    /// General › Open files in.
    OpenIn(OpenIn),
    /// General › Ask before moving to Trash.
    AskTrash(bool),
    /// Player › Resume playback, Keep the screen awake.
    ResumeMode(ResumeMode),
    KeepAwake(bool),
    /// Player › Preferred subtitle / audio language (ISO 639-2/T; "" = Automatic / Original).
    SubLang(String),
    AudioLang(String),
    /// Viewer › Keep zoom between photos, Opening size.
    KeepZoom(bool),
    OpeningSize(ViewerZoom),
    /// General › Reset all settings…: the confirm card opens, closes or is confirmed.
    ResetAsk,
    ResetCancel,
    ResetConfirm,
    /// General › Updates: the status row's buttons.
    Update(updates_row::Act),
    /// The Move to Trash card (AC-SET2-3): its "Don't ask again" tick, Move to Trash, Cancel.
    TrashTick(bool),
    TrashConfirm,
    TrashCancel,
}

/// A Move to Trash waiting for its answer.
#[derive(Debug, Clone)]
pub struct TrashAsk {
    /// What the Viewer was asked to do, replayed on Move to Trash.
    pub msg: crate::viewer::Msg,
    /// "Don't ask again" is ticked.
    pub dont_ask: bool,
}

/// What Settings v0.2 keeps beside the settings themselves.
#[derive(Default)]
pub struct Prefs {
    /// The reset confirm card is open.
    pub reset_ask: bool,
    /// The updater's last word, drawn by General › Updates. ponytail: nothing fills it until PR
    /// #73's `updates::Updates` merges; it then writes this from the check's thread (and the
    /// row's buttons, `updates_row::Act`, call its `Updater`). Until then the row shows the
    /// version only.
    pub update_row: UpdateRow,
    /// The Move to Trash card, while it is open. One card for every Move to Trash (the Viewer's Del
    /// today; the grid's selection joins with SEL).
    pub trash: Option<TrashAsk>,
    /// The card said Move to Trash: the replayed message is not asked about again.
    pub trash_go: bool,
    /// The language dropdowns' options (`langs.rs`), kept current by `State::update`.
    pub langs: langs::Lists,
    /// Writes the OS's start-up entry (a real run only: tests and goldens touch no OS state).
    pub autostart: Option<fn(bool) -> std::io::Result<()>>,
}

impl std::fmt::Debug for Prefs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prefs")
            .field("reset_ask", &self.reset_ask)
            .field("update_row", &self.update_row)
            .field("trash", &self.trash.is_some())
            .finish()
    }
}

#[cfg(test)]
#[path = "prefs_tests.rs"]
mod tests;
