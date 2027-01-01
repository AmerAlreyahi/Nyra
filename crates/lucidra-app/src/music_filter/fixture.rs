// SPDX-License-Identifier: GPL-3.0-or-later
//! The tests' library: songs in folders, with Arabic tags, a folder with no tags at all, and
//! years in two decades.
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;

use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

/// (folder under the library folder, file, title, artist, album, genre, year; none: no tag)
pub type Spec = (
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
    u16,
);

pub const SONGS: [Spec; 8] = [
    (
        "Nour Khalil/Desert Glass",
        "01.flac",
        Some("Salt Roads"),
        Some("Nour Khalil"),
        Some("Desert Glass"),
        Some("Folk"),
        1994,
    ),
    (
        "Nour Khalil/Desert Glass",
        "02.flac",
        Some("Last Light over Dana"),
        Some("Nour Khalil"),
        Some("Desert Glass"),
        Some("Folk"),
        1994,
    ),
    (
        "Nour Khalil/Rainbow Street",
        "01.mp3",
        Some("Jabal al-Weibdeh"),
        Some("Nour Khalil"),
        Some("Rainbow Street"),
        Some("Folk"),
        1999,
    ),
    (
        "Amman",
        "bus.mp3",
        Some("Night Bus to Irbid"),
        Some("The Amman Session"),
        Some("Night Bus"),
        Some("Jazz"),
        2005,
    ),
    (
        "ليلى حداد/أغاني الصيف",
        "01.flac",
        Some("على الطريق"),
        Some("ليلى حداد"),
        Some("أغاني الصيف"),
        Some("طرب"),
        1987,
    ),
    (
        "ليلى حداد/أغاني الصيف",
        "02.m4a",
        Some("الليل"),
        Some("ليلى حداد"),
        Some("أغاني الصيف"),
        Some("طرب"),
        1987,
    ),
    ("Recordings", "voice-memo.mp3", None, None, None, None, 0),
    ("Recordings", "track.flac", None, None, None, None, 0),
];

/// A catalog of [`SONGS`] under `/music`, in this order (the tests do not depend on the
/// catalog's own song order).
pub fn catalog() -> Catalog {
    many(SONGS.iter().copied())
}

pub fn many(specs: impl Iterator<Item = Spec>) -> Catalog {
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/music"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: Vec::new(),
            items: Vec::new(),
            total: 0,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    let mut made: HashMap<String, u32> = HashMap::new();
    for (i, (folder, file, title, artist, album, genre, year)) in specs.enumerate() {
        let mut at = 0u32;
        let mut path = String::new();
        for part in folder.split('/').filter(|p| !p.is_empty()) {
            path = format!("{path}/{part}");
            at = *made.entry(path.clone()).or_insert_with(|| {
                let d = cat.dirs.len() as u32;
                cat.dirs.push(Dir {
                    root: 0,
                    parent: Some(at),
                    name: OsString::from(part),
                    children: Vec::new(),
                    items: Vec::new(),
                    total: 0,
                    bytes: 0,
                });
                cat.dirs[at as usize].children.push(d);
                d
            });
        }
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: at,
            name: OsString::from(file).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000,
            modified: 1000,
            duration_ms: 1000,
            favorite: false,
            file: 0,
        });
        cat.dirs[at as usize].items.push(i as u32);
        let own = |t: Option<&str>| t.map(Box::<str>::from);
        cat.songs.push(Song {
            item: i as u32,
            title: own(title),
            artist: own(artist),
            album: own(album),
            genre: own(genre),
            year,
            ..Song::default()
        });
    }
    cat
}
