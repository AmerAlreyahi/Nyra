// SPDX-License-Identifier: GPL-3.0-or-later
//! The thumbnail cache: byte-budgeted, LRU, with pinned entries.

use super::*;

impl Thumbs {
    pub fn new(budget: usize) -> Thumbs {
        Thumbs {
            map: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
            pinned: HashSet::new(),
        }
    }

    /// The thumbnails the grid wants now (kept whatever the budget says).
    pub fn pin(&mut self, ids: HashSet<Id>) {
        self.pinned = ids;
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The thumbnail of `id` (not marked used: the view only reads).
    pub fn peek(&self, id: &Id) -> Option<&Thumb> {
        self.map.get(id).map(|e| &e.0)
    }

    /// Forgets that `ids` had no picture: they are asked for again.
    pub fn retry(&mut self, ids: impl Fn(&Id) -> bool) {
        self.map
            .retain(|id, (t, ..)| !(matches!(t, Thumb::None) && ids(id)));
    }

    /// The thumbnail of `id`, marked as just used.
    pub fn get_mut(&mut self, id: &Id) -> Option<&mut Thumb> {
        self.clock += 1;
        let now = self.clock;
        self.map.get_mut(id).map(|e| {
            e.2 = now;
            &mut e.0
        })
    }

    /// Puts `thumb` (weighing `bytes`) under `id`; the oldest leave once past the budget.
    pub fn insert(&mut self, id: Id, thumb: Thumb, bytes: usize) {
        self.clock += 1;
        if let Some(old) = self.map.insert(id, (thumb, bytes, self.clock)) {
            self.bytes -= old.1;
        }
        self.bytes += bytes;
        if self.bytes > self.budget {
            let mut by_age: Vec<(u64, Id)> = self.map.iter().map(|(k, v)| (v.2, *k)).collect();
            by_age.sort_unstable();
            let goal = self.budget / 10 * 9;
            for (_, k) in by_age {
                if self.bytes <= goal {
                    break;
                }
                if self.pinned.contains(&k) {
                    continue;
                }
                if let Some(v) = self.map.remove(&k) {
                    self.bytes -= v.1;
                }
            }
        }
    }
}
