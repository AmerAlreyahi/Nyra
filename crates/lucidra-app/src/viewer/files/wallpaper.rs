// SPDX-License-Identifier: GPL-3.0-or-later
//! Set as wallpaper (docs/specs/wallpaper.md): the menu's "This screen" / "All screens". The copy
//! and the OS calls run on a thread of their own (`jobs::wallpaper`); the Undo toast offers to put
//! the previous picture back when the OS said what it was (AC-WP-4).
use lucidra_platform::wallpaper::{Previous, Scope, Spot, store};

use super::undo::Entry;
use super::*;

impl Viewer {
    /// The shown photo becomes the wallpaper of `scope`, the window being at `spot`. A second
    /// request while a job runs waits for its answer (as Del does).
    pub(super) fn set_wallpaper(&mut self, scope: Scope, spot: Spot) -> Task<Msg> {
        if self.edits.busy || self.edits.renaming.is_some() {
            return Task::none();
        }
        let Some(photo) = self.current().cloned() else {
            return Task::none();
        };
        let desktop = self.desktop.clone();
        // (the data folder is only its path here: nothing is read or made on this thread)
        let Some(dir) = lucidra_core::paths::data_dir().map(|d| d.join(store::FOLDER)) else {
            self.failed(Op::Wallpaper, Failure::Failed("no data folder".into()));
            return Task::none();
        };
        self.spawn(Some(Op::Wallpaper), move || {
            jobs::wallpaper(&*desktop, &photo, scope, spot, &dir)
        })
    }

    /// The wallpaper job answered: the note shows (with Undo when there is something to put
    /// back), or the failure is said.
    pub(super) fn wallpaper_set(&mut self, result: Result<Option<Previous>, Failure>) -> Task<Msg> {
        match result {
            Err(why) => self.failed(Op::Wallpaper, why),
            Ok(previous) => {
                // (the clean-up of this set may have deleted what an older Undo would restore)
                self.edits.undo.forget_wallpapers();
                self.edits
                    .undo
                    .push(Entry::Wallpaper { previous }, Instant::now());
            }
        }
        Task::none()
    }
}

#[cfg(test)]
// (beside `files_tests.rs`, not in this folder: AC-TR-4 scans every file here for calls that delete or
// write over, and these tests make and check real files)
#[path = "../files_wallpaper_tests.rs"]
mod tests;
