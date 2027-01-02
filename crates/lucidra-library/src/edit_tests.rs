// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::catalog::{Dir, Item, Song};
use crate::db::Root;
use std::ffi::OsString;
use std::path::PathBuf;

fn item(n: u8, kind: Kind, dir: u32, name: &str, size: u64) -> Item {
    Item {
        id: [n; 32],
        kind,
        dir,
        name: OsStr::new(name).into(),
        size,
        width: 3,
        height: 2,
        date: 100 - i64::from(n),
        modified: 100 - i64::from(n),
        duration_ms: 0,
        favorite: false,
        file: 0,
    }
}

/// /pics: a.jpg (0), clip.mp4 (1), song.mp3 (2); /pics/trip: b.jpg (3), c.jpg (4).
fn tree() -> Catalog {
    let dirs = vec![
        Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: vec![1],
            items: vec![0, 1, 2],
            total: 5,
            bytes: 60,
        },
        Dir {
            root: 0,
            parent: Some(0),
            name: "trip".into(),
            children: vec![],
            items: vec![3, 4],
            total: 2,
            bytes: 90,
        },
    ];
    Catalog {
        by_name: Default::default(),
        held: vec![],
        playlists: vec![],
        roots: vec![Root {
            id: 7,
            path: PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: None,
        }],
        both: vec![],
        films: vec![],
        film_folders: vec![],
        root_dirs: vec![0],
        dirs,
        items: vec![
            item(0, Kind::Image, 0, "a.jpg", 10),
            item(1, Kind::Video, 0, "clip.mp4", 20),
            item(2, Kind::Audio, 0, "song.mp3", 30),
            item(3, Kind::Image, 1, "b.jpg", 40),
            item(4, Kind::Image, 1, "c.jpg", 50),
        ],
        timeline: vec![0, 1, 3, 4],
        images: 3,
        videos: 1,
        audio: 1,
        songs: vec![Song {
            item: 2,
            ..Song::default()
        }],
        item_ids: Default::default(),
        sizes: crate::catalog::Sizes {
            by_kind: [140, 20, 30],
            by_root: vec![190],
        },
    }
}

#[test]
fn ac_tr_1_find_walks_the_folder_tree_to_the_item() {
    let c = tree();
    assert_eq!(c.find(Path::new("/pics/a.jpg")), Some(0));
    assert_eq!(c.find(Path::new("/pics/trip/c.jpg")), Some(4));
    assert_eq!(c.find(Path::new("/pics/trip/nope.jpg")), None);
    assert_eq!(c.find(Path::new("/pics/other/c.jpg")), None);
    assert_eq!(c.find(Path::new("/elsewhere/a.jpg")), None);
    assert_eq!(c.root_of(Path::new("/pics/trip/c.jpg")), Some(0));
    assert_eq!(c.root_of(Path::new("/elsewhere/a.jpg")), None);
}

#[test]
fn ac_tr_1_the_deepest_root_owns_a_path_when_roots_nest() {
    let mut c = tree();
    c.roots.push(Root {
        id: 8,
        path: PathBuf::from("/pics/trip"),
        added_at: 0,
        last_scan_at: None,
    });
    assert_eq!(c.root_of(Path::new("/pics/trip/c.jpg")), Some(1));
}

#[test]
fn ac_tr_1_without_drops_the_item_and_every_index_follows() {
    let c = tree().without(1).unwrap();
    assert_eq!(c.items.len(), 4);
    assert_eq!((c.images, c.videos, c.audio), (3, 0, 1));
    assert_eq!(c.timeline, vec![0, 2, 3]);
    assert_eq!(c.dirs[0].items, vec![0, 1]);
    assert_eq!(c.dirs[1].items, vec![2, 3]);
    assert_eq!((c.dirs[0].total, c.dirs[0].bytes), (4, 40));
    assert_eq!(c.songs[0].item, 1);
    // the names still lead to the right items
    assert_eq!(c.find(Path::new("/pics/trip/c.jpg")), Some(3));
    assert_eq!(c.find(Path::new("/pics/clip.mp4")), None);
    assert_eq!(&*c.items[1].name, "song.mp3");
}

#[test]
fn ac_tr_1_without_counts_down_every_folder_above_a_nested_item() {
    let mut base = tree();
    base.dirs[0].total = 5;
    let c = base.without(4).unwrap();
    assert_eq!((c.dirs[1].total, c.dirs[1].bytes), (1, 40));
    assert_eq!(c.dirs[0].total, 4);
    assert_eq!(c.images, 2);
}

#[test]
fn ac_tr_1_without_a_song_drops_its_row() {
    let c = tree().without(2).unwrap();
    assert!(c.songs.is_empty());
    assert_eq!(c.audio, 0);
}

#[test]
fn ac_tr_1_without_an_item_that_is_not_there_is_none() {
    assert!(tree().without(9).is_none());
}

#[test]
fn ac_tr_3_renamed_is_the_same_item_under_a_new_name() {
    let base = tree();
    let c = base.renamed(3, OsStr::new("نزهة 📷.jpg")).unwrap();
    assert_eq!(c.find(Path::new("/pics/trip/نزهة 📷.jpg")), Some(3));
    assert_eq!(c.find(Path::new("/pics/trip/b.jpg")), None);
    assert_eq!(c.items[3].id, base.items[3].id);
    assert!(base.renamed(9, OsStr::new("x")).is_none());
}

/// AC-SEL-5: a batch of trashes is ONE copy of the catalog, and it ends where the same
/// removals one by one would.
#[test]
fn ac_sel_5_without_many_is_one_pass_and_equals_removing_one_by_one() {
    let base = tree();
    let many = base.without_many(&[4, 1, 1, 9]).unwrap();
    let one_by_one = base.without(4).unwrap().without(1).unwrap();
    assert_eq!(many, one_by_one);
    assert_eq!(many.items.len(), 3);
    assert_eq!((many.dirs[0].total, many.dirs[1].total), (3, 1));
    assert_eq!(many.timeline, vec![0, 2]);
    assert!(base.without_many(&[9]).is_none());
    assert!(base.without_many(&[]).is_none());
}

/// AC-SEL-5: Favorite on a selection is one copy too.
#[test]
fn ac_sel_5_favored_many_marks_each_in_one_copy() {
    let c = tree().favored_many(&[0, 3, 99], true).unwrap();
    let marked: Vec<bool> = c.items.iter().map(|i| i.favorite).collect();
    assert_eq!(marked, [true, false, false, true, false]);
    assert!(tree().favored_many(&[99], true).is_none());
}
