// SPDX-License-Identifier: GPL-3.0-or-later
//! A least-recently-used map with a byte budget (ADR 0011 §5, AC-VIEW-3): decoded images stay
//! for going back, the oldest leave first once the pixels held pass the budget, and entries the
//! caller keeps (the current image and its ±2 window) never leave. Tens of entries at most, so a
//! plain vector (a linear scan) is the fastest and smallest structure.

/// The map. `K` is compared with `==`.
#[derive(Debug)]
pub struct ByteLru<K, V> {
    entries: Vec<Entry<K, V>>,
    clock: u64,
    budget: usize,
}

#[derive(Debug)]
struct Entry<K, V> {
    key: K,
    value: V,
    bytes: usize,
    used: u64,
}

impl<K: PartialEq, V> ByteLru<K, V> {
    pub fn new(budget: usize) -> Self {
        ByteLru {
            entries: Vec::new(),
            clock: 0,
            budget,
        }
    }

    pub fn budget(&self) -> usize {
        self.budget
    }

    /// The bytes held by every entry.
    pub fn bytes(&self) -> usize {
        self.entries.iter().map(|e| e.bytes).sum()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// The value of `key`, marked as just used.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let now = self.tick();
        let e = self.entries.iter_mut().find(|e| &e.key == key)?;
        e.used = now;
        Some(&mut e.value)
    }

    /// The value of `key` (not marked).
    pub fn peek(&self, key: &K) -> Option<&V> {
        self.entries
            .iter()
            .find(|e| &e.key == key)
            .map(|e| &e.value)
    }

    pub fn contains(&self, key: &K) -> bool {
        self.entries.iter().any(|e| &e.key == key)
    }

    /// Puts `value` under `key` (replacing what was there), marked as just used.
    pub fn insert(&mut self, key: K, value: V, bytes: usize) {
        let now = self.tick();
        match self.entries.iter_mut().find(|e| e.key == key) {
            Some(e) => {
                e.value = value;
                e.bytes = bytes;
                e.used = now;
            }
            None => self.entries.push(Entry {
                key,
                value,
                bytes,
                used: now,
            }),
        }
    }

    /// Sets what `key` weighs (a level arrived or left).
    pub fn set_bytes(&mut self, key: &K, bytes: usize) {
        if let Some(e) = self.entries.iter_mut().find(|e| &e.key == key) {
            e.bytes = bytes;
        }
    }

    pub fn remove(&mut self, key: &K) -> Option<V> {
        let i = self.entries.iter().position(|e| &e.key == key)?;
        Some(self.entries.swap_remove(i).value)
    }

    /// Removes the least recently used entries that `keep` does not keep until the bytes held
    /// are within the budget; returns them (oldest first).
    pub fn trim(&mut self, keep: impl Fn(&K) -> bool) -> Vec<(K, V)> {
        let mut out = Vec::new();
        while self.bytes() > self.budget {
            let oldest = self
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| !keep(&e.key))
                .min_by_key(|(_, e)| e.used)
                .map(|(i, _)| i);
            match oldest {
                Some(i) => {
                    let e = self.entries.swap_remove(i);
                    out.push((e.key, e.value));
                }
                None => break,
            }
        }
        out
    }

    /// Keeps only the entries `keep` keeps (in place, no order change for the rest).
    pub fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        self.entries.retain(|e| keep(&e.key, &e.value));
    }

    /// Sets every entry's weight from its value.
    pub fn reweigh(&mut self, bytes: impl Fn(&V) -> usize) {
        for e in &mut self.entries {
            e.bytes = bytes(&e.value);
        }
    }

    /// Every key and value (no order).
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|e| (&e.key, &e.value))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&K, &mut V)> {
        self.entries.iter_mut().map(|e| (&e.key, &mut e.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_view_3_the_oldest_leave_first_once_over_budget() {
        let mut c = ByteLru::new(100);
        c.insert("a", 1, 40);
        c.insert("b", 2, 40);
        c.insert("c", 3, 40);
        // "a" used again: "b" is now the oldest
        assert_eq!(c.get_mut(&"a").copied(), Some(1));
        let gone = c.trim(|_| false);
        assert_eq!(gone, vec![("b", 2)]);
        assert_eq!(c.bytes(), 80);
        assert!(c.contains(&"a") && c.contains(&"c"));
    }

    #[test]
    fn ac_view_3_kept_entries_never_leave_even_over_budget() {
        let mut c = ByteLru::new(10);
        c.insert(1, (), 50);
        c.insert(2, (), 50);
        c.insert(3, (), 50);
        let gone = c.trim(|k| *k != 2);
        assert_eq!(gone.len(), 1);
        assert!(!c.contains(&2));
        // what is kept stays, the budget notwithstanding
        assert_eq!(c.bytes(), 100);
        assert!(c.trim(|_| true).is_empty());
    }

    #[test]
    fn ac_view_3_weights_change_and_replace() {
        let mut c = ByteLru::new(100);
        c.insert("x", 1, 10);
        c.set_bytes(&"x", 90);
        c.insert("x", 2, 95);
        assert_eq!(c.len(), 1);
        assert_eq!(c.bytes(), 95);
        assert_eq!(c.peek(&"x"), Some(&2));
        assert_eq!(c.remove(&"x"), Some(2));
        assert!(c.is_empty());
    }
}
