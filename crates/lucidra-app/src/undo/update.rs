// SPDX-License-Identifier: GPL-3.0-or-later
//! The Undo toast's messages and the restore job (one OS-trash listing for any number of files).
use std::path::PathBuf;
use std::time::Instant;

use iced::Task;
use lucidra_platform::fileop::Failure;

use super::Entry;
use crate::app::{Message, State};
use crate::files::Change;

#[derive(Debug, Clone)]
pub enum Msg {
    /// A file's own Undo.
    One(PathBuf),
    /// "Undo all".
    All,
    /// Ctrl/Cmd+Z: the last batch.
    Last,
    /// ˄ / ˅: the list of the newest five opens or closes.
    Toggle,
    /// ✕.
    Close,
    /// The pointer came to or left the toast.
    Hover(bool),
    /// The slow beat while the toast is up.
    Beat(Instant),
    /// The worker's answer: each file, where it was in the Viewer's list, and how it went.
    Restored(Vec<(PathBuf, usize, i64, Result<(), Failure>)>),
}

impl State {
    pub(crate) fn undo_msg(&mut self, msg: Msg) -> Task<Message> {
        let now = self.now;
        match msg {
            Msg::One(path) => {
                let taken: Vec<Entry> = self.undo.take_one(&path, now).into_iter().collect();
                return self.restore(taken);
            }
            Msg::All => {
                let all = self.undo.take_all();
                return self.restore(all);
            }
            Msg::Last => {
                // (the Viewer's own rename or wallpaper Undo answers Ctrl+Z first)
                if self.viewer.shown && self.viewer.edits.undo.live() {
                    return Task::none();
                }
                let last = self.undo.take_last_batch(now);
                return self.restore(last);
            }
            Msg::Toggle => self.undo.open = !self.undo.open && self.undo.len() > 1,
            Msg::Close => self.undo.close(),
            Msg::Hover(on) => {
                self.undo.hovered = on;
                // (the clock starts again when the pointer leaves)
                if !on {
                    self.undo.touch(now);
                }
            }
            Msg::Beat(t) => {
                self.undo.tick(t);
                if self.trash_failed.as_ref().is_some_and(|(at, _)| {
                    t.saturating_duration_since(*at) >= crate::viewer::files::FAILED_FOR
                }) {
                    self.trash_failed = None;
                }
            }
            Msg::Restored(each) => return self.restored(each),
        }
        Task::none()
    }

    /// Puts `entries` back from the OS trash on a worker thread, listed once.
    fn restore(&mut self, entries: Vec<Entry>) -> Task<Message> {
        if entries.is_empty() {
            return Task::none();
        }
        // (by the handle the one listing found: no OS trash listing here; an entry whose handle is
        // not known yet goes through `restore_rows`' one listing for all of them)
        let places: Vec<(PathBuf, usize, i64)> = entries
            .iter()
            .map(|e| (e.path.clone(), e.at, e.at_ms))
            .collect();
        let slots: Vec<crate::files::Slot> = entries
            .into_iter()
            .map(|e| ((e.path, e.at_ms), e.handle))
            .collect();
        Task::perform(
            crate::jobs::blocking("lucidra-files-job", move || {
                crate::files::restore_rows(slots)
            }),
            move |r| {
                let answers = r.unwrap_or_default();
                Message::Undo(Msg::Restored(
                    places
                        .iter()
                        .filter_map(|(p, at, ms)| {
                            let (_, res) = answers.iter().find(|(k, _)| k.0 == *p && k.1 == *ms)?;
                            Some((p.clone(), *at, *ms, res.clone()))
                        })
                        .collect(),
                ))
            },
        )
    }

    /// The files are back: the grid gets them again (the scan finds them; one catalog update for
    /// the batch), the Viewer shows the one trashed last when it is open on their folder, and a
    /// failure is said once for all of them.
    fn restored(&mut self, each: Vec<(PathBuf, usize, i64, Result<(), Failure>)>) -> Task<Message> {
        let s = crate::i18n::s();
        let mut changes = Vec::new();
        let mut put_back = Vec::new();
        let mut failed: Option<Failure> = None;
        let mut forget = Vec::new();
        for (path, at, ms, result) in each {
            match result {
                Ok(()) => {
                    forget.push((path.clone(), ms));
                    changes.push(Change::Added(path.clone()));
                    put_back.push((path, at, Ok(())));
                }
                Err(why) => {
                    failed.get_or_insert(why);
                }
            }
        }
        if let Some(why) = failed {
            let line = format!(
                "{} {}",
                s.f_undo_failed,
                crate::viewer::files::words::failure(&why, s)
            );
            self.trash_failed = Some((self.now, line));
        }
        // (restored: Nyra's Trash forgets exactly those rows)
        self.library.send(lucidra_library::Cmd::Untrash(forget));
        let lib = self.library.changed_many(&changes).map(Message::Library);
        let view = self.viewer.put_back(put_back).map(Message::Viewer);
        Task::batch([lib, view])
    }
}
