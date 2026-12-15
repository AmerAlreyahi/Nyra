// SPDX-License-Identifier: GPL-3.0-or-later
//! The play queue (AC-AUDIO-2, AC-AUDIO-3): a pure state machine, no IO, no clock.
//!
//! The list keeps the order the user sees (and edits); the *play order* is a permutation of it:
//! the identity, or with shuffle on the current item first and the rest in a random order. Next
//! and previous walk the play order; repeat decides what happens at its ends. Every edit keeps the
//! current item current (removing it moves on to the one after it).
use std::ops::Range;

pub use lucidra_core::settings::Repeat;

/// Why the queue moves on: the track ended by itself, or the user asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advance {
    /// End of the track: repeat one plays it again.
    Auto,
    /// Next button / key: repeat one moves on too.
    User,
}

/// The queue of `T` (the app's tracks).
#[derive(Debug, Clone)]
pub struct Queue<T> {
    items: Vec<T>,
    /// The play order: indexes into `items`, each once.
    order: Vec<usize>,
    current: Option<usize>,
    shuffle: bool,
    repeat: Repeat,
    /// xorshift state for shuffling (seeded by the caller: tests are repeatable).
    seed: u64,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Queue {
            items: Vec::new(),
            order: Vec::new(),
            current: None,
            shuffle: false,
            repeat: Repeat::Off,
            seed: 0x9E37_79B9_7F4A_7C15,
        }
    }
}

