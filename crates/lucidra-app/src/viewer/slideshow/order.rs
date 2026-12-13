// SPDX-License-Identifier: GPL-3.0-or-later
//! Sequential and shuffled playback order for the Viewer slideshow (AC-SS-3, AC-SS-6).

/// Playback order over `0..len`, anchored at the current photo.
///
/// Sequential mode allocates nothing (`seq == None`); shuffle mode builds a single Fisher–Yates
/// permutation of `0..len` with the starting photo placed at position 0, so every photo is
/// visited once per round and loops back to the start.
#[derive(Debug, Clone, Default)]
pub struct Order {
    len: usize,
    pos: usize,
    seq: Option<Vec<usize>>,
}

impl Order {
    pub fn new(len: usize, start: usize, shuffle: bool, seed: u64) -> Self {
        if len == 0 {
            return Self::default();
        }
        let start = start.min(len - 1);
        if !shuffle || len < 2 {
            return Self {
                len,
                pos: start,
                seq: None,
            };
        }
        let mut seq: Vec<usize> = (0..len).collect();
        seq.swap(0, start);
        let mut rng = xorshift_seed(seed);
        // Fisher–Yates over 1..len keeps `start` at position 0.
        for i in (2..len).rev() {
            rng = xorshift64(rng);
            let j = 1 + (rng as usize % i);
            seq.swap(i, j);
        }
        Self {
            len,
            pos: 0,
            seq: Some(seq),
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_shuffled(&self) -> bool {
        self.seq.is_some()
    }

    pub fn current(&self) -> Option<usize> {
        self.at(self.pos)
    }

    /// Advances one position forward or backward (wrapping around). Returns `None` if fewer than
    /// 2 photos exist (AC-SS-6: 1 photo has nothing to step).
    pub fn step(&mut self, forward: bool) -> Option<usize> {
        if self.len < 2 {
            return None;
        }
        self.pos = match forward {
            true => (self.pos + 1) % self.len,
            false => (self.pos + self.len - 1) % self.len,
        };
        self.at(self.pos)
    }

    /// File index at `offset` steps from the current position (for ±2 preloading).
    /// Returns `None` if fewer than 2 photos exist.
    pub fn peek(&self, offset: isize) -> Option<usize> {
        if self.len < 2 {
            return None;
        }
        let n = self.len as isize;
        let idx = (self.pos as isize + offset).rem_euclid(n) as usize;
        self.at(idx)
    }

    fn at(&self, pos: usize) -> Option<usize> {
        if pos >= self.len {
            return None;
        }
        match &self.seq {
            Some(v) => v.get(pos).copied(),
            None => Some(pos),
        }
    }
}

fn xorshift_seed(seed: u64) -> u64 {
    if seed == 0 {
        0x9e37_79b9_7f4a_7c15
    } else {
        seed
    }
}

fn xorshift64(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
