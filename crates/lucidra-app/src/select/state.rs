// SPDX-License-Identifier: GPL-3.0-or-later
//! The selection's set and its pure operations. Nothing here reads a widget: a tile asks
//! [`Selection::has`] (one hash lookup) when it is built, a range is a slice of the grid's order,
//! and everything survives scrolling, filters and a new catalog by `(asset, file)`.
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use lucidra_library::ident::Id;
use lucidra_library::{Catalog, Item};

use crate::grid::Section;
use crate::library::Which;

/// A selected file: its asset (a content id) and its own path key, so two copies of one photo are
/// two keys and picking one never trashes the other (AC-SEL-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub asset: Id,
    pub file: u64,
}

impl Key {
    pub fn of(it: &Item) -> Key {
        Key {
            asset: it.id,
            file: it.file,
        }
    }

    /// The tile's focus id (the keyboard moves focus to it).
    pub fn tile_id(&self) -> String {
        let a = u64::from_le_bytes([
            self.asset[0],
            self.asset[1],
            self.asset[2],
            self.asset[3],
            self.asset[4],
            self.asset[5],
            self.asset[6],
            self.asset[7],
        ]);
        format!("tile-{a:x}-{:x}", self.file)
    }
}

/// What the day counts were made for: the selection's revision, the catalog's generation, the
/// filter and search revisions folded into one stamp, and the grid.
type CountKey = (u64, u64, Which);

#[derive(Default)]
pub struct Selection {
    /// The one grid it belongs to (`None`: not selecting).
    grid: Option<Which>,
    keys: HashSet<Key>,
    /// Where a Shift range starts (the last plain toggle).
    anchor: Option<Key>,
    /// The keyboard's tile.
    cursor: Option<Key>,
    /// Bumped per change: the cache key of the day counts.
    rev: u64,
    counts: RefCell<Option<(CountKey, Rc<[u32]>)>>,
    /// A rectangle being dragged (`drag.rs`).
    pub(super) sweep: Option<super::drag::Sweeping>,
    /// The tile that should have the keyboard focus once it is built.
    pub(super) focus: Option<Key>,
    /// Goldens: draw this tile as hovered (the pointer cannot be put on a still render).
    hover_pose: Option<Key>,
    /// "N selected" (the bar's words), made once per change, not per frame.
    label: String,
    label_for: (u64, usize),
    /// What the selection was last made consistent with: grid, catalog generation, a stamp of
    /// filter and search (`State::follow_select`).
    pub(super) seen: Option<(Which, u64, u64)>,
}

impl std::fmt::Debug for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Selection")
            .field("grid", &self.grid)
            .field("len", &self.keys.len())
            .finish()
    }
}

impl Selection {
    /// Goldens: tile `key` is drawn as the pointer were over it (its hover check shows).
    #[doc(hidden)]
    pub fn pose_hover(&mut self, key: Key) {
        self.hover_pose = Some(key);
    }

    /// Whether `key` is the posed tile.
    pub fn posed(&self, key: &Key) -> bool {
        self.hover_pose.as_ref() == Some(key)
    }

    /// Selection mode: something is selected (there is no separate flag: the last deselect, Done,
    /// ✕ and Esc all end it).
    pub fn active(&self) -> bool {
        !self.keys.is_empty()
    }

    /// Selection mode in grid `which`.
    pub fn active_in(&self, which: Which) -> bool {
        self.active() && self.grid == Some(which)
    }

