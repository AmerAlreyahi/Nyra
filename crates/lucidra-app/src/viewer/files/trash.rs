// SPDX-License-Identifier: GPL-3.0-or-later
//! Move to trash (AC-TR-1): Del, the toolbar's button and the menu's row.
use super::*;

impl Viewer {
    /// Del would move a photo now (one is shown, nothing runs, no slideshow): the confirm card
    /// asks first when Settings says so (AC-SET2-3).
    pub fn can_trash(&self) -> bool {
        self.shown
            && !self.slideshow.active
            && !self.at_work()
            && self.edits.renaming.is_none()
            && self.current().is_some()
    }

    /// The shown photo goes to the OS trash on a thread of its own; the Viewer steps on when it
    /// is there (`trashed`). A second Del while one is running waits for its answer.
    pub(super) fn trash_shown(&mut self) -> Task<Msg> {
        if self.at_work() || self.edits.renaming.is_some() {
            return Task::none();
        }
        let Some(path) = self.current().cloned() else {
            return Task::none();
        };
        self.spawn(Some(Op::Trash), move || jobs::trash(path))
    }

    /// The trash answered. Not trashed: say why, change nothing. Trashed: the next photo shows
    /// (the previous at the end, the empty state when none is left) and Undo can take it back;
    /// the library is told either way (it may be showing a photo the Viewer has moved off).
    pub(super) fn trashed(
        &mut self,
        path: PathBuf,
        result: Result<(), Failure>,
        settings: &settings::Viewer,
        fx: &mut Effects,
    ) -> Task<Msg> {
        if let Err(why) = result {
            self.failed(Op::Trash, why);
            return Task::none();
        }
        fx.changed.push(Change::Removed(path.clone()));
        let Some(at) = self.files.iter().position(|p| *p == path) else {
            // (not in the Viewer's list: still on the stack, to be put back)
            fx.trashed.push((path, 0));
            return Task::none();
        };
        let leaving = at == self.index;
        if leaving {
            // the photo slides out as a step would take it
            self.slide_from_here(true);
        }
        self.files.remove(at);
        if let Some(mut slot) = self.images.remove(&path) {
            slot.cancel();
        }
        self.turns.remove(&path);
        self.turns_follow(&path, None);
        if at < self.index {
            self.index -= 1;
        }
        self.index = self.index.min(self.files.len().saturating_sub(1));
        if leaving {
            self.view.set(self.mode_kept(settings.lock_zoom));
            self.snap();
            self.menu = false;
        }
        // (the app's one Undo stack takes it: `Effects::trashed`)
        fx.trashed.push((path, at));
        self.want()
    }
}
