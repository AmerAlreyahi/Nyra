// SPDX-License-Identifier: GPL-3.0-or-later
//! A photo turned with R or the toolbar is turned in its file too, so every app shows it so
//! (owner 2026-12-23: "make it fully changed, even using different app"). The view turns at once;
//! the file follows on a thread of its own, one photo at a time, quick presses together.
//!
//! What is on screen stays as it was decoded: `Turn::saved` counts the quarters the file has
//! gained since, and a later decode of the photo takes them back off, so the view's own turn
//! holds for the whole visit. Nothing is decoded from a file while it is being replaced.
use lucidra_media::image::turn::{self, Refused};
use lucidra_platform::replace;

use super::*;

/// The turns on their way into their files.
#[derive(Debug, Default)]
pub struct Saves {
    /// The photo being written.
    // ponytail: quitting Nyra within the few ms (a large PNG: a second or two) of a write loses
    // that turn, never the photo; wait for it at exit if it is ever noticed.
    running: Option<PathBuf>,
    /// The photos after it, each with its clockwise quarters (1..=3).
    waiting: Vec<(PathBuf, u8)>,
}

/// `quarters` clockwise into the file of `path` (blocking).
pub fn write(path: &std::path::Path, quarters: u8) -> Result<(), Failure> {
    replace::edit(path, |old| {
        turn::turned(old, path, quarters).map_err(|why| match why {
            Refused::Unsupported => Failure::Unsupported,
            Refused::Damaged(why) => Failure::Failed(why.into()),
        })
    })
}

impl Viewer {
    /// The file of `path` is being replaced: nothing is read from it now.
    pub(in crate::viewer) fn saving(&self, path: &std::path::Path) -> bool {
        self.saves.running.as_deref() == Some(path)
    }

    /// A job works on a file of the Viewer's: a Del or a rename waits for it.
    pub(super) fn at_work(&self) -> bool {
        self.edits.busy || self.saves.running.is_some()
    }

    /// The shown photo was turned a quarter: its file is next.
    pub(in crate::viewer) fn save_turn(&mut self, cw: bool) -> Task<Msg> {
        // (a photo that is not shown, the error card, is not turned blindly)
        let Some(path) = self.current().filter(|_| self.zoom().is_some()).cloned() else {
            return Task::none();
        };
        // (seen in a mirror, a turn goes the other way round)
        let by = if cw != self.turn().flip { 1 } else { 3 };
        match self.saves.waiting.iter_mut().find(|(p, _)| *p == path) {
            Some((_, q)) => *q = (*q + by) % 4,
            None => self.saves.waiting.push((path, by)),
        }
        // (there and back again before it was written: nothing to write)
        self.saves.waiting.retain(|(_, q)| *q != 0);
        self.save_next()
    }

    /// Starts the next write, unless a job runs.
    pub(super) fn save_next(&mut self) -> Task<Msg> {
        if self.at_work() || self.saves.waiting.is_empty() {
            return Task::none();
        }
        let (path, quarters) = self.saves.waiting.remove(0);
        // (a decode on its way may read the old file or the new one: it is asked again after)
        if let Some(slot) = self.images.get_mut(&path) {
            slot.cancel();
        }
        self.saves.running = Some(path.clone());
        let file = path.clone();
        Task::perform(
            crate::jobs::blocking("lucidra-turn", move || write(&file, quarters)),
            move |r| {
                let lost = || Err(Failure::Failed("the job's thread is gone".into()));
                let result = r.unwrap_or_else(lost);
                Msg::Files(Act::Turned(path.clone(), quarters, result))
            },
        )
    }

    /// The file is turned (the library reads it again: its shape and its thumbnail), or it is as
    /// it was and the line says why.
    pub(super) fn turn_saved(
        &mut self,
        path: PathBuf,
        quarters: u8,
        result: Result<(), Failure>,
        fx: &mut Effects,
    ) -> Task<Msg> {
        self.saves.running = None;
        match result {
            Ok(()) => {
                let t = self.turns.entry(path.clone()).or_default();
                t.saved = (t.saved + quarters) % 4;
                fx.changed.push(Change::Edited(path.clone()));
            }
            Err(why) => {
                self.saves.waiting.retain(|(p, _)| *p != path);
                if self.shown {
                    self.failed(Op::Turn, why);
                }
            }
        }
        if !self.shown {
            self.settle_turns();
            return self.save_next();
        }
        // (a mirror asked for while the file was being written was dropped with the decodes)
        Task::batch([self.save_next(), self.flip_shown(&path), self.want()])
    }

    /// No photo is on screen: each file's own turn is the one to show from now on.
    pub(in crate::viewer) fn settle_turns(&mut self) {
        for t in self.turns.values_mut() {
            let ours = if t.flip { t.saved } else { 4 - t.saved };
            t.quarters = (t.quarters + ours) % 4;
            t.saved = 0;
        }
    }

    /// The photo is not at `from` any more (`to`: its new name): what waits for it follows.
    pub(super) fn turns_follow(&mut self, from: &std::path::Path, to: Option<&PathBuf>) {
        match to {
            Some(to) => {
                for (p, _) in self.saves.waiting.iter_mut().filter(|(p, _)| p == from) {
                    p.clone_from(to);
                }
            }
            None => self.saves.waiting.retain(|(p, _)| p != from),
        }
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