    pub fn grid(&self) -> Option<Which> {
        self.grid
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub fn has(&self, key: &Key) -> bool {
        self.keys.contains(key)
    }

    /// "12,480 selected" (formatted when the selection or the language changes, never per frame).
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Makes `label` current for the selection and the language `s`.
    pub fn relabel(&mut self, s: &crate::i18n::Strings) {
        let want = (self.rev, s.sel_n.as_ptr() as usize);
        if self.label_for != want {
            self.label_for = want;
            self.label = crate::i18n::fmt(
                s.sel_n,
                &[&crate::view::library::group(self.keys.len() as u64)],
            );
        }
    }

    /// A rectangle is held (the frame clock is wanted, for its edge scroll).
    pub fn sweeping(&self) -> bool {
        self.sweep.is_some()
    }

    pub fn rev(&self) -> u64 {
        self.rev
    }

    pub fn cursor(&self) -> Option<Key> {
        self.cursor
    }

    pub fn keys(&self) -> impl Iterator<Item = &Key> {
        self.keys.iter()
    }

    fn changed(&mut self) {
        self.rev += 1;
        if self.keys.is_empty() {
            self.grid = None;
            self.anchor = None;
        }
    }

    /// Ends the mode.
    pub fn clear(&mut self) {
        if self.grid.is_some() || !self.keys.is_empty() {
            self.keys.clear();
            self.cursor = None;
            self.sweep = None;
            self.changed();
        }
    }

    /// `key` of grid `which` is selected if it was not, and not if it was; it becomes the anchor
    /// and the keyboard's tile. Another grid's selection is dropped first.
    pub fn toggle(&mut self, which: Which, key: Key) {
        self.enter(which);
        if !self.keys.remove(&key) {
            self.keys.insert(key);
        }
        self.anchor = Some(key);
        self.cursor = Some(key);
        self.changed();
    }

    /// `key` alone selected (a right-click outside the selection).
    pub fn only(&mut self, which: Which, key: Key) {
        self.enter(which);
        self.keys.clear();
        self.keys.insert(key);
        self.anchor = Some(key);
        self.cursor = Some(key);
        self.changed();
    }

    fn enter(&mut self, which: Which) {
        if self.grid != Some(which) {
            self.keys.clear();
            self.grid = Some(which);
        }
    }

    /// Every item of `order` selected (Select all).
    pub fn select_all(&mut self, which: Which, cat: &Catalog, order: &[u32]) {
        self.enter(which);
        self.keys.clear();
        self.keys.reserve(order.len());
        self.keys
            .extend(order.iter().map(|&i| Key::of(&cat.items[i as usize])));
        self.anchor = order.first().map(|&i| Key::of(&cat.items[i as usize]));
        self.changed();
    }

    /// Every key of a list that is not a catalog grid (the Trash page) selected: the same model,
    /// keys instead of items.
    pub fn select_all_keys(&mut self, which: Which, keys: &[Key]) {
        self.enter(which);
        self.keys.clear();
        self.keys.reserve(keys.len());
        self.keys.extend(keys.iter().copied());
        self.anchor = keys.first().copied();
        self.changed();
    }

    /// `range` over a list of keys (the Trash page).
    pub fn range_keys(&mut self, which: Which, keys: &[Key], to: usize, add: bool) {
        self.enter(which);
        let Some(&target) = keys.get(to) else { return };
        let from = self
            .anchor
            .and_then(|a| keys.iter().position(|k| *k == a))
            .unwrap_or(0);
        if !add {
            self.keys.clear();
        }
        self.keys
            .extend(keys[from.min(to)..=from.max(to)].iter().copied());
        if self.anchor.is_none() {
            self.anchor = keys.first().copied();
        }
        self.cursor = Some(target);
        self.changed();
    }

    /// Only the keys of `keys` that are still selected stay (the list changed).
    pub fn keep_keys(&mut self, keys: &[Key]) {
        if self.keys.is_empty() {
            return;
        }
        let kept: Vec<Key> = keys
            .iter()
            .filter(|k| self.keys.contains(k))
            .copied()
            .collect();
        if kept.len() != self.keys.len() {
            self.keys = kept.into_iter().collect();
            self.anchor = self.anchor.filter(|a| self.keys.contains(a));
            self.cursor = self.cursor.filter(|a| self.keys.contains(a));
            self.changed();
        }
    }

    /// The position of `key` in `order` (a scan: ≤ 100k compares, on a press).
    pub fn position(cat: &Catalog, order: &[u32], key: &Key) -> Option<usize> {
        order.iter().position(|&i| {
            cat.items
                .get(i as usize)
                .is_some_and(|it| Key::of(it) == *key)
        })
    }

    /// The range of `order` from the anchor to `to` (an index of `order`), inclusive, in the grid's
    /// order, across sections and rows that were never built. With nothing selected the range
    /// starts at the first tile. `add` keeps what was selected (Ctrl+Shift); else the range replaces
    /// it. The anchor stays; the keyboard's tile is the target.
    pub fn range(&mut self, which: Which, cat: &Catalog, order: &[u32], to: usize, add: bool) {
        self.enter(which);
        let Some(&target) = order.get(to) else { return };
        let from = match self.anchor {
            Some(a) => Self::position(cat, order, &a).unwrap_or(0),
            None => 0,
        };
        let (lo, hi) = (from.min(to), from.max(to));
        if !add {
            self.keys.clear();
        }
        self.keys.reserve(hi - lo + 1);
        self.keys.extend(
            order[lo..=hi]
                .iter()
                .map(|&i| Key::of(&cat.items[i as usize])),
        );
        if self.anchor.is_none() {
            self.anchor = order.first().map(|&i| Key::of(&cat.items[i as usize]));
        }
        self.cursor = Some(Key::of(&cat.items[target as usize]));
        self.changed();
    }

    /// Section `s` of `sections` (a day) selected, or not (Select day / Deselect day).
    pub fn day(&mut self, which: Which, cat: &Catalog, order: &[u32], s: Section, on: bool) {
        self.enter(which);
        let run = order
            .iter()
            .skip(s.start as usize)
            .take(s.len as usize)
            .map(|&i| Key::of(&cat.items[i as usize]));
        match on {
            true => self.keys.extend(run),
            false => run.for_each(|k| {
                self.keys.remove(&k);
            }),
        }
        self.changed();
    }

    /// Only the keys that are still in `order` stay (a filter chip, a new search or a new catalog:
    /// nothing hidden stays selected, so an action never touches what the user cannot see).
    /// O(order), only while something is selected.
    pub fn reconcile(&mut self, cat: &Catalog, order: &[u32]) {
        if self.keys.is_empty() {
            return;
        }
        // (one lookup per shown item; the set is rebuilt only when something dropped out)
        let mut kept: Vec<Key> = Vec::with_capacity(self.keys.len());
        kept.extend(
            order
                .iter()
                .filter_map(|&i| cat.items.get(i as usize))
                .map(Key::of)
                .filter(|k| self.keys.contains(k)),
        );
        if kept.len() != self.keys.len() {
            let mut set = HashSet::with_capacity(kept.len());
            set.extend(kept);
            self.keys = set;
        }
        // (the anchor and the keyboard's tile may be gone)
        self.anchor = self.anchor.filter(|a| self.keys.contains(a));
        self.cursor = self.cursor.filter(|a| self.keys.contains(a));
        self.changed();
    }

    /// A rectangle's live result: the tiles it touches now on top of what was selected before it.
    /// The first frame sets the selection; after that only the difference to the last frame is
    /// applied (no copy of the selection: 100k items on every mouse move).
    pub(super) fn set_swept(&mut self, which: Which, hits: HashSet<Key>) {
        if self.sweep.is_none() {
            return;
        }
        self.enter(which);
        let Some(sw) = self.sweep.as_mut() else {
            return;
        };
        match sw.swept.replace(hits) {
            None => {
                self.keys = sw.base.clone();
                self.keys.extend(sw.swept.iter().flatten().copied());
            }
            Some(old) => {
                let now = sw.swept.as_ref().unwrap_or(&old);
                for k in old.difference(now) {
                    if !sw.base.contains(k) {
                        self.keys.remove(k);
                    }
                }
                self.keys.extend(now.difference(&old).copied());
            }
        }
        self.changed();
    }

    pub(super) fn keys_clone(&self) -> HashSet<Key> {
        self.keys.clone()
    }

    /// The same selection in grid `which` (a folder renumbered by a new catalog).
    pub(super) fn retarget(&mut self, which: Which) {
        self.grid = Some(which);
    }

    /// The keyboard's tile (the Trash page).
    pub fn set_cursor_pub(&mut self, key: Key) {
        self.cursor = Some(key);
    }

    pub(super) fn set_cursor(&mut self, key: Key) {
        self.cursor = Some(key);
    }

    pub(super) fn set_anchor(&mut self, key: Key) {
        self.anchor = Some(key);
    }

    /// How many of each day section are selected, cached per change (a frame never counts).
    pub fn day_counts(
        &self,
        stamp: u64,
        which: Which,
        cat: &Catalog,
        order: &[u32],
        sections: &[Section],
    ) -> Rc<[u32]> {
        let key = (self.rev, stamp, which);
        if let Some((k, c)) = self.counts.borrow().as_ref()
            && *k == key
        {
            return c.clone();
        }
        let counts: Rc<[u32]> = sections
            .iter()
            .map(|s| {
                order
                    .iter()
                    .skip(s.start as usize)
                    .take(s.len as usize)
                    .filter(|&&i| {
                        cat.items
                            .get(i as usize)
                            .is_some_and(|it| self.keys.contains(&Key::of(it)))
                    })
                    .count() as u32
            })
            .collect();
        *self.counts.borrow_mut() = Some((key, counts.clone()));
        counts
    }

    /// The catalog items of the selection, in `order` (what an action runs over).
    pub fn items_in(&self, cat: &Catalog, order: &[u32]) -> Vec<u32> {
        order
            .iter()
            .copied()
            .filter(|&i| {
                cat.items
                    .get(i as usize)
                    .is_some_and(|it| self.keys.contains(&Key::of(it)))
            })
            .collect()
    }
}
