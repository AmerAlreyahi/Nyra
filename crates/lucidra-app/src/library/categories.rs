// SPDX-License-Identifier: GPL-3.0-or-later
//! The Categories page's data: each category's count and cover, read on a thread of their own
//! (the library's one read of both, then the cached thumbnails of the covers; never an original).
//! Read again with every catalog, when the page opens and when a tagging run ends.
use std::collections::HashSet;

use lucidra_library::categories::summary::{self, Tile};
use lucidra_media::image::Rgba;

use super::*;

#[derive(Debug, Default)]
pub struct CategoriesView {
    /// The categories with something in them (empty ones are not here).
    pub tiles: Vec<Tile>,
    /// The covers' pictures, by item id.
    pub covers: HashMap<Id, Handle>,
    /// How many tiles, as the sidebar says it.
    pub count: String,
    /// The first read has answered.
    pub loaded: bool,
    /// A read is running; `again`: the library changed meanwhile.
    busy: bool,
    again: bool,
}

/// One read's answer.
#[derive(Debug)]
pub struct CategoriesRead {
    pub tiles: Vec<Tile>,
    /// The covers not held yet.
    pub pictures: Vec<(Id, Rgba)>,
}

impl Library {
    /// Reads the categories again (one read at a time: a change during it asks once more).
    pub fn load_categories(&mut self) {
        if self.categories.busy {
            self.categories.again = true;
            return;
        }
        let held: HashSet<Id> = self.categories.covers.keys().copied().collect();
        self.categories.busy = self.read_thread(move |data, cache| {
            let read = lucidra_library::db::open_reader(data)
                .and_then(|c| summary::load(&c))
                .ok()
                .map(|tiles| {
                    let mut seen = held;
                    let pictures = tiles
                        .iter()
                        .filter(|t| seen.insert(t.cover))
                        .filter_map(|t| Some((t.cover, summary::picture(cache, &t.cover)?)))
                        .collect();
                    Arc::new(CategoriesRead { tiles, pictures })
                });
            Some(Inbox::Categories(read))
        });
    }

    pub(super) fn categories_loaded(&mut self, read: Option<Arc<CategoriesRead>>) {
        self.categories.busy = false;
        if let Some(read) = read.and_then(Arc::into_inner) {
            self.set_categories(read);
        }
        if std::mem::take(&mut self.categories.again) {
            self.load_categories();
        }
    }

    /// Shows `read`: a cover that stays keeps its handle (no upload again).
    pub(crate) fn set_categories(&mut self, read: CategoriesRead) {
        let view = &mut self.categories;
        for (id, px) in read.pictures {
            view.covers.insert(
                id,
                lucidra_kit::upload::handle(px.width, px.height, px.pixels),
            );
        }
        view.covers
            .retain(|id, _| read.tiles.iter().any(|t| t.cover == *id));
        view.count = crate::view::library::group(read.tiles.len() as u64);
        view.tiles = read.tiles;
        view.loaded = true;
    }
}
