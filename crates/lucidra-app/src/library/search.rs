// SPDX-License-Identifier: GPL-3.0-or-later
//! The Search page's state (docs/specs/search.md): the query last asked, its generation, the
//! results as the grid's order. The questions go to the library's search thread (debounced
//! there), the answers come back as `Event::Found`; nothing here queries anything.
use lucidra_library::search::worker::Found;

use super::*;
use crate::i18n::Strings;

/// What the Search page shows.
#[derive(Debug, Default)]
pub struct Hits {
    /// The text last asked (the zero state's words).
    pub query: String,
    /// The number of the last question: an answer of another number is stale.
    pub generation: u64,
    /// The matches, newest first, in day sections (the grid's order).
    pub ord: Ordered,
    /// Every match is in `ord` (else more follow).
    pub complete: bool,
    /// The last question could not be answered (the page says so; this is not "no results").
    pub failed: bool,
    /// How long the last answer took (ms).
    pub millis: u32,
    /// Bumped with each answer (the thumbnails are asked again, the layout cut again).
    pub rev: u64,
    /// The empty state's heading, with the query in it (made by [`Hits::retitle`]).
    pub headline: String,
    /// What `headline` was made for: the query and the strings' language.
    titled: Option<(String, *const Strings)>,
    /// The next answer starts a new result list: the grid scrolls to its top.
    fresh: bool,
}

/// The most of the query the empty state quotes.
const QUOTED: usize = 60;

impl Hits {
    /// Makes the empty state's heading for the query in the language `s` (when either changed).
    pub fn retitle(&mut self, s: &'static Strings) {
        let ptr = std::ptr::from_ref(s);
        // (compared in place: this runs with every update, frame ticks included)
        if (self.titled.as_ref()).is_some_and(|(q, p)| *p == ptr && *q == self.query) {
            return;
        }
        let shown: String = match self.query.chars().count() > QUOTED {
            true => self.query.chars().take(QUOTED).chain(['…']).collect(),
            false => self.query.clone(),
        };
        // (the query in an isolate: Latin words in an Arabic line keep their own order and the
        // line's edges)
        self.headline = format!("{} \u{2068}{shown}\u{2069}", s.sr_zero_for);
        self.titled = Some((self.query.clone(), ptr));
    }

    pub fn is_empty(&self) -> bool {
        self.ord.order.is_empty()
    }
}

impl Library {
    /// The text in the search field changed to `text`: asks the library (it waits for a pause in
    /// typing), or ends the search when it is blank.
    pub fn search(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return self.clear_search();
        }
        let first = self.hits.query.is_empty();
        if first || text != self.hits.query {
            self.hits.fresh = true;
        }
        self.hits.query = text.to_string();
        if first {
            self.hits.ord = Ordered::default();
        }
        self.send_query();
    }

    /// Sends the question again for the current catalog (a new catalog came: item numbers moved).
    fn send_query(&mut self) {
        self.hits.generation += 1;
        self.hits.complete = false;
        self.hits.failed = false;
        if let (Some(h), Some(cat)) = (&self.handle, &self.catalog) {
            h.search(self.hits.generation, self.hits.query.clone(), cat.clone());
        }
    }

    /// Ends the search: later answers are stale, the results go.
    pub fn clear_search(&mut self) {
        self.hits.generation += 1;
        self.hits.query.clear();
        self.hits.ord = Ordered::default();
        self.hits.rev += 1;
        self.forget_results();
        self.scroll.remove(&Which::Search);
    }

    /// The results' layouts and cuts are no longer right.
    fn forget_results(&mut self) {
        self.groups.borrow_mut().retain(|c| c.0.0 != Which::Search);
        self.layouts
            .borrow_mut()
            .retain(|c| c.key.0 != Which::Search);
    }

    /// A search is on (the page shows its results or its empty state).
    pub fn searching(&self) -> bool {
        !self.hits.query.is_empty()
    }

    /// A new catalog is about to replace the current one: the matches move to it by asset id
    /// (item numbers are the catalog's own; a match that is gone drops out).
    pub(super) fn carry_hits(&mut self, new: &Catalog) {
        let Some(old) = self
            .catalog
            .as_ref()
            .filter(|_| !self.hits.ord.order.is_empty())
        else {
            return;
        };
        let at: std::collections::HashMap<_, _> = (new.items.iter().enumerate())
            .map(|(i, it)| (it.id, i as u32))
            .collect();
        let items = (self.hits.ord.order.iter())
            .filter_map(|&i| at.get(&old.items.get(i as usize)?.id).copied())
            .collect::<Vec<_>>();
        self.hits.ord = Ordered::sectioned(new, items);
        self.hits.rev += 1;
        self.forget_results();
    }

    /// The catalog changed under a search: asks again so the results follow it.
    pub(super) fn search_again(&mut self) {
        if self.searching() {
            self.send_query();
        }
    }

    /// An answer from the search thread; the task puts the grid back at its top when the
    /// results are of a new query.
    pub(super) fn found(&mut self, f: Found) -> Task<Msg> {
        if f.generation != self.hits.generation || !self.searching() {
            return Task::none();
        }
        let Some(cat) = self.catalog.clone() else {
            return Task::none();
        };
        // ponytail: sectioned here, on the UI thread: 0.6 ms for 100k matches in release (2.4 ms
        // in debug; docs/perf.md). Move it to the search thread if that ever passes a frame.
        self.hits.ord = Ordered::sectioned(&cat, f.items);
        self.hits.complete = f.complete;
        self.hits.failed = f.failed;
        self.hits.millis = f.millis;
        self.hits.rev += 1;
        self.forget_results();
        match std::mem::take(&mut self.hits.fresh) {
            true => {
                self.scroll.remove(&Which::Search);
                self.scroll_to(Which::Search, 0.0)
            }
            false => Task::none(),
        }
    }
}
