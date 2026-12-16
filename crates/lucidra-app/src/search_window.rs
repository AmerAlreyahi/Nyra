// SPDX-License-Identifier: GPL-3.0-or-later
//! The search window's lists (docs/specs/search-a2.md): the quick filters, the actions, and the
//! keyboard's one selection over chips, recent searches and actions in reading order. Pure: the
//! view draws them, `app::search_window` acts on them.
use lucidra_kit::icon::Icon;

use crate::i18n::Strings;
use crate::settings_search::Words;

/// A quick filter: its icon, its label and the text it puts in the field.
#[derive(Debug, Clone, Copy)]
pub struct Chip {
    pub icon: Icon,
    pub label: Words,
    pub filter: Filter,
}

/// What a chip types.
#[derive(Debug, Clone, Copy)]
pub enum Filter {
    Text(&'static str),
    /// `year:` and this year's number.
    ThisYear,
}

pub const CHIPS: [Chip; 6] = [
    Chip {
        icon: Icon::Picture,
        label: |s| s.l_photos,
        filter: Filter::Text("type:photo"),
    },
    Chip {
        icon: Icon::Film,
        label: |s| s.videos,
        filter: Filter::Text("type:video"),
    },
    Chip {
        icon: Icon::Music,
        label: |s| s.music,
        filter: Filter::Text("type:music"),
    },
    Chip {
        icon: Icon::Heart,
        label: |s| s.favorites,
        filter: Filter::Text("is:favorite"),
    },
    Chip {
        icon: Icon::Clock,
        label: |s| s.sa_this_year,
        filter: Filter::ThisYear,
    },
    Chip {
        icon: Icon::Picture,
        label: |s| s.sa_screenshots,
        filter: Filter::Text("is:screenshot"),
    },
];

impl Filter {
    /// The text for the field, `year` being this year's number.
    pub fn text(self, year: i64) -> String {
        match self {
            Filter::Text(t) => t.to_string(),
            Filter::ThisYear => format!("year:{year}"),
        }
    }
}

/// An action of the "Do" list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    ShuffleAll,
    AddFolder,
    ShowFavorites,
    OpenSettings,
}

/// The "Do" rows: icon, label, and the shortcut label the keys are looked up by (`None`: the
/// action has no shortcut in `view::shortcuts::SHEET`, so none is shown).
pub const ACTS: [(Act, Icon, Words, Option<Words>); 4] = [
    (Act::ShuffleAll, Icon::Shuffle, |s| s.sa_shuffle_all, None),
    (Act::AddFolder, Icon::FolderPlus, |s| s.sa_add_folder, None),
    (
        Act::ShowFavorites,
        Icon::Heart,
        |s| s.sa_show_favorites,
        None,
    ),
    (
        Act::OpenSettings,
        Icon::Settings,
        |s| s.k_settings,
        Some(|s| s.k_settings),
    ),
];

/// A row the keyboard (or a click) can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Chip(usize),
    Recent(usize),
    Do(Act),
}

/// How many rows there are with `recents` recent searches.
pub fn len(recents: usize) -> usize {
    CHIPS.len() + recents + ACTS.len()
}

/// The row at place `at` (chips, then recents, then actions).
pub fn pick_at(at: usize, recents: usize) -> Option<Pick> {
    match at {
        i if i < CHIPS.len() => Some(Pick::Chip(i)),
        i if i < CHIPS.len() + recents => Some(Pick::Recent(i - CHIPS.len())),
        i => ACTS.get(i - CHIPS.len() - recents).map(|a| Pick::Do(a.0)),
    }
}

/// The place of `pick` (the view lights the selected row by it).
pub fn place_of(pick: Pick, recents: usize) -> usize {
    match pick {
        Pick::Chip(i) => i,
        Pick::Recent(i) => CHIPS.len() + i,
        Pick::Do(a) => {
            CHIPS.len() + recents + ACTS.iter().position(|r| r.0 == a).unwrap_or_default()
        }
    }
}

/// ↑ / ↓ from `at`: the first row on ↓ (the last on ↑) when nothing is selected, else one step;
/// it stops at the ends (no wrap: the end is the end).
pub fn step(at: Option<usize>, by: i32, recents: usize) -> usize {
    let last = len(recents) - 1;
    match (at, by < 0) {
        (None, false) => 0,
        (None, true) => last,
        (Some(i), false) => (i + 1).min(last),
        (Some(i), true) => i.saturating_sub(1),
    }
}

/// The shortcut text of an action ("Ctrl ,"), from the sheet the Settings page lists.
pub fn keys_of(label: Words, rtl: bool, s: &'static Strings) -> Option<String> {
    crate::view::shortcuts::keys_for(label(s), rtl, s).map(|k| k.join(" "))
}

#[cfg(test)]
#[path = "search_window_tests.rs"]
mod tests;
