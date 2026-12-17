// SPDX-License-Identifier: GPL-3.0-or-later
//! Favourites in the app (docs/specs/favorites.md, AC-FAV-1, AC-FAV-4): the ♥ is shown at once
//! (a copy of the catalog with the item marked, made off the UI thread), and written to the
//! database on its own thread (`Cmd::Favorite`); the load that follows confirms it.
use super::*;

impl Library {
    /// ♥ `on` for the asset `id`: the grid and the Viewer show it as soon as the copy is made,
    /// the database follows.
    // ponytail: two toggles before the first copy is shown: the second copy is made from the
    // same catalog and dropped as stale (`Msg::Patched`); the load after the writes shows both.
    // Apply the marks to the newest catalog instead if a double press must show at once.
    pub fn favorite(&mut self, id: Id, on: bool) -> Task<Msg> {
        self.send(Cmd::Favorite(id, on));
        let (Some(cat), Some(item)) = (self.catalog.clone(), self.find_id(&id)) else {
            return Task::none();
        };
        let made_at = self.generation;
        Task::perform(
            crate::jobs::blocking("lucidra-library-edit", move || {
                cat.favored(item, on).map(Arc::new)
            }),
            move |r| Msg::Patched(made_at, r.flatten()),
        )
    }

    /// ♥ `on` for every asset in `ids` (a selection): one database write per asset on the
    /// database's thread, ONE copy of the catalog for the batch (AC-SEL-5).
    pub fn favorite_many(&mut self, ids: &[Id], on: bool) -> Task<Msg> {
        for id in ids {
            self.send(Cmd::Favorite(*id, on));
        }
        let Some(cat) = self.catalog.clone() else {
            return Task::none();
        };
        let wanted: HashSet<Id> = ids.iter().copied().collect();
        let made_at = self.generation;
        Task::perform(
            crate::jobs::blocking("lucidra-library-edit", move || {
                let items: Vec<u32> = (0..cat.items.len() as u32)
                    .filter(|&i| wanted.contains(&cat.items[i as usize].id))
                    .collect();
                cat.favored_many(&items, on).map(Arc::new)
            }),
            move |r| Msg::Patched(made_at, r.flatten()),
        )
    }

    /// The item holding asset `id`.
    fn find_id(&self, id: &Id) -> Option<u32> {
        let cat = self.catalog.as_ref()?;
        cat.items
            .iter()
            .position(|it| it.id == *id)
            .map(|i| i as u32)
    }

    /// The asset at `path` and whether it is a favourite (the Viewer's heart). The last answer is
    /// kept per catalog and path: the toolbar asks on every frame it draws, and a folder's items
    /// are searched by name.
    pub fn favorite_at(&self, path: &std::path::Path) -> Option<(Id, bool)> {
        let mut memo = self.favorite_memo.borrow_mut();
        if let Some((g, p, found)) = memo.as_ref()
            && *g == self.generation
            && p == path
        {
            return *found;
        }
        let found = self.catalog.as_ref().and_then(|cat| {
            let it = &cat.items[cat.find(path)? as usize];
            Some((it.id, it.favorite))
        });
        *memo = Some((self.generation, path.to_path_buf(), found));
        found
    }
}

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod tests;
