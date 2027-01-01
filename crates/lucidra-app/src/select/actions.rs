// SPDX-License-Identifier: GPL-3.0-or-later
//! What the bars do with the selection: ♥ Favorite on every selected item, and Move to Trash (the
//! confirm card, "Don't ask again", ONE worker thread for the files, ONE catalog update for the
//! tiles, one entry per file on the app's Undo stack: AC-SEL-5, AC-SEL-6).
use std::path::PathBuf;

use iced::Task;
use lucidra_library::ident::Id;
use lucidra_platform::fileop::Failure;

use super::update::Msg;
use crate::app::{Message, State};
use crate::files::Change;
use crate::library::Which;

/// One file on its way to the trash: where it is, what it is (its thumbnail, its name) and the
/// place it had in the Viewer's folder list (where Undo puts it back).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Target {
    pub path: PathBuf,
    pub asset: Option<Id>,
    /// The library item's permanent id (what Nyra's Trash record keys to).
    pub item: Option<Id>,
    pub size: u64,
    /// When it was moved (unix ms): set when the move is recorded.
    pub at_ms: i64,
    pub name: String,
    pub at: usize,
}

/// A Move to Trash asked, waiting on its confirm card (or on its way through).
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    pub files: Vec<Target>,
    /// Asked from the Viewer (its Del): the Viewer does the trash and steps on; else the grid's.
    pub viewer: bool,
}

impl State {
    /// The files of the selection, or of the one tile `key` the action was asked on when nothing
    /// is selected (Delete on a focused tile; a tile's menu on an unselected tile).
    pub(super) fn targets_of(&self, which: Which, only: Option<super::Key>) -> Vec<Target> {
        let lib = &self.library;
        let Some(cat) = lib.catalog.as_ref() else {
            return vec![];
        };
        let order = lib.items_of(which);
        let items: Vec<u32> = match only {
            Some(k) => super::Selection::position(cat, order, &k)
                .map(|p| vec![order[p]])
                .unwrap_or_default(),
            None => self.select.items_in(cat, order),
        };
        items
            .into_iter()
            .filter_map(|i| {
                let it = cat.items.get(i as usize)?;
                Some(Target {
                    path: cat.path(i)?,
                    asset: Some(it.id),
                    item: Some(cat.item_id(i)),
                    size: it.size,
                    name: it.name.to_string_lossy().into_owned(),
                    ..Target::default()
                })
            })
            .collect()
    }

    /// The file at `path` as an Undo entry: its asset and name from the catalog (the name from the
    /// path when the catalog does not hold it), and `at` its place in the Viewer's list.
    pub(crate) fn target_of(&self, path: PathBuf, at: usize) -> Target {
        let found = self.library.catalog.as_ref().and_then(|c| {
            let i = c.find(&path)?;
            let it = c.items.get(i as usize)?;
            Some((
                it.id,
                c.item_id(i),
                it.size,
                it.name.to_string_lossy().into_owned(),
            ))
        });
        let (asset, item, size, name) = match found {
            Some((id, item, size, n)) => (Some(id), Some(item), size, n),
            None => (
                None,
                None,
                0,
                path.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
            ),
        };
        Target {
            path,
            asset,
            item,
            size,
            at_ms: 0,
            name,
            at,
        }
    }

    /// ♥ on every selected item, or off when all of them already are: one write per item on the
    /// database's thread, one catalog copy for the batch. The action done, the selection ends, as
    /// after Move to Trash (owner 2026-12-23).
    pub(crate) fn favorite_selected(&mut self) -> Task<Message> {
        let Some(which) = self.select.grid() else {
            return Task::none();
        };
        let lib = &self.library;
        let Some(cat) = lib.catalog.as_ref() else {
            return Task::none();
        };
        let items = self.select.items_in(cat, lib.items_of(which));
        let all_on = !items.is_empty() && items.iter().all(|&i| cat.items[i as usize].favorite);
        let mut ids: Vec<Id> = items.iter().map(|&i| cat.item_id(i)).collect();
        ids.sort_unstable();
        ids.dedup();
        self.select.clear();
        self.library
            .favorite_many(&ids, !all_on)
            .map(Message::Library)
    }

