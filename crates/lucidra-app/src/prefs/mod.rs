// SPDX-License-Identifier: GPL-3.0-or-later
//! The choices Settings v0.2 added to General, Player and Viewer (docs/specs/settings-v02.md):
//! the messages they send and the little state they keep. The handlers are `update.rs`; the
//! update row's states and words are `updates_row.rs`.
use lucidra_core::settings::ViewerZoom;
use lucidra_core::settings_v02::{BarStyle, Close, OpenIn, ResumeMode};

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
    /// General › Battery › Saver mode: Auto follows the OS, On / Off are the user's word.
    Saver(lucidra_core::settings::SaverMode),
    /// Player › Resume playback, Keep the screen awake.
    ResumeMode(ResumeMode),
    /// Settings › Player › Player controls.
    BarStyle(BarStyle),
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
    /// What was asked to move (a selection, a tile, the Viewer's file), done on Move to Trash.
    pub ask: crate::select::Ask,
    /// The action's name: "Move to Trash", or "Move 5 items to Trash".
    pub name: String,
    /// "Don't ask again" is ticked.
    pub dont_ask: bool,
}

/// What Settings v0.2 keeps beside the settings themselves.
#[derive(Default)]
pub struct Prefs {
    /// The reset confirm card is open.
    pub reset_ask: bool,
    /// The updater's last word, drawn by General › Updates (`State::follow_updates` writes it).
    pub update_row: UpdateRow,
    /// The Move to Trash card, while it is open. One card for every Move to Trash (a grid's selection,
    /// a tile's menu, the Viewer's Del: `State::ask_trash`).
    pub trash: Option<TrashAsk>,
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
