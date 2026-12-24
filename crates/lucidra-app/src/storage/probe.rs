// SPDX-License-Identifier: GPL-3.0-or-later
//! The only place the Storage card reads the disk (guard `ac_act_guard_no_io_in_view`): which
//! volume each root is on, its free and total bytes, and the catalog file's size. Blocking: run
//! it with `jobs::blocking`. A hung network drive hangs this thread, never the window.
use std::path::{Path, PathBuf};

use lucidra_platform::disk::{self, Label, Space};

/// One volume that holds library folders.
#[derive(Debug, Clone, PartialEq)]
pub struct DriveProbe {
    pub key: PathBuf,
    pub label: Label,
    /// `None`: the OS did not say (the drive is gone).
    pub space: Option<Space>,
    /// The roots on it, as indexes into the list the probe was asked about.
    pub roots: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    pub drives: Vec<DriveProbe>,
    /// The catalog file and its write-ahead log; `None` when they cannot be read.
    pub db: Option<u64>,
}

impl Probe {
    /// Capacity of the volumes that hold the library: what the row's bar is measured against.
    pub fn capacity(&self) -> Option<u64> {
        let total: u64 = self
            .drives
            .iter()
            .filter_map(|d| d.space)
            .map(|s| s.total)
            .sum();
        (total > 0).then_some(total)
    }
}

/// Reads the volumes of `roots` and the catalog's size in `data`.
pub fn read(roots: &[PathBuf], data: &Path) -> Probe {
    let mut drives: Vec<DriveProbe> = Vec::new();
    for (i, root) in roots.iter().enumerate() {
        if lucidra_core::remote::is_remote(root) {
            continue;
        }
        let v = disk::volume(root);
        match drives.iter_mut().find(|d| d.key == v.key) {
            Some(d) => d.roots.push(i),
            None => drives.push(DriveProbe {
                key: v.key,
                label: v.label,
                space: disk::space(root),
                roots: vec![i],
            }),
        }
    }
    Probe {
        drives,
        db: db_bytes(data),
    }
}

fn db_bytes(data: &Path) -> Option<u64> {
    let file = data.join(lucidra_library::db::FILE);
    let mut total = std::fs::metadata(&file).ok()?.len();
    for suffix in ["-wal", "-shm"] {
        let mut name = file.clone().into_os_string();
        name.push(suffix);
        total += std::fs::metadata(PathBuf::from(name)).map_or(0, |m| m.len());
    }
    Some(total)
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