impl<T> Queue<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items in list order.
    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn get(&self, i: usize) -> Option<&T> {
        self.items.get(i)
    }

    pub fn get_mut(&mut self, i: usize) -> Option<&mut T> {
        self.items.get_mut(i)
    }

    /// The current item's index in list order.
    pub fn current(&self) -> Option<usize> {
        self.current
    }

    pub fn current_item(&self) -> Option<&T> {
        self.current.and_then(|i| self.items.get(i))
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> Repeat {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: Repeat) {
        self.repeat = repeat;
    }

    /// Seeds the shuffle (the app passes the clock; tests a constant).
    pub fn seed(&mut self, seed: u64) {
        self.seed = seed | 1;
    }

    /// Appends `items`; their indexes. Nothing becomes current (the caller plays one).
    pub fn add(&mut self, items: impl IntoIterator<Item = T>) -> Range<usize> {
        let start = self.items.len();
        self.items.extend(items);
        let end = self.items.len();
        match self.shuffle {
            // new items join the not-yet-played part of the order at random places
            true => {
                let from = self.order_pos().map_or(0, |p| p + 1);
                for i in start..end {
                    let room = self.order.len() - from + 1;
                    let at = from + (self.random() % room as u64) as usize;
                    self.order.insert(at, i);
                }
            }
            false => self.order.extend(start..end),
        }
        start..end
    }

    /// Makes `i` current (a row played). `false`: no such item.
    pub fn play(&mut self, i: usize) -> bool {
        if i >= self.items.len() {
            return false;
        }
        self.current = Some(i);
        if self.shuffle {
            // the played one leads the order; the rest keeps its shuffled order
            self.order.retain(|&o| o != i);
            self.order.insert(0, i);
        }
        true
    }

    /// Makes `i` current without touching the play order (next / previous / a gapless
    /// switch; a row the user picks goes through [`play`](Self::play)). `false`: no such item.
    pub fn set_current(&mut self, i: usize) -> bool {
        if i >= self.items.len() {
            return false;
        }
        self.current = Some(i);
        true
    }

    /// The first item after the current one in the play order that `ok` accepts: on `Auto`,
    /// repeat one gives the current item (if `ok`); repeat all wraps around once; off stops at
    /// the end. Nothing current: the first acceptable item of the order.
    pub fn peek_next_matching(&self, why: Advance, ok: impl Fn(&T) -> bool) -> Option<usize> {
        let n = self.order.len();
        let Some(p) = self.order_pos() else {
            return self.order.iter().copied().find(|&i| ok(&self.items[i]));
        };
        if why == Advance::Auto
            && self.repeat == Repeat::One
            && let Some(c) = self.current
            && ok(&self.items[c])
        {
            return Some(c);
        }
        let steps = match self.repeat {
            Repeat::Off => n - 1 - p,
            _ => n - 1,
        };
        (1..=steps)
            .map(|k| self.order[(p + k) % n])
            .find(|&i| ok(&self.items[i]))
    }

    /// Stops: nothing current (the items stay).
    pub fn stop(&mut self) {
        self.current = None;
    }

    /// Where the current item is in the play order.
    fn order_pos(&self) -> Option<usize> {
        let c = self.current?;
        self.order.iter().position(|&o| o == c)
    }

    /// What follows the current item: on `Auto`, repeat one gives the same item; at the end of
    /// the order repeat all wraps, off gives `None`. Nothing current: the order's first.
    pub fn peek_next(&self, why: Advance) -> Option<usize> {
        if self.items.is_empty() {
            return None;
        }
        let Some(p) = self.order_pos() else {
            return self.order.first().copied();
        };
        if why == Advance::Auto && self.repeat == Repeat::One {
            return self.current;
        }
        match self.order.get(p + 1) {
            Some(&n) => Some(n),
            None if self.repeat != Repeat::Off => self.order.first().copied(),
            None => None,
        }
    }

    /// Moves on (see [`peek_next`](Self::peek_next)); the new current. At the end with repeat
    /// off, nothing is current and `None` comes back.
    pub fn next(&mut self, why: Advance) -> Option<usize> {
        let n = self.peek_next(why);
        self.current = n;
        n
    }

    /// The item before the current one in the play order (repeat all wraps to the last).
    pub fn peek_previous(&self) -> Option<usize> {
        let p = self.order_pos()?;
        match p.checked_sub(1) {
            Some(q) => Some(self.order[q]),
            None if self.repeat == Repeat::All => self.order.last().copied(),
            None => None,
        }
    }

    /// Previous exists (the button dims without one).
    pub fn has_previous(&self) -> bool {
        self.peek_previous().is_some()
    }

    pub fn previous(&mut self) -> Option<usize> {
        let p = self.peek_previous()?;
        self.current = Some(p);
        Some(p)
    }

    /// Shuffle on: the current item first, the rest in a random order. Off: list order.
    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        let n = self.items.len();
        self.order.clear();
        self.order.extend(0..n);
        if !on {
            return;
        }
        // Fisher–Yates over the order, then the current one to the front
        for i in (1..n).rev() {
            let j = (self.random() % (i as u64 + 1)) as usize;
            self.order.swap(i, j);
        }
        if let Some(c) = self.current {
            self.order.retain(|&o| o != c);
            self.order.insert(0, c);
        }
    }

    /// Moves item `i` to right after the current one (in the list and in the play order).
    /// Nothing current, or `i` is current: unchanged. The item's new index.
    pub fn play_next(&mut self, i: usize) -> Option<usize> {
        let c = self.current?;
        if i >= self.items.len() || i == c {
            return None;
        }
        let to = if i < c { c } else { c + 1 };
        self.move_to(i, to);
        // in the play order: right after the current one
        let moved = to;
        self.order.retain(|&o| o != moved);
        let p = self.order_pos().map_or(0, |p| p + 1);
        self.order.insert(p, moved);
        Some(moved)
    }

    /// Moves item `i` by `by` places in the list (Alt+↑ / Alt+↓), clamped to the list. Its new
    /// index (`None`: no such item).
    pub fn move_by(&mut self, i: usize, by: isize) -> Option<usize> {
        if i >= self.items.len() {
            return None;
        }
        let to = (i as isize + by).clamp(0, self.items.len() as isize - 1) as usize;
        self.move_to(i, to);
        Some(to)
    }

    /// Moves item `from` to index `to` in the list; the play order keeps pointing at the same
    /// items.
    fn move_to(&mut self, from: usize, to: usize) {
        if from == to {
            return;
        }
        let item = self.items.remove(from);
        self.items.insert(to, item);
        // where each old index went
        let map = |i: usize| -> usize {
            if i == from {
                to
            } else if from < to && i > from && i <= to {
                i - 1
            } else if to < from && i >= to && i < from {
                i + 1
            } else {
                i
            }
        };
        for o in &mut self.order {
            *o = map(*o);
        }
        if !self.shuffle {
            // keep list order = play order when not shuffled
            self.order.sort_unstable();
        }
        self.current = self.current.map(map);
    }

    /// Removes item `i`. When it was the current one, the item after it in the play order becomes
    /// current (repeat all wraps; at the end with repeat off nothing is current). `true`: it was
    /// the current one.
    pub fn remove(&mut self, i: usize) -> Option<(T, bool)> {
        if i >= self.items.len() {
            return None;
        }
        let was_current = self.current == Some(i);
        let after = match was_current {
            true => self.peek_next(Advance::User).filter(|&n| n != i),
            false => self.current,
        };
        let item = self.items.remove(i);
        self.order.retain(|&o| o != i);
        let shift = |o: usize| if o > i { o - 1 } else { o };
        for o in &mut self.order {
            *o = shift(*o);
        }
        self.current = after.map(shift);
        Some((item, was_current))
    }

    /// Empties the queue.
    pub fn clear(&mut self) {
        self.items.clear();
        self.order.clear();
        self.current = None;
    }

    /// The items in play order from the current one (for "Up next"-style views and tests).
    pub fn play_order(&self) -> &[usize] {
        &self.order
    }

    // The rows of the Up next list. Shuffle off: the list, row = list index. Shuffle on: the play
    // order from the current item (row 0, the played ones above it are history and not shown), so
    // the row after it is exactly what Next plays. Every row action goes row -> item through here.

    /// The play order's position of row 0: the current item's with shuffle on, else 0.
    fn row_base(&self) -> usize {
        match self.shuffle {
            true => self.order_pos().unwrap_or(0),
            false => 0,
        }
    }

    /// How many rows Up next has.
    pub fn rows(&self) -> usize {
        self.order.len() - self.row_base()
    }

    /// The list index of the item in `row`.
    pub fn item_at_row(&self, row: usize) -> Option<usize> {
        self.order.get(self.row_base() + row).copied()
    }

    /// The row showing list item `item` (`None`: played already, with shuffle on, or no such item).
    pub fn row_of(&self, item: usize) -> Option<usize> {
        let at = self.order.iter().position(|&o| o == item)?;
        at.checked_sub(self.row_base())
    }

    /// The current item's row.
    pub fn current_row(&self) -> Option<usize> {
        self.row_of(self.current?)
    }

    /// The items from row 0 on, in row order.
    pub fn row_items(&self) -> impl Iterator<Item = &T> {
        self.order[self.row_base()..]
            .iter()
            .map(|&i| &self.items[i])
    }

    /// Moves the item in `row` by `by` rows (Alt+↑ / Alt+↓), clamped to the rows. Shuffle off:
    /// [`move_by`](Self::move_by). Shuffle on: the play order changes, not the list; the playing
    /// row stays first and nothing moves above it. The row it lands on (`None`: no such row).
    pub fn move_row(&mut self, row: usize, by: isize) -> Option<usize> {
        if !self.shuffle {
            return self.move_by(row, by);
        }
        let base = self.row_base();
        let from = base + row;
        if from >= self.order.len() {
            return None;
        }
        // (the playing item is row 0: it stays, and no other goes above it)
        let lead = usize::from(self.order_pos().is_some());
        if row < lead {
            return Some(row);
        }
        let to = (from as isize + by).clamp((base + lead) as isize, self.order.len() as isize - 1);
        let item = self.order.remove(from);
        self.order.insert(to as usize, item);
        Some(to as usize - base)
    }

    fn random(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.seed;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
