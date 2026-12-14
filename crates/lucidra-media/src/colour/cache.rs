// SPDX-License-Identifier: GPL-3.0-or-later
//! Transforms by profile hash: a folder of iPhone photos shares one Display P3 profile and builds
//! one transform (AC-CM-2). A few slots, least recently used out; an unusable profile is remembered
//! too (as `None`), so a hostile or unsupported one is parsed once, not once per image.
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, PoisonError};

use super::{profile, transform::Converter};

/// Distinct profiles kept (a library mixes a few cameras and a phone).
pub const SLOTS: usize = 8;

type Key = (u64, usize);

/// The LRU itself (the process has one, [`global`]; tests make their own).
#[derive(Default)]
pub struct Cache {
    /// Most recently used first.
    slots: Vec<(Key, Option<Arc<Converter>>)>,
    /// How many transforms were built (tests: a folder builds one).
    pub builds: usize,
}

impl Cache {
    /// The converter for `icc`, built on the first ask; `None` when the profile is unusable or is sRGB.
    pub fn get(&mut self, icc: &[u8]) -> Option<Arc<Converter>> {
        let key = key(icc);
        if let Some(at) = self.slots.iter().position(|s| s.0 == key) {
            self.slots[..=at].rotate_right(1);
        } else {
            self.builds += 1;
            let built = profile::parse(icc)
                .and_then(|p| Converter::new(&p))
                .map(Arc::new);
            self.slots.insert(0, (key, built));
            self.slots.truncate(SLOTS);
        }
        self.slots[0].1.clone()
    }
}

fn key(icc: &[u8]) -> Key {
    let mut h = DefaultHasher::new();
    icc.hash(&mut h);
    (h.finish(), icc.len())
}

/// The process-wide cache. The lock is held while a transform builds (milliseconds, once per
/// profile), so concurrent workers wait for one build instead of making N.
pub fn global(icc: &[u8]) -> Option<Arc<Converter>> {
    static CACHE: Mutex<Cache> = Mutex::new(Cache {
        slots: Vec::new(),
        builds: 0,
    });
    CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(icc)
}
