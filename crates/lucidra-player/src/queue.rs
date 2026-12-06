// SPDX-License-Identifier: GPL-3.0-or-later
//! The play queue (AC-AUDIO-2, AC-AUDIO-3): a pure state machine, no IO, no clock.
//!
//! The list keeps the order the user sees (and edits); the *play order* is a permutation of it:
//! the identity, or with shuffle on the current item first and the rest in a random order. Next
//! and previous walk the play order; repeat decides what happens at its ends. Every edit keeps the
//! current item current (removing it moves on to the one after it).
use std::ops::Range;

/// Repeat: off, the whole queue, one item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

impl Repeat {
    /// Off → All → One → Off (the button and Alt+R).
    pub fn cycled(self) -> Repeat {
        match self {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        }
    }
}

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
mod tests {
    use super::*;

    fn q(n: usize) -> Queue<usize> {
        let mut q = Queue::new();
        q.seed(42);
        q.add(0..n);
        q
    }

    #[test]
    fn ac_audio_2_add_appends_and_nothing_plays_until_asked() {
        let mut q = q(3);
        assert_eq!(q.current(), None);
        assert_eq!(q.add([10, 11]), 3..5);
        assert_eq!(q.items(), &[0, 1, 2, 10, 11]);
        assert!(q.play(3));
        assert_eq!(q.current_item(), Some(&10));
        assert!(!q.play(9), "no such row");
    }

    #[test]
    fn ac_audio_3_next_and_previous_with_repeat_off() {
        let mut q = q(3);
        q.play(0);
        assert!(!q.has_previous(), "previous dims at the start");
        assert_eq!(q.next(Advance::Auto), Some(1));
        assert_eq!(q.next(Advance::User), Some(2));
        assert_eq!(q.peek_next(Advance::Auto), None);
        assert_eq!(q.previous(), Some(1));
        q.play(2);
        assert_eq!(q.next(Advance::Auto), None, "the end stops");
        assert_eq!(q.current(), None);
    }

    #[test]
    fn ac_audio_3_repeat_all_wraps_and_repeat_one_repeats_only_by_itself() {
        let mut q = q(3);
        q.set_repeat(Repeat::All);
        q.play(2);
        assert_eq!(q.peek_next(Advance::Auto), Some(0));
        q.play(0);
        assert_eq!(q.peek_previous(), Some(2));
        q.set_repeat(Repeat::One);
        assert_eq!(q.peek_next(Advance::Auto), Some(0), "the track again");
        assert_eq!(q.peek_next(Advance::User), Some(1), "the button moves on");
        assert_eq!(Repeat::Off.cycled(), Repeat::All);
        assert_eq!(Repeat::All.cycled(), Repeat::One);
        assert_eq!(Repeat::One.cycled(), Repeat::Off);
    }

