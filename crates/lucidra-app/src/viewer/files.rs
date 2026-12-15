// SPDX-License-Identifier: GPL-3.0-or-later
//! Del, F2 and Undo in the Viewer (docs/specs/trash-rename.md, AC-TR-1..5): the shown photo goes
//! to the OS trash (never deleted: AGENTS rule 6) or is renamed in its folder, each on a thread
//! of its own, and the Undo toast takes it back for 8 s.
//!
//! "Set as wallpaper" (docs/specs/wallpaper.md, AC-WP-1..5) rides on the same Undo toast: the copy
//! is cut and the OS asked on a thread of its own, and Undo puts the previous picture back.
//!
//! One part per file (ADR 0019): `jobs` the blocking work (the OS calls), `trash`, `wallpaper` and
//! `undo` the state changes after it, `rename` the name field, `words` the friendly lines. The OS
//! side is `lucidra_platform::{trash, rename, names, wallpaper}`.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Task;
use lucidra_core::settings;
use lucidra_platform::fileop::Failure;

use super::*;

mod jobs;
mod rename;
mod trash;
mod undo;
mod wallpaper;
pub mod words;

pub use self::rename::{FIELD_ID, Renaming};
pub use self::undo::{Entry, Undo};

/// Undo stays this long after the last thing it can take back (PLAN.md §4: 8 s).
pub const UNDO_FOR: Duration = lucidra_kit::motion::UNDO_FOR;
/// A failure's line stays this long.
pub const FAILED_FOR: Duration = lucidra_kit::motion::TOAST_FOR;

/// What the user asked (the `Msg::Files` of this feature).
#[derive(Debug, Clone)]
pub enum Act {
    /// Del, the toolbar's trash and the menu's "Move to trash": the shown photo.
    Trash,
    /// Ctrl+Z and the toast's Undo.
    Undo,
    /// F2 and the menu's Rename: the title pill becomes a field.
    Rename,
    /// The field's text changed.
    Edit(String),
    /// Enter in the field.
    Commit,
    /// Esc in the field.
    Cancel,
    /// "Set as wallpaper" on these screens, the window being at this spot.
    Wallpaper(
        lucidra_platform::wallpaper::Scope,
        lucidra_platform::wallpaper::Spot,
    ),
    /// A job finished.
    Done(Done),
}

/// What a job reports back.
#[derive(Debug, Clone)]
pub enum Done {
    /// `path` went to the trash, or why not.
    Trashed {
        path: PathBuf,
        result: Result<(), Failure>,
    },
    /// An Undo of trashes: each file (its place) put back, or why not.
    Restored(Vec<(PathBuf, usize, Result<(), Failure>)>),
    /// `from` was renamed (the new path), or why not; `undo`: it was an Undo's rename back.
    Renamed {
        from: PathBuf,
        result: Result<PathBuf, Failure>,
        undo: bool,
    },
    /// A wallpaper was set (what each screen showed before, when the OS says: Undo needs it), or why not.
    Wallpaper(Result<Option<lucidra_platform::wallpaper::Previous>, Failure>),
    /// Undo put the previous wallpaper back, or why not.
    WallpaperBack(Result<(), Failure>),
    /// The job's thread could not start or died; what it was doing (`None`: a rename).
    Lost(Option<Op>),
}

/// What the app must follow in the library after an update (the grid and the catalog).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A file left its folder (the OS trash has it).
    Removed(PathBuf),
    /// A file came back.
    Added(PathBuf),
    Renamed {
        from: PathBuf,
        to: PathBuf,
    },
}

impl Change {
    /// The path the change is about (where the library looks for its root).
    pub fn path(&self) -> &std::path::Path {
        match self {
            Change::Removed(p) | Change::Added(p) | Change::Renamed { from: p, .. } => p,
        }
    }
}

/// What an operation was, for the words of its failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Trash,
    Restore,
    Wallpaper,
}

/// The line over the toolbar (a note: `Appear` in `notes.rs`).
#[derive(Debug, Clone, PartialEq)]
pub enum Line {
    /// "Moved to trash · Undo": `count` trashes (or one rename) the Undo takes back.
    Undo { renamed: bool, count: usize },
    /// "Set as wallpaper", with its Undo when the OS told what it replaced.
    Wallpaper { undo: bool },
    /// A trash or an Undo that failed.
    Failed(Op, Failure),
}

/// The Viewer's file edits: Undo, the name field, the job in flight.
#[derive(Debug, Default)]
pub struct Edits {
    pub undo: Undo,
    pub renaming: Option<Renaming>,
    /// A job is running: another Del, Undo or Enter waits for its answer instead of racing it.
    busy: bool,
    failed: Option<(Instant, Op, Failure)>,
}

