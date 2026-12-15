// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's filter as the library offers it (docs/specs/music-filters.md): the songs a
//! view shows, and the list's scroll when the filter changes under it. The rest is
//! `music_filter`.
use iced::Task;

use super::*;
use crate::music_filter::{self, Shown};

impl Library {
    /// The songs the Music page shows now: every one, or the filter's last answer. THE function
    /// a Music view calls (Songs, Covers and Artists alike).
    pub fn music_shown(&self) -> Shown<'_> {
        let n = self.catalog.as_ref().map_or(0, |c| c.songs.len());
        Shown::new(self.music.hits.as_ref().map(|a| a.hits.as_slice()), n)
    }

    /// The task of a filter message, and the song list back at its top when the filter changed.
    pub(super) fn music_rewound(&mut self, task: Task<music_filter::Msg>) -> Task<Msg> {
        let task = task.map(Msg::Music);
        if !self.music.take_rewind() {
            return task;
        }
        self.songs_scroll.0 = 0.0;
        Task::batch([
            task,
            iced::widget::operation::scroll_to(
                SONGS_ID,
                iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
            ),
        ])
    }
}

#[cfg(test)]
#[path = "music_tests.rs"]
mod tests;
