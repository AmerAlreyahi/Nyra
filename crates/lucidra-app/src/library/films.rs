// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnails of the films in the Player's Up next list and card (AC-NV-4).

use super::*;

impl Library {
    /// Asks for the frames of the films at `paths` (the library's video thumbnails, made on
    /// demand as the grid's are) and keeps them in memory; what else was asked is let go. A film
    /// the library does not hold has none.
    pub fn want_films(&mut self, paths: &[&std::path::Path]) {
        let (Some(cat), Some(cache)) = (self.catalog.clone(), self.cache.clone()) else {
            return;
        };
        let items: Vec<u32> = paths.iter().filter_map(|p| cat.find(p)).collect();
        let all = 0..items.len();
        self.ask(&cat, cache, items, all, None, &|_| thumb::SIDE);
    }
}