impl Edits {
    /// The note to show now.
    pub fn line(&self) -> Option<Line> {
        match &self.failed {
            Some((_, op, why)) => Some(Line::Failed(*op, why.clone())),
            None => self.undo.line(),
        }
    }

    /// Something here ends by itself (a beat is wanted until it has).
    pub fn waiting(&self) -> bool {
        self.failed.is_some() || self.undo.live()
    }

    /// A beat: what has been shown long enough goes.
    pub(super) fn tick(&mut self, now: Instant) {
        self.undo.tick(now);
        if self
            .failed
            .as_ref()
            .is_some_and(|(at, ..)| now.saturating_duration_since(*at) >= FAILED_FOR)
        {
            self.failed = None;
        }
    }

    /// The Viewer closed: Undo is gone (the files stay in the OS trash).
    pub(super) fn close(&mut self) {
        *self = Edits::default();
    }
}

impl Viewer {
    /// The feature's messages.
    pub(super) fn files_step(
        &mut self,
        act: Act,
        settings: &settings::Viewer,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match act {
            Act::Trash => self.trash_shown(),
            Act::Undo => self.undo(),
            Act::Wallpaper(scope, spot) => self.set_wallpaper(scope, spot),
            Act::Rename => self.begin_rename(),
            Act::Edit(text) => {
                self.edit_name(text);
                Task::none()
            }
            Act::Commit => self.commit_rename(),
            Act::Cancel => {
                self.edits.renaming = None;
                Task::none()
            }
            Act::Done(done) => {
                let t = self.files_done(done, settings, fx);
                Task::batch([t, self.slideshow_on_files_changed(settings)])
            }
        }
    }

    fn files_done(
        &mut self,
        done: Done,
        settings: &settings::Viewer,
        fx: &mut Effects,
    ) -> Task<Msg> {
        self.edits.busy = false;
        if !self.shown {
            // closed meanwhile: no Undo, no list; the library still follows what happened
            Self::after_close(done, fx);
            return Task::none();
        }
        match done {
            Done::Trashed { path, result } => self.trashed(path, result, settings, fx),
            Done::Lost(op) => {
                let why = Failure::Failed("the job's thread is gone".into());
                match (op, self.edits.renaming.as_mut()) {
                    (Some(op), _) => self.failed(op, why),
                    // a rename: the field says so, the name stays to be tried again
                    (None, Some(r)) => r.refused = Some(why),
                    (None, None) => {}
                }
                Task::none()
            }
            Done::Restored(each) => self.restored(each, fx),
            Done::Renamed { from, result, undo } => self.renamed(from, result, undo, fx),
            Done::Wallpaper(result) => self.wallpaper_set(result),
            Done::WallpaperBack(result) => {
                if let Err(why) = result {
                    self.failed(Op::Restore, why);
                }
                Task::none()
            }
        }
    }

    /// What a job that lands after the Viewer closed leaves behind: the library's changes only.
    fn after_close(done: Done, fx: &mut Effects) {
        match done {
            Done::Trashed {
                path,
                result: Ok(()),
            } => fx.changed.push(Change::Removed(path)),
            Done::Restored(each) => fx.changed.extend(
                each.into_iter()
                    .filter(|(.., r)| r.is_ok())
                    .map(|(p, ..)| Change::Added(p)),
            ),
            Done::Renamed {
                from,
                result: Ok(to),
                ..
            } => fx.changed.push(Change::Renamed { from, to }),
            _ => {}
        }
    }

    /// A failed trash or put-back: say so for a few seconds, change nothing.
    fn failed(&mut self, op: Op, why: Failure) {
        eprintln!("lucidra: {op:?} failed: {why}");
        self.edits.failed = Some((Instant::now(), op, why));
    }

    /// Runs `job` on a thread of its own; its `Done` comes back as a message.
    fn spawn(&mut self, op: Option<Op>, job: impl FnOnce() -> Done + Send + 'static) -> Task<Msg> {
        self.edits.busy = true;
        self.edits.failed = None;
        Task::perform(
            crate::jobs::blocking("lucidra-files-job", job),
            move |r| match r {
                Some(done) => Msg::Files(Act::Done(done)),
                // the thread could not start or died: `busy` must still end
                None => Msg::Files(Act::Done(Done::Lost(op))),
            },
        )
    }
}

#[cfg(test)]
#[path = "files_tests.rs"]
mod tests;
