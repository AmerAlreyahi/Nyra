// SPDX-License-Identifier: GPL-3.0-or-later
//! The search window (docs/specs/search-a2.md): opening it, its one keyboard selection, the
//! recent searches, and what its quick filters and actions do.

use super::*;
use crate::search_window::{self as sw, Act, CHIPS, Pick};

impl State {
    /// The title bar is on screen (the library's pages: not over a film, a photo or the song
    /// stage), so there is a field to search in.
    pub fn bar_shown(&self) -> bool {
        !self.viewer.shown && !self.video.covers() && !self.song_expanded()
    }

    /// The search window is up (or fading out): the live field is in its layer, not in the bar.
    pub fn search_layer(&self) -> bool {
        self.fades
            .search_look(self.modal, iced::Point::ORIGIN)
            .is_some()
    }

    /// The field has the keyboard and the window shows (a click on the field, Ctrl+K, Ctrl+F);
    /// `all`: its text selected (a key), else the caret at its end (a click).
    pub(super) fn open_search(&mut self, all: bool) -> Task<Message> {
        if !matches!(self.modal, Modal::None | Modal::Search) || !self.bar_shown() {
            return Task::none();
        }
        self.modal = Modal::Search;
        self.search_sel = None;
        let put = match all {
            true => iced::widget::operation::select_all(SEARCH_ID),
            false => iced::widget::operation::move_cursor_to_end(SEARCH_ID),
        };
        Task::batch([iced::widget::operation::focus(SEARCH_ID), put])
    }

    /// Enter in the field: the selected row, else the typed search is kept as a recent one and
    /// the window closes on its results (the Search page).
    pub(super) fn search_submit(&mut self) -> Task<Message> {
        if let Some(link) = self.search_link() {
            // (a page: the window says so already)
            return match lucidra_core::film::is_web_page(&link) {
                true => Task::none(),
                false => self.link_msg(links::LinkMsg::Play(link)),
            };
        }
        let recents = self.settings.general.recent_searches.len();
        if let Some(pick) = self.search_sel.and_then(|at| sw::pick_at(at, recents)) {
            return self.search_pick(pick);
        }
        if self.search.trim().is_empty() {
            return Task::none();
        }
        self.keep_search();
        match self.modal {
            Modal::Search => self.close_modal(),
            _ => Task::none(),
        }
    }

    /// The typed search goes first in the recent ones (saved with the settings, this machine
    /// only).
    pub(super) fn keep_search(&mut self) {
        // (a link can hold a password: never kept)
        if self.search.contains("://") {
            return;
        }
        let query = self.search.clone();
        self.settings.general.remember_search(&query);
        self.remember();
    }

    /// ↑ / ↓ over the chips, the recent searches and the actions (only while the window shows
    /// them: with results there is nothing to select).
    pub(super) fn search_move(&mut self, by: i32) {
        if self.searching() {
            return;
        }
        let recents = self.settings.general.recent_searches.len();
        self.search_sel = Some(sw::step(self.search_sel, by, recents));
    }

    /// A chip, a recent search or an action was clicked (or chosen by Enter).
    pub(super) fn search_pick(&mut self, pick: Pick) -> Task<Message> {
        let text = match pick {
            Pick::Chip(i) => CHIPS[i].filter.text(this_year()),
            Pick::Recent(i) => match self.settings.general.recent_searches.get(i) {
                Some(q) => q.clone(),
                None => return Task::none(),
            },
            Pick::Do(act) => return self.search_do(act),
        };
        // the filter is in the field and runs; the caret stays after it for the next word
        self.library.search(&text);
        self.search = text;
        self.search_sel = None;
        Task::batch([
            iced::widget::operation::focus(SEARCH_ID),
            iced::widget::operation::move_cursor_to_end(SEARCH_ID),
        ])
    }

    fn search_do(&mut self, act: Act) -> Task<Message> {
        // (Settings takes the window's place at once; the others close it first)
        let message = match act {
            Act::OpenSettings => Message::OpenSettings,
            Act::ShuffleAll => Message::ShuffleAllMusic,
            Act::AddFolder => Message::Library(library::Msg::PickFolder),
            Act::ShowFavorites => Message::Go(Route::Favorites),
        };
        if act != Act::OpenSettings {
            self.modal = Modal::None;
        }
        self.step(message)
    }

    /// The ✕ of a recent search.
    pub(super) fn search_forget(&mut self, i: usize) {
        let recents = &mut self.settings.general.recent_searches;
        if i < recents.len() {
            recents.remove(i);
            self.remember();
        }
        self.search_sel = None;
    }

    /// "Clear" over the recent searches.
    pub(super) fn search_forget_all(&mut self) {
        self.settings.general.recent_searches.clear();
        self.search_sel = None;
        self.remember();
    }

    /// Esc in the window: the first clears the typed text (the field keeps the caret), the next
    /// closes it.
    pub(super) fn search_escape(&mut self) -> Task<Message> {
        match self.search.is_empty() {
            true => self.close_modal(),
            false => {
                self.end_search();
                self.search_sel = None;
                iced::widget::operation::focus(SEARCH_ID)
            }
        }
    }

    /// Results opened (a photo, a film) from a search keep it among the recent ones, and the
    /// window gives the screen to what opened.
    pub(super) fn follow_search_opened(&mut self, media_before: bool) {
        let media = self.viewer.shown || self.video.covers();
        if media && !media_before && self.library.searching() {
            self.keep_search();
        }
        if media && self.modal == Modal::Search {
            self.modal = Modal::None;
        }
    }

    /// The window's sections and its results slide into each other (a window that has just
    /// opened is simply there).
    pub(super) fn follow_search_find(&mut self, before: Modal, now: Instant) {
        let results = self.searching();
        if *self.search_find.key() == results {
            return;
        }
        match (before, self.modal) {
            (Modal::Search, Modal::Search) => {
                self.search_find.go(results, results, now);
            }
            _ => {
                let pace = lucidra_kit::motion::CROSSFADE_PACE;
                self.search_find = lucidra_kit::anim::Switch::with(results, pace, 0.0, now);
            }
        }
    }

    /// "Shuffle all music": the whole song list, in the Songs page's order, queued in shuffled
    /// play order and playing (a film closes first, one media at a time).
    // ponytail: the first `SONGS_QUEUED` songs, as a click on a song queues them.
    pub(super) fn shuffle_all_music(&mut self) -> Task<Message> {
        let Some(paths) = self.library.all_songs(self.settings.library.songs_sort) else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        if self.video.shown {
            tasks.push(self.video_msg(video::Msg::Close));
        }
        self.player.queue.set_shuffle(true);
        tasks.push(self.player_msg(player::Msg::PlayList(paths)));
        Task::batch(tasks)
    }
}

/// This year's number (UTC), for the "This year" chip.
fn this_year() -> i64 {
    crate::view::library::civil(crate::library::today()).0
}

#[cfg(test)]
#[path = "search_window_tests.rs"]
mod tests;
