// SPDX-License-Identifier: GPL-3.0-or-later
use std::ffi::OsString;

use lucidra_library::catalog::{Dir, Item};
use lucidra_library::db::Root;

use super::*;

fn item(n: u8, kind: Kind, dir: u32, name: &str, height: u32, ms: u32) -> Item {
    Item {
        id: [n; 32],
        kind,
        dir,
        name: std::ffi::OsStr::new(name).into(),
        size: 1,
        width: height * 16 / 9,
        height,
        date: 100 - i64::from(n),
        modified: 0,
        duration_ms: ms,
        favorite: false,
        file: 0,
    }
}

/// /films: Ep1 (0), cover.jpg (1), Ep2 (2), Ep3 (3); /films/more: Other (4). Newest first.
fn catalog() -> Catalog {
    let dir = |parent, name: &str, children, items, total| Dir {
        root: 0,
        parent,
        name: OsString::from(name),
        children,
        items,
        total,
        bytes: 0,
    };
    Catalog {
        playlists: vec![],
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/films"),
            added_at: 0,
            last_scan_at: None,
        }],
        root_dirs: vec![0],
        dirs: vec![
            dir(None, "", vec![1], vec![0, 1, 2, 3], 5),
            dir(Some(0), "more", vec![], vec![4], 1),
        ],
        items: vec![
            item(0, Kind::Video, 0, "Ep1.mkv", 1080, 7_468_000),
            item(1, Kind::Image, 0, "cover.jpg", 0, 0),
            item(2, Kind::Video, 0, "Ep2.mkv", 2160, 0),
            item(3, Kind::Video, 0, "Ep3.mkv", 0, 60_000),
            item(4, Kind::Video, 1, "Other.mkv", 720, 1000),
        ],
        timeline: vec![0, 1, 2, 3, 4],
        images: 1,
        videos: 4,
        audio: 0,
        songs: vec![],
        item_ids: Default::default(),
        sizes: Default::default(),
        ..Catalog::default()
    }
}

/// AC-NV-1: the list is the playing film's folder, videos only, in the folder's order.
#[test]
fn ac_nv_1_the_list_is_the_films_folder_in_the_library_order() {
    let l = Playlist::of(&catalog(), Path::new("/films/Ep2.mkv"));
    let names: Vec<_> = l
        .entries
        .iter()
        .map(|e| e.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        ["Ep1.mkv", "Ep2.mkv", "Ep3.mkv"],
        "no photo, no other folder"
    );
    assert_eq!(l.at, Some(1));
    assert_eq!(l.previous().unwrap().path, Path::new("/films/Ep1.mkv"));
    assert_eq!(l.next().unwrap().path, Path::new("/films/Ep3.mkv"));
    assert_eq!(l.entries[0].length, Some(7468.0));
    assert_eq!(
        l.entries[1].length, None,
        "a length the library does not know is none"
    );
}

/// AC-NV-1: previous is nothing at the first film and next at the last (no repeat).
#[test]
fn ac_nv_1_the_ends_have_no_neighbour() {
    let cat = catalog();
    let first = Playlist::of(&cat, Path::new("/films/Ep1.mkv"));
    assert!(first.previous().is_none() && first.next().is_some());
    let last = Playlist::of(&cat, Path::new("/films/Ep3.mkv"));
    assert!(last.next().is_none() && last.previous().is_some());
    assert_eq!(last.step(true), None);
    assert_eq!(last.step(false), last.previous());
    let alone = Playlist::of(&cat, Path::new("/films/more/Other.mkv"));
    assert!(alone.previous().is_none() && alone.next().is_none());
}

/// AC-NV-1: a film the library does not hold plays alone.
#[test]
fn ac_nv_1_a_film_outside_the_library_has_no_list() {
    let l = Playlist::of(&catalog(), Path::new("/elsewhere/x.mkv"));
    assert!(l.is_empty() && l.next().is_none() && l.previous().is_none());
    assert_eq!(Playlist::default().next(), None);
}

/// AC-NV-4: the quality reads as the picture's height.
#[test]
fn ac_nv_4_quality_is_the_pictures_height() {
    assert_eq!(quality(1080).as_deref(), Some("1080p"));
    assert_eq!(quality(720).as_deref(), Some("720p"));
    assert_eq!(quality(2160).as_deref(), Some("4K"));
    assert_eq!(quality(0), None);
}
