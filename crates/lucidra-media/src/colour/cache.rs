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
/// One slot: the key, the profile's bytes, the transform (`None`: unusable).
type Slot = (Key, Arc<[u8]>, Option<Arc<Converter>>);

/// The LRU itself (the process has one, [`global`]; tests make their own).
pub struct Cache {
    /// Most recently used first: the key, the profile's bytes (a hit must match them, so a hash
    /// collision cannot hand one profile another's transform) and the transform.
    slots: Vec<Slot>,
    /// How many transforms were built (tests: a folder builds one).
    pub builds: usize,
    hash: fn(&[u8]) -> Key,
}

impl Default for Cache {
    fn default() -> Self {
        Cache::with_hash(key)
    }
}

impl Cache {
    /// A cache with its own hash (tests force collisions).
    pub fn with_hash(hash: fn(&[u8]) -> Key) -> Cache {
        Cache {
            slots: Vec::new(),
            builds: 0,
            hash,
        }
    }

    /// The converter for `icc`, built on the first ask; `None` when the profile is unusable or is sRGB.
    pub fn get(&mut self, icc: &[u8]) -> Option<Arc<Converter>> {
        let key = (self.hash)(icc);
        if let Some(at) = self.slots.iter().position(|s| s.0 == key && *s.1 == *icc) {
            self.slots[..=at].rotate_right(1);
        } else {
            self.builds += 1;
            let built = profile::parse(icc)
                .and_then(|p| Converter::new(&p))
                .map(Arc::new);
            self.slots.insert(0, (key, icc.into(), built));
            self.slots.truncate(SLOTS);
        }
        self.slots[0].2.clone()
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
    static CACHE: Mutex<Option<Cache>> = Mutex::new(None);
    CACHE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert_with(Cache::default)
        .get(icc)
}
