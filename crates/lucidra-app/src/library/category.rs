// SPDX-License-Identifier: GPL-3.0-or-later
//! Smart category page state (`docs/specs/tagging.md`, AC-TAG-3).
//!
//! Tracks the open category id, worker request generation, unfiltered matches,
//! and day-sectioned items filtered by Timeline chips (All / Photos / Videos).
use super::*;

/// What a smart category page shows.
#[derive(Debug, Default)]
pub struct CategoryView {
    pub id: &'static str,
    pub generation: u64,
    pub filter: Filter,
    /// Unfiltered matches from the library worker (newest first).
    pub all: Vec<u32>,
    /// Items after `filter`, sectioned by day.
    pub ord: Ordered,
    /// True while an async query is in flight on the library worker.
    pub loading: bool,
    pub failed: bool,
}

impl Library {
    /// Opens category `id` and asks the worker for its matching items.
    pub fn open_category(&mut self, id: &'static str) {
        if self.category.id != id {
            self.category.id = id;
            self.category.all.clear();
            self.category.ord = Ordered::default();
            self.category.filter = Filter::All;
            self.category.failed = false;
            self.scroll.remove(&Which::Category);
        }
        self.send_category();
    }

    /// Sends the current category query to the library search worker.
    pub(super) fn send_category(&mut self) {
        if self.category.id.is_empty() {
            return;
        }
        self.category.generation += 1;
        self.category.failed = false;
        self.category.loading = self.handle.is_some() && self.catalog.is_some();
        if let (Some(h), Some(cat)) = (&self.handle, &self.catalog) {
            h.category(self.category.generation, self.category.id, cat.clone());
        }
    }

    /// Handles `Event::Category` from the worker.
    pub(super) fn category_found(
        &mut self,
        generation: u64,
        id: &'static str,
        items: Vec<u32>,
        complete: bool,
        failed: bool,
    ) {
        if generation != self.category.generation || id != self.category.id {
            return;
        }
        self.category.loading = !complete && !failed;
        self.category.failed = failed;
        self.category.all = items;
        self.rebuild_category();
    }

    /// Applies `self.category.filter` to `self.category.all` and invalidates category caches.
    pub(super) fn rebuild_category(&mut self) {
        let Some(cat) = self.catalog.as_ref() else {
            self.category.ord = Ordered::default();
            self.forget_category();
            return;
        };
        let filter = self.category.filter;
        let filtered = self.category.all.iter().copied().filter(|&i| {
            let k = cat.items[i as usize].kind;
            match filter {
                Filter::All => k != Kind::Audio,
                Filter::Photos => k == Kind::Image,
                Filter::Videos => k == Kind::Video,
            }
        });
        self.category.ord = Ordered::sectioned(cat, filtered);
        self.forget_category();
    }

    fn forget_category(&mut self) {
        self.groups
            .borrow_mut()
            .retain(|c| c.0.0 != Which::Category);
        self.layouts
            .borrow_mut()
            .retain(|c| c.key.0 != Which::Category);
    }

    /// Remaps `self.category.all` across a catalog reload before replacing `self.catalog`.
    pub(super) fn carry_category(&mut self, new: &Catalog) {
        let Some(old) = self
            .catalog
            .as_ref()
            .filter(|_| !self.category.all.is_empty())
        else {
            return;
        };
        let at: HashMap<_, _> = new
            .items
            .iter()
            .enumerate()
            .map(|(i, it)| (it.id, i as u32))
            .collect();
        self.category.all = self
            .category
            .all
            .iter()
            .filter_map(|&i| at.get(&old.items.get(i as usize)?.id).copied())
            .collect();
        let filter = self.category.filter;
        let filtered = self.category.all.iter().copied().filter(|&i| {
            let k = new.items[i as usize].kind;
            match filter {
                Filter::All => k != Kind::Audio,
                Filter::Photos => k == Kind::Image,
                Filter::Videos => k == Kind::Video,
            }
        });
        self.category.ord = Ordered::sectioned(new, filtered);
        self.forget_category();
    }
}
