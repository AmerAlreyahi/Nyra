// SPDX-License-Identifier: GPL-3.0-or-later
//! Where what a page shows comes from (docs/specs/source-filter.md): everywhere, this computer, or one server. A
//! filter of the page, never saved: Nyra opens on everywhere.
use lucidra_core::remote::{self, Source};
use lucidra_core::settings_servers::{Server, ServerKind};
use lucidra_library::Catalog;

use crate::app::State;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Origin {
    #[default]
    All,
    /// This computer.
    Here,
    Server(Source),
}

/// The pages that share a filter: photos and films (the Timeline, Videos, Favorites), and music.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shelf {
    Media,
    Music,
}

impl Shelf {
    /// The filter button's id on its page.
    pub const CHIP: &str = "origin-chip";
}

/// An [`Origin`] made ready to test a catalog's items.
#[derive(Debug, Clone, Copy)]
pub enum Keep {
    All,
    Here,
    Root(u32),
    /// The server is not in the catalog.
    None,
}

impl Origin {
    pub fn keep(self, cat: &Catalog) -> Keep {
        match self {
            Origin::All => Keep::All,
            Origin::Here => Keep::Here,
            Origin::Server(s) => {
                let at = (cat.roots.iter()).position(|r| remote::source_of(&r.path) == Some(s));
                at.map_or(Keep::None, |i| Keep::Root(i as u32))
            }
        }
    }
}

impl Keep {
    /// A file that is on both sides is on each (AC-SF-2).
    pub fn has(self, cat: &Catalog, item: u32) -> bool {
        match self {
            Keep::All => true,
            Keep::Here => !cat.is_remote(item),
            Keep::Root(r) => cat.is_on(item, r),
            Keep::None => false,
        }
    }
}

/// A row of the filter's list.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub origin: Origin,
    pub name: String,
    pub count: String,
    /// How the server is: the dot, the words.
    pub note: Option<(iced::Color, String)>,
}

impl State {
    /// The connected servers whose items are on `shelf`; none: there is no filter (AC-SF-1).
    pub fn origins(&self, shelf: Shelf) -> impl Iterator<Item = (Source, &Server)> {
        let cat = self.library.catalog.as_deref();
        (self.settings.servers.iter())
            .filter(move |s| {
                s.shown && s.started && (s.kind == ServerKind::Music) == (shelf == Shelf::Music)
            })
            .filter_map(|s| Some((s.id()?, s)))
            .filter(move |(id, _)| {
                cat.is_some_and(|c| {
                    c.roots
                        .iter()
                        .any(|r| remote::source_of(&r.path) == Some(*id))
                })
            })
    }

    /// The filter's list, with what each has.
    pub fn origin_lines(&self, shelf: Shelf) -> Vec<Line> {
        let s = crate::i18n::s();
        let Some(cat) = self.library.catalog.as_deref() else {
            return Vec::new();
        };
        let items = || {
            let of = |i: &u32| cat.songs[*i as usize].item;
            let (media, songs) = match shelf {
                Shelf::Media => (&cat.timeline[..], 0),
                Shelf::Music => (&[][..], cat.songs.len() as u32),
            };
            media.iter().copied().chain((0..songs).map(move |i| of(&i)))
        };
        let line = |origin: Origin, name: &str, note| {
            let keep = origin.keep(cat);
            let n = items().filter(|&i| keep.has(cat, i)).count();
            Line {
                origin,
                name: name.to_string(),
                count: crate::view::library::group(n as u64),
                note,
            }
        };
        let mut out = vec![
            line(Origin::All, s.sf_everywhere, None),
            line(Origin::Here, s.sp_album_pc, None),
        ];
        for (id, saved) in self.origins(shelf) {
            let note = crate::view::settings::sources_page::brief(self, saved, &id, s);
            out.push(line(
                Origin::Server(id),
                &crate::servers::short_name(saved),
                Some(note),
            ));
        }
        out
    }
}

#[cfg(test)]
#[path = "origin_tests.rs"]
mod tests;