    /// Whether every selected item is a favourite (the bar's button then reads Unfavorite).
    pub fn selection_all_favorite(&self) -> bool {
        let (Some(which), Some(cat)) = (self.select.grid(), self.library.catalog.as_ref()) else {
            return false;
        };
        let items = self.select.items_in(cat, self.library.items_of(which));
        !items.is_empty() && items.iter().all(|&i| cat.items[i as usize].favorite)
    }

    /// Move to Trash asked: the confirm card first (the one card, `prefs.trash`: its "Don't ask
    /// again" turns the setting off, Settings › General brings it back), or straight through.
    pub fn ask_trash(&mut self, mut ask: Ask) -> Task<Message> {
        // (a server's items are not Nyra's to delete, ADR 0031 §6: the rest of a mixed selection goes on)
        let asked = ask.files.len();
        ask.files
            .retain(|f| !lucidra_core::remote::is_remote(&f.path));
        if ask.files.len() < asked {
            self.notify(crate::activity::New::info(crate::activity::What::ReadOnly));
        }
        if ask.files.is_empty() {
            return Task::none();
        }
        match self.settings.general.ask_trash {
            // (the card is already open: the press does nothing)
            true if self.prefs.trash.is_some() => {}
            true => {
                let (n, words) = (ask.files.len(), crate::i18n::s());
                let name = match n {
                    1 => words.trash_action.to_string(),
                    _ => crate::i18n::fmt(words.m_move_n_trash, &[&n]),
                };
                self.prefs.trash = Some(crate::prefs::TrashAsk {
                    ask,
                    name,
                    dont_ask: false,
                })
            }
            false => return self.trash_now(ask),
        }
        Task::none()
    }

    pub(crate) fn trash_now(&mut self, ask: Ask) -> Task<Message> {
        if ask.viewer {
            return self.viewer_msg(crate::viewer::Msg::Files(crate::viewer::files::Act::Trash));
        }
        if std::mem::replace(&mut self.trashing, true) {
            return Task::none();
        }
        let paths: Vec<PathBuf> = ask.files.iter().map(|t| t.path.clone()).collect();
        let files = ask.files;
        // (the film that plays, in the Player or its floating card: closed first, since Windows
        // moves no file that is open; AC-TR-6)
        let plays = (self.video.path.as_ref()).is_some_and(|p| paths.contains(p));
        let close = match plays {
            true => self.video_msg(crate::video::Msg::Close),
            false => Task::none(),
        };
        let job = move || match plays {
            true => crate::files::trash_closed(paths),
            false => crate::files::trash_many(paths),
        };
        let trash = Task::perform(crate::jobs::blocking("lucidra-files-job", job), move |r| {
            Message::Select(Msg::Trashed(files.clone(), r.unwrap_or_default()))
        });
        Task::batch([close, trash])
    }

    /// The worker answered: what is gone leaves the grid in ONE catalog update and goes on the
    /// Undo stack as one batch; what failed stays, and the toast says how many and why.
    pub(super) fn trashed(
        &mut self,
        files: Vec<Target>,
        answers: Vec<(PathBuf, Result<(), Failure>)>,
    ) -> Task<Message> {
        self.trashing = false;
        let mut done = Vec::new();
        let mut failed: Vec<Failure> = Vec::new();
        for (t, (_, result)) in files.into_iter().zip(answers) {
            match result {
                Ok(()) => done.push(t),
                Err(why) => failed.push(why),
            }
        }
        let count = failed.len();
        if let Some(why) = failed.into_iter().next() {
            let s = crate::i18n::s();
            let line = format!(
                "{} {}",
                crate::i18n::fmt(s.un_failed_n, &[&count]),
                crate::viewer::files::words::failure(&why, s)
            );
            self.trash_failed = Some((self.now, line));
        }
        self.select.clear();
        let changes: Vec<Change> = done
            .iter()
            .map(|t| Change::Removed(t.path.clone()))
            .collect();
        let task = self.library.changed_many(&changes).map(Message::Library);
        let record = self.record_trashed(done);
        Task::batch([task, record])
    }
}
