// SPDX-License-Identifier: GPL-3.0-or-later
//! The Storage card's data as a list of places (AC-ACT-6h): v0.2 has one, this PC. v0.3 adds
//! server places to the same list; nothing for them is built yet. No iced, no I/O: figures come
//! from the catalog, the thumbnail cache's own count and the probe's answer.
use std::collections::HashMap;
use std::path::PathBuf;

use lucidra_library::{Catalog, RootState};
use lucidra_platform::disk::{Label, Space};

use super::probe::Probe;

/// What the Storage row and card remember between frames.
#[derive(Debug, Clone, Default)]
pub struct Storage {
    /// The latest probe (volumes and capacity stay for the row's bar).
    pub probe: Option<Probe>,
    /// The probe is from this opening of the card: free space and the database size are known.
    /// Until then the card shows "—" for them, never a spinner.
    pub fresh: bool,
    /// The generation of the probe asked last, and of the one the card asked for.
    pub generation: u64,
    pub fresh_generation: u64,
    /// The roots the volumes were asked about (asked again when they change).
    pub asked: Vec<PathBuf>,
}

impl Storage {
    /// Whether the probe should be asked again for `roots` (the first catalog, or they changed).
    pub fn wants(&self, roots: &[PathBuf]) -> bool {
        self.asked != roots
    }

    /// The row's bar: library bytes over the capacity of the drives that hold it (0 until the
    /// probe has answered).
    pub fn share(&self, library: u64) -> f32 {
        match self.probe.as_ref().and_then(Probe::capacity) {
            Some(cap) => (library as f64 / cap as f64).clamp(0.0, 1.0) as f32,
            None => 0.0,
        }
    }
}

/// A place the library lives. v0.3 adds `PlaceDetail::Server`.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub detail: PlaceDetail,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlaceDetail {
    Local(Local),
}

/// This PC.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    /// Bytes of photos, videos, music.
    pub kinds: [u64; 3],
    pub own: Own,
    pub drives: Vec<Drive>,
    /// Capacity of the online drives holding the library (known once probed).
    pub capacity: Option<u64>,
}

impl Local {
    pub fn library(&self) -> u64 {
        self.kinds.iter().sum()
    }
}

/// Nyra's own data: the thumbnail cache (its own count) and the catalog file (probed).
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub cache: Option<u64>,
    pub db: Option<u64>,
}

/// One drive: its label, the names of the library folders on it, their bytes, its free space.
#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    pub label: Label,
    pub names: Vec<String>,
    pub bytes: u64,
    pub space: Option<Space>,
    /// `Some(photos)` while the drive is disconnected: how many items cannot be opened.
    pub offline: Option<u64>,
}

/// The places for `catalog`: grouped by the probe's volumes (one drive per volume).
pub fn places(
    catalog: &Catalog,
    states: &HashMap<i64, RootState>,
    storage: &Storage,
    cache: Option<u64>,
) -> Vec<Place> {
    let fresh = storage.fresh;
    let probe = storage.probe.as_ref();
    let name = |i: usize| -> String {
        catalog.roots[i].path.file_name().map_or_else(
            || catalog.roots[i].path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        )
    };
    let mut drives = Vec::new();
    for d in probe.map_or(&[][..], |p| &p.drives[..]) {
        let roots: Vec<usize> = d
            .roots
            .iter()
            .copied()
            .filter(|&i| i < catalog.roots.len())
            .collect();
        if roots.is_empty() {
            continue;
        }
        let offline = roots
            .iter()
            .all(|&i| states.get(&catalog.roots[i].id) == Some(&RootState::Offline));
        drives.push(Drive {
            label: d.label.clone(),
            names: roots.iter().map(|&i| name(i)).collect(),
            bytes: roots
                .iter()
                .map(|&i| catalog.sizes.by_root.get(i).copied().unwrap_or(0))
                .sum(),
            space: d.space.filter(|_| fresh && !offline),
            offline: offline.then(|| {
                roots
                    .iter()
                    .map(|&i| u64::from(catalog.dirs[catalog.root_dirs[i] as usize].total))
                    .sum()
            }),
        });
    }
    vec![Place {
        detail: PlaceDetail::Local(Local {
            kinds: catalog.sizes.by_kind,
            own: Own {
                cache,
                db: probe.and_then(|p| p.db).filter(|_| fresh),
            },
            drives,
            capacity: probe.and_then(Probe::capacity),
        }),
    }]
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
