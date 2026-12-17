// SPDX-License-Identifier: GPL-3.0-or-later
//! Undo of the Viewer's own edits (AC-TR-2): the toast that takes the last rename, or the wallpaper,
//! back for 8 s. A trash is not here: every trash (the Viewer's too) is on the app's one stack
//! (`crate::undo`, docs/specs/selection.md AC-SEL-6).
use super::*;

/// One thing Undo can take back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
    /// A wallpaper was set; what each screen showed before (`None`: the OS does not say, so Undo
    /// is not offered, AC-WP-4).
    Wallpaper {
        previous: Option<lucidra_platform::wallpaper::Previous>,
    },
}

/// What Undo can take back now, oldest first, and when the last of it happened.
#[derive(Debug, Default)]
pub struct Undo {
    entries: Vec<Entry>,
    at: Option<Instant>,
}

impl Undo {
    pub fn push(&mut self, e: Entry, now: Instant) {
        self.entries.push(e);
        self.at = Some(now);
    }

    /// Drops the wallpaper entries (a newer wallpaper replaces them: its clean-up may delete the
    /// copies an older one would put back).
    pub fn forget_wallpapers(&mut self) {
        self.entries
            .retain(|e| !matches!(e, Entry::Wallpaper { .. }));
    }

    /// Undo has something to take back (the toast shows).
    pub fn live(&self) -> bool {
        !self.entries.is_empty()
    }

    /// The toast: "Renamed" for a rename, "Set as wallpaper" for a wallpaper.
    pub fn line(&self) -> Option<Line> {
        let last = self.entries.last()?;
        Some(match last {
            Entry::Wallpaper { previous } => Line::Wallpaper {
                undo: previous.is_some(),
            },
            Entry::Renamed { .. } => Line::Undo {
                renamed: true,
                count: 1,
            },
        })
    }

    /// Eight seconds after the last one, nothing is left to take back.
    pub fn tick(&mut self, now: Instant) {
        if self
            .at
            .is_some_and(|at| now.saturating_duration_since(at) >= UNDO_FOR)
        {
            *self = Undo::default();
        }
    }

    /// What Undo takes back and forgets: the last rename or wallpaper.
    pub fn take(&mut self) -> Vec<Entry> {
        self.entries.pop().into_iter().collect()
    }
}

impl Viewer {
    /// Ctrl+Z or the toast's Undo: take back the last rename or wallpaper.
    pub(super) fn undo(&mut self) -> Task<Msg> {
        // (not while the name field has the keys, nor while a job is still running)
        if self.edits.busy || self.edits.renaming.is_some() {
            return Task::none();
        }
        let taken = self.edits.undo.take();
        let Some(first) = taken.first() else {
            return Task::none();
        };
        match first {
            Entry::Renamed { from, to } => {
                let (to, old) = (to.clone(), from.clone());
                self.spawn(Some(Op::Restore), move || jobs::rename_back(to, old))
            }
            Entry::Wallpaper { previous } => {
                let Some(previous) = previous.clone() else {
                    return Task::none();
                };
                let desktop = self.desktop.clone();
                self.spawn(Some(Op::Restore), move || {
                    jobs::wallpaper_back(&*desktop, previous)
                })
            }
        }
    }

    /// Files came back from the trash (the app's Undo put them): each returns to its place in the
    /// folder, and the Viewer shows the one trashed last. A Viewer that is closed shows nothing.
    pub fn put_back(&mut self, each: Vec<(PathBuf, usize, Result<(), Failure>)>) -> Task<Msg> {
        let mut shown = None;
        for (path, at, result) in each {
            if result.is_ok()
                && self.shown
                && !self.files.contains(&path)
                && self.in_this_folder(&path)
            {
                let at = at.min(self.files.len());
                self.files.insert(at, path.clone());
                shown.get_or_insert(path);
            }
        }
        // (the first restored is the one trashed last: where the user was)
        let Some(at) = shown.and_then(|p| self.files.iter().position(|f| *f == p)) else {
            return Task::none();
        };
        self.index = at;
        self.view.set(zoom::Mode::Fit);
        self.snap();
        self.menu = false;
        self.want()
    }

    /// `path` lives in the folder the Viewer lists (an empty list: the folder is not known, yes).
    fn in_this_folder(&self, path: &Path) -> bool {
        self.files
            .first()
            .is_none_or(|f| f.parent() == path.parent())
    }
}
