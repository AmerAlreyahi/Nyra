// SPDX-License-Identifier: GPL-3.0-or-later
//! Music filters (docs/specs/music-filters.md, spec MF): one filter state for the Music page, whatever
//! its view. The state is chips (Folder, Artist, Album, Genre, Year, Format, Playlist; each holds one or
//! more values) and the words typed in the page's search box; a typed `artist:Alan` token and the
//! Artist chip are the same pick. [`apply`] is pure and takes the catalog's song list, so every
//! view (Covers, Songs, Artists) calls the same function; [`State`] runs it on a worker and keeps
//! the last answer. The whole wiring a view needs is [`crate::library::Library::music_shown`] and
//! `view::music::filters` (the chip row and its panels).
//!
//! Not remembered across restarts (AC-MF-3): the state lives in memory only.
mod drop;
mod facet;
#[cfg(test)]
pub(crate) mod fixture;
mod matching;
mod state;
mod token;
mod years;

pub use facet::{Facet, facet};
pub use matching::{Answer, Shown, apply, run};
pub use state::{Msg, State, Suggest};
pub use token::{Typed, parse_draft};
pub use years::Span;

pub const PANEL_ID: &str = "music-filter-panel";

/// What a chip filters on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    Folder,
    Artist,
    Album,
    Genre,
    Year,
    Format,
    /// A music server's (its chip is there when the library has one).
    Playlist,
}

impl Field {
    /// The chips' order.
    pub const ALL: [Field; 7] = [
        Field::Folder,
        Field::Artist,
        Field::Album,
        Field::Genre,
        Field::Year,
        Field::Format,
        Field::Playlist,
    ];

    /// The typed token's key (`artist:`), as the owner's decision names them.
    pub fn key(self) -> &'static str {
        match self {
            Field::Folder => "folder",
            Field::Artist => "artist",
            Field::Album => "album",
            Field::Genre => "genre",
            Field::Year => "year",
            Field::Format => "format",
            Field::Playlist => "playlist",
        }
    }

    pub fn of_key(key: &str) -> Option<Field> {
        Field::ALL
            .into_iter()
            .find(|f| f.key().eq_ignore_ascii_case(key))
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

/// The filter: words that must be in a song's title, artist, album or file name, and the picks
/// (several values of one field are alternatives, different fields all apply), in the order made
/// (Backspace removes the last).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Filter {
    pub words: String,
    pub picks: Vec<(Field, Box<str>)>,
    /// Only the songs with a heart (AC-SH-3).
    pub hearts: bool,
    /// Only the songs that come from there (docs/specs/source-filter.md).
    pub origin: crate::origin::Origin,
}

impl Filter {
    /// Nothing is filtered: every song shows.
    pub fn is_empty(&self) -> bool {
        self.words.trim().is_empty()
            && self.picks.is_empty()
            && !self.hearts
            && self.origin == Default::default()
    }

    pub fn has(&self, field: Field, value: &str) -> bool {
        self.picks.iter().any(|(f, v)| *f == field && **v == *value)
    }

    /// Ticks `value` of `field`, or unticks it.
    pub fn toggle(&mut self, field: Field, value: &str) {
        match self.has(field, value) {
            true => self.picks.retain(|(f, v)| !(*f == field && **v == *value)),
            false => self.picks.push((field, value.into())),
        }
    }

    /// The values picked in `field`.
    pub fn of(&self, field: Field) -> impl Iterator<Item = &str> {
        (self.picks.iter())
            .filter(move |(f, _)| *f == field)
            .map(|(_, v)| &**v)
    }

    pub fn remove(&mut self, field: Field) {
        self.picks.retain(|(f, _)| *f != field);
    }

    pub fn clear(&mut self) {
        *self = Filter::default();
    }

    /// This filter without `field`'s picks (the counts of that field's own checklist).
    pub fn without(&self, field: Field) -> Filter {
        Filter {
            words: self.words.clone(),
            picks: (self.picks.iter())
                .filter(|(f, _)| *f != field)
                .cloned()
                .collect(),
            hearts: self.hearts,
            origin: self.origin,
        }
    }
}