    #[test]
    fn ac_audio_3_shuffle_keeps_the_current_track_and_visits_every_item_once() {
        let mut q = q(20);
        q.play(7);
        q.set_shuffle(true);
        assert_eq!(q.play_order()[0], 7);
        let mut seen = vec![7];
        while let Some(n) = q.next(Advance::Auto) {
            seen.push(n);
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
        assert_ne!(q.play_order(), (0..20).collect::<Vec<_>>().as_slice());
        // off again: list order from the current item
        q.play(3);
        q.set_shuffle(false);
        assert_eq!(q.next(Advance::User), Some(4));
    }

    #[test]
    fn ac_audio_3_added_items_join_a_shuffled_order_after_the_current_one() {
        let mut q = q(5);
        q.play(0);
        q.set_shuffle(true);
        q.add([100, 101, 102]);
        let order = q.play_order();
        assert_eq!(order[0], 0);
        let mut all = order.to_vec();
        all.sort_unstable();
        assert_eq!(all, (0..8).collect::<Vec<_>>());
    }

    #[test]
    fn ac_audio_2_remove_keeps_the_current_track_or_moves_on() {
        let mut q = q(4);
        q.play(2);
        // a row before the current one: the current index shifts, the item stays current
        assert_eq!(q.remove(0), Some((0, false)));
        assert_eq!(q.current_item(), Some(&2));
        // the current one: the next plays
        assert_eq!(q.remove(1), Some((2, true)));
        assert_eq!(q.current_item(), Some(&3));
        // the last one, current, repeat off: nothing current
        assert_eq!(q.remove(1), Some((3, true)));
        assert_eq!(q.current(), None);
        assert_eq!(q.items(), &[1]);
        assert_eq!(q.remove(5), None);
    }

    #[test]
    fn ac_audio_2_move_by_reorders_and_the_current_track_follows() {
        let mut q = q(4);
        q.play(1);
        assert_eq!(q.move_by(1, 1), Some(2));
        assert_eq!(q.items(), &[0, 2, 1, 3]);
        assert_eq!(q.current(), Some(2), "the playing row moved with it");
        assert_eq!(q.next(Advance::User), Some(3), "play order = list order");
        assert_eq!(q.move_by(0, -5), Some(0), "clamped at the top");
        assert_eq!(q.move_by(3, 9), Some(3), "clamped at the bottom");
        q.play(0);
        assert_eq!(q.move_by(3, -2), Some(1));
        assert_eq!(q.items(), &[0, 3, 2, 1]);
        assert_eq!(q.current(), Some(0));
    }

    #[test]
    fn ac_audio_2_play_next_puts_a_row_after_the_current_one() {
        let mut q = q(5);
        q.play(1);
        assert_eq!(q.play_next(4), Some(2));
        assert_eq!(q.items(), &[0, 1, 4, 2, 3]);
        assert_eq!(q.peek_next(Advance::User), Some(2));
        // a row before the current one
        assert_eq!(q.play_next(0), Some(1));
        assert_eq!(q.items(), &[1, 0, 4, 2, 3]);
        assert_eq!(q.current_item(), Some(&1));
        assert_eq!(q.peek_next(Advance::User), Some(1));
        assert_eq!(q.play_next(0), None, "the current one");
        // shuffled: still the very next one
        q.set_shuffle(true);
        let i = q.play_next(4).unwrap();
        assert_eq!(q.items()[i], 3);
        assert_eq!(q.peek_next(Advance::User), Some(i));
    }

    #[test]
    fn ac_audio_11_next_matching_skips_rows_and_wraps_with_repeat_all() {
        let mut q = q(4);
        q.play(1);
        let odd_bad = |v: &usize| *v != 2;
        assert_eq!(q.peek_next_matching(Advance::Auto, odd_bad), Some(3));
        q.set_current(3);
        assert_eq!(
            q.peek_next_matching(Advance::Auto, odd_bad),
            None,
            "end, repeat off"
        );
        q.set_repeat(Repeat::All);
        assert_eq!(q.peek_next_matching(Advance::Auto, odd_bad), Some(0));
        q.set_current(1);
        assert_eq!(
            q.peek_next_matching(Advance::Auto, |v| *v == 1),
            None,
            "only the current one is fine: once around, not itself"
        );
        q.set_repeat(Repeat::One);
        assert_eq!(q.peek_next_matching(Advance::Auto, |_| true), Some(1));
        assert_eq!(q.peek_next_matching(Advance::User, |_| true), Some(2));
    }

    #[test]
    fn ac_audio_3_set_current_keeps_the_shuffled_order() {
        let mut q = q(10);
        q.play(0);
        q.set_shuffle(true);
        let order = q.play_order().to_vec();
        let n = q.peek_next(Advance::User).unwrap();
        q.set_current(n);
        assert_eq!(q.play_order(), order.as_slice());
    }

    #[test]
    fn ac_audio_2_clear_empties_everything() {
        let mut q = q(3);
        q.play(1);
        q.clear();
        assert!(q.is_empty());
        assert_eq!(q.current(), None);
        assert_eq!(q.peek_next(Advance::User), None);
        assert!(!q.has_previous());
    }
}
