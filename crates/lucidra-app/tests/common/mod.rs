// SPDX-License-Identifier: GPL-3.0-or-later
//! What the motion tests share.
#![allow(dead_code)]

use lucidra_kit::motion;

pub mod act;
pub mod cd;
pub mod floating;
pub mod goldens;
pub mod mock_library;
pub mod music;
pub mod music_filters;

/// Says the GPU renderer draws, motion not reduced.
pub fn gpu() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    motion::set_reduced(false);
}

/// A catalog of `n` photos (one folder, about 5 a day, newest first).
pub fn catalog(n: usize) -> lucidra_library::Catalog {
    use lucidra_library::{Catalog, Dir, Item, Kind, db::Root};
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: std::path::PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: std::ffi::OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    let sizes = [(4000, 3000), (3000, 4000), (1920, 1080), (4000, 4000)];
    for i in 0..n {
        let (width, height) = sizes[i % sizes.len()];
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Image,
            dir: 0,
            name: std::ffi::OsString::from(format!("IMG_{i:06}.jpg")).into_boxed_os_str(),
            size: 3_000_000,
            width,
            height,
            date: 20_400 * 86_400 - i as i64 * 17_000,
            modified: 20_400 * 86_400 - i as i64 * 17_000,
            duration_ms: 0,
            favorite: false,
            file: i as u64,
        });
        cat.dirs[0].items.push(i as u32);
        cat.timeline.push(i as u32);
    }
    cat
}
