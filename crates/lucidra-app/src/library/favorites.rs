// SPDX-License-Identifier: GPL-3.0-or-later
//! Favourites in the app (docs/specs/favorites.md, AC-FAV-1, AC-FAV-4): the ♥ is shown at once
//! (a copy of the catalog with the item marked, made off the UI thread), and written to the
//! database on its own thread (`Cmd::Favorite`); the load that follows confirms it.
use super::*;

impl Library {
    /// ♥ `on` for the item `id` (its permanent id, [`Catalog::item_id`], not the content id the
    /// thumbnails use): the grid and the Viewer show it as soon as the copy is made,
    /// the database follows.
    // ponytail: two toggles before the first copy is shown: the second copy is made from the
    // same catalog and dropped as stale (`Msg::Patched`); the load after the writes shows both.
    // Apply the marks to the newest catalog instead if a double press must show at once.
    pub fn favorite(&mut self, id: Id, on: bool) -> Task<Msg> {
        match self.of_server(&id) {
            true => self.ask_servers(vec![id], on),
            false => self.favorite_here(id, on),
        }
    }

    /// The pictures server `source` had not made yet (a photo it just got) are asked for again.
    pub fn look_again(&mut self, source: &lucidra_core::remote::Source) {
        self.failed.retain(|id| !id.starts_with(source));
        self.thumbs.retry(|id| id.starts_with(source));
        self.rows.retry(|id| id.starts_with(source));
    }

    /// Whether `id` is a server's item: its first half is a connected server's number (ADR 0031 §2).
    fn of_server(&self, id: &Id) -> bool {
        let roots = self.catalog.iter().flat_map(|c| &c.roots);
        let mut sources = roots.filter_map(|r| lucidra_core::remote::source_of(&r.path));
        sources.any(|s| id.starts_with(&s))
    }

    /// A server's items: it is told first, and the heart shows once it agreed (AC-IMM-9).
    fn ask_servers(&mut self, ids: Vec<Id>, on: bool) -> Task<Msg> {
        let mut by: HashMap<[u8; 16], Vec<[u8; 16]>> = HashMap::new();
        for id in &ids {
            let (source, item) = id.split_at(16);
            let part = |b: &[u8]| <[u8; 16]>::try_from(b).unwrap_or_default();
            by.entry(part(source)).or_default().push(part(item));
        }
        let ask = move || {
            by.iter()
                .all(|(source, items)| crate::servers::heart(source, items, on))
        };
        Task::perform(crate::jobs::blocking("nyra-heart", ask), move |ok| {
            Msg::Hearted(ids.clone(), on, ok == Some(true))
        })
    }

    fn favorite_here(&mut self, id: Id, on: bool) -> Task<Msg> {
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
        let (theirs, here): (Vec<Id>, Vec<Id>) = ids.iter().partition(|id| self.of_server(id));
        let servers = match theirs.is_empty() {
            true => Task::none(),
            false => self.ask_servers(theirs, on),
        };
        Task::batch([self.mark(&here, on), servers])
    }

    /// Marks them here (a server's: it agreed).
    pub(super) fn mark(&mut self, ids: &[Id], on: bool) -> Task<Msg> {
        if ids.is_empty() {
            return Task::none();
        }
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
                    .filter(|&i| wanted.contains(&cat.item_id(i)))
                    .collect();
                cat.favored_many(&items, on).map(Arc::new)
            }),
            move |r| Msg::Patched(made_at, r.flatten()),
        )
    }

    /// The grid's first tile of the item `id`.
    fn find_id(&self, id: &Id) -> Option<u32> {
        let cat = self.catalog.as_ref()?;
        (0..cat.items.len() as u32).find(|&i| cat.item_id(i) == *id)
    }

    /// The item at `path` (its permanent id) and whether it is a favourite (the Viewer's heart). The last answer is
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
            let i = cat.find(path)?;
            Some((cat.item_id(i), cat.items[i as usize].favorite))
        });
        *memo = Some((self.generation, path.to_path_buf(), found));
        found
    }
}

#[cfg(test)]
#[path = "favorites_tests.rs"]
mod tests;
