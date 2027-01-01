// SPDX-License-Identifier: GPL-3.0-or-later
//! A music library for the Music page's tests (docs/specs/music-views.md): albums of songs with
//! tags, built in memory in the order the catalog loads them (artist, album, track), and the
//! covers the library would have made for them.
#![allow(dead_code)]
use std::ffi::OsString;
use std::path::PathBuf;

use lucidra_app::app::State;
use lucidra_app::library::Thumb;
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

use super::goldens::{self, TODAY};

/// (album, artist): the first albums of the goldens. An empty artist is no tag; `Various` makes
/// a compilation (each song its own artist).
const ALBUMS: [(&str, &str); 14] = [
    ("Desert Glass", "Nour Khalil"),
    ("Rainbow Street", "Nour Khalil"),
    ("Night Bus to Irbid", "The Amman Session"),
    ("Rum Sessions (Live)", "Rum Echo"),
    ("أغاني الصيف", "ليلى حداد"),
    ("Tides", "Saltwater Choir"),
    ("Velvet", "Velvet Medina"),
    ("Low Tide Letters", "Glass Harbour"),
    ("Coastlines", "Glass Harbour"),
    ("Late Trains and Other Long Journeys Home", "Platform Nine"),
    ("Summer Mix", "Various"),
    ("Untitled demos", ""),
    ("Dana at Dawn", "Nour Khalil"),
    ("ليالي عمّان", "فرقة المدينة"),
];

/// `albums` albums of `per` songs each: the first ones as above, the rest "Album n" by
/// "Artist n/3". Album `i` was added `i` days before today (newest first).
pub fn catalog(albums: usize, per: usize) -> Catalog {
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
            total: (albums * per) as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    let mut songs: Vec<(String, String, u32, Song, Item)> = Vec::new();
    for a in 0..albums {
        let (album, artist) = match ALBUMS.get(a) {
            Some((al, ar)) => (al.to_string(), ar.to_string()),
            None => (format!("Album {a}"), format!("Artist {}", a / 3)),
        };
        for t in 0..per {
            let n = a * per + t;
            let mut id = [0u8; 32];
            id[..8].copy_from_slice(&(n as u64 + 1).to_le_bytes());
            let item = Item {
                id,
                kind: Kind::Audio,
                dir: 0,
                name: OsString::from(format!("{n:06}.flac")).into_boxed_os_str(),
                size: 10,
                width: 0,
                height: 0,
                date: TODAY * 86_400 - a as i64 * 86_400,
                modified: TODAY * 86_400 - a as i64 * 86_400,
                duration_ms: 150_000 + (n as u32 * 7919) % 200_000,
                favorite: n % 5 == 1,
                file: 0,
            };
            let artist_of_song = match artist.as_str() {
                "Various" => format!("Guest {t}"),
                s => s.to_string(),
            };
            let song = Song {
                item: n as u32,
                title: Some(format!("Song {a}-{t}").into()),
                artist: (!artist_of_song.is_empty()).then(|| artist_of_song.clone().into()),
                album: Some(album.clone().into()),
                disc: 0,
                track: t as u32 + 1,
                ..Song::default()
            };
            songs.push((artist_of_song, album.clone(), t as u32, song, item));
        }
    }
    // (the catalog's songs: by artist, album, track; its items stay as they were made)
    songs.sort_by(|a, b| (&a.0, &a.1, a.2).cmp(&(&b.0, &b.1, b.2)));
    let mut items: Vec<Option<Item>> = Vec::new();
    items.resize_with(albums * per, || None);
    for (_, _, _, song, item) in songs {
        items[song.item as usize] = Some(item);
        cat.songs.push(song);
    }
    for (i, item) in items.into_iter().flatten().enumerate() {
        cat.items.push(item);
        cat.dirs[0].items.push(i as u32);
    }
    cat.audio = cat.items.len() as u32;
    cat
}

/// Shows `catalog(albums, per)` with a cover for each album whose number `has` says so (the
/// mock pictures the grid's thumbnails use), the played-song list as it is.
pub fn show(s: &mut State, albums: usize, per: usize, has: impl Fn(usize) -> bool) {
    s.library.show(catalog(albums, per));
    s.library.today = TODAY;
    let cat = s.library.catalog.clone().unwrap();
    let m = s
        .library
        .index
        .clone()
        .expect("the groups are made at once without a thread");
    for (a, _) in m.albums.iter().enumerate() {
        let Some(item) = m.cover(&cat, a as u32) else {
            continue;
        };
        let id = cat.items[item as usize].id;
        let thumb = match has(a) {
            true => goldens::thumb(a as u64 * 5 + 1, 1.0),
            false => Thumb::None,
        };
        s.library.thumbs.insert(id, thumb, 1000);
    }
}
