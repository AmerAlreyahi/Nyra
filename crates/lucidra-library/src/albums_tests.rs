// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's groupings (docs/specs/music-views.md AC-MV-2, AC-MV-3, AC-MV-4).
use std::ffi::OsString;

use super::*;
use crate::catalog::{Dir, Item, Song};
use crate::kind::Kind;

type Spec<'a> = (&'a str, &'a str, Option<&'a str>, Option<&'a str>, i64, u32);

/// A catalog of songs: (folder, title, artist, album, date, ms), folders by name under one root.
fn catalog(songs: &[Spec]) -> Catalog {
    let mut cat = Catalog::default();
    let mut dirs: Vec<&str> = Vec::new();
    for (i, (dir, title, artist, album, date, ms)) in songs.iter().enumerate() {
        let d = match dirs.iter().position(|d| d == dir) {
            Some(d) => d,
            None => {
                dirs.push(dir);
                cat.dirs.push(Dir {
                    root: 0,
                    parent: None,
                    name: OsString::from(*dir),
                    children: Vec::new(),
                    items: Vec::new(),
                    total: 0,
                    bytes: 0,
                });
                dirs.len() - 1
            }
        };
        let mut id = [0u8; 32];
        id[0] = i as u8 + 1;
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: d as u32,
            name: OsString::from(format!("{i}.flac")).into_boxed_os_str(),
            size: 1,
            width: 0,
            height: 0,
            date: *date,
            modified: *date,
            duration_ms: *ms,
            favorite: false,
            file: 0,
        });
        cat.songs.push(Song {
            item: i as u32,
            title: Some((*title).into()),
            artist: artist.map(Into::into),
            album: album.map(Into::into),
            disc: 0,
            track: i as u32,
            ..Song::default()
        });
    }
    cat
}

/// AC-MV-2: songs sharing an album tag in a folder are one album, named by the tag, its artist the
/// one they share ("various" when they differ), found again by its first song's cover.
#[test]
fn ac_mv_2_albums_group_by_album_tag_and_folder() {
    let cat = catalog(&[
        ("a", "One", Some("X"), Some("Alpha"), 10, 1),
        ("a", "Two", Some("X"), Some("alpha"), 30, 2),
        ("b", "Three", Some("Y"), Some("Alpha"), 20, 3),
        ("c", "Four", Some("X"), Some("Mix"), 5, 4),
        ("c", "Five", Some("Z"), Some("Mix"), 6, 5),
    ]);
    let idx = MusicIndex::of(&cat);
    let names: Vec<&str> = idx.albums.iter().map(|a| &*a.name).collect();
    assert_eq!(
        names,
        ["Alpha", "Alpha", "Mix"],
        "same tag, two folders: two albums"
    );
    let a = &idx.albums[0];
    assert_eq!(
        (a.songs.len(), a.artist.as_deref(), a.added),
        (2, Some("X"), 30)
    );
    let mix = &idx.albums[2];
    assert!(mix.various && mix.artist.is_none());
    assert_eq!(idx.cover(&cat, 0), Some(0));
}

/// AC-MV-2: a song with no album tag is grouped by its folder, named after it.
#[test]
fn ac_mv_2_no_album_tag_groups_by_folder() {
    let cat = catalog(&[
        ("Road Trip", "One", Some("X"), None, 1, 1),
        ("Road Trip", "Two", Some("Y"), None, 2, 1),
        ("Other", "Three", None, None, 3, 1),
    ]);
    let idx = MusicIndex::of(&cat);
    let names: Vec<&str> = idx.albums.iter().map(|a| &*a.name).collect();
    assert_eq!(names, ["Other", "Road Trip"]);
    assert_eq!(idx.albums[1].songs.len(), 2);
}

/// AC-MV-2: Recently added lists the albums newest first.
#[test]
fn ac_mv_2_recently_added_is_newest_first() {
    let cat = catalog(&[
        ("a", "One", Some("X"), Some("Old"), 1, 1),
        ("b", "Two", Some("X"), Some("New"), 9, 1),
        ("c", "Three", Some("X"), Some("Mid"), 5, 1),
    ]);
    let idx = MusicIndex::of(&cat);
    let order: Vec<&str> = idx
        .added
        .iter()
        .map(|&a| &*idx.albums[a as usize].name)
        .collect();
    assert_eq!(order, ["New", "Mid", "Old"]);
}

/// AC-MV-4: an artist has its song count and its albums, the first one gives its picture; songs
/// with no artist come last.
#[test]
fn ac_mv_4_artists_with_counts_and_albums() {
    let cat = catalog(&[
        ("a", "One", Some("Nour"), Some("Zed"), 1, 1),
        ("a", "Two", Some("Nour"), Some("Alpha"), 1, 1),
        ("b", "Three", Some("Amal"), Some("Zed"), 1, 1),
        ("c", "Four", None, Some("Solo"), 1, 1),
    ]);
    let idx = MusicIndex::of(&cat);
    let names: Vec<&str> = idx.artists.iter().map(|a| &*a.name).collect();
    assert_eq!(names, ["Amal", "Nour", ""]);
    let nour = &idx.artists[1];
    assert_eq!(nour.songs, 2);
    assert_eq!(nour.albums.len(), 2);
    assert_eq!(&*idx.albums[nour.albums[0] as usize].name, "Alpha");
}

/// AC-MV-3: the sort orders are permutations of the songs: by title (natural), album, length.
#[test]
fn ac_mv_3_sort_orders() {
    let cat = catalog(&[
        ("a", "Song 10", Some("X"), Some("B"), 1, 300),
        ("a", "Song 2", Some("X"), Some("B"), 1, 100),
        ("b", "Song 1", Some("Y"), Some("A"), 1, 200),
    ]);
    let idx = MusicIndex::of(&cat);
    assert_eq!(idx.order(Order::Title), [2, 1, 0], "natural: 1, 2, 10");
    assert_eq!(
        idx.order(Order::Album),
        [2, 0, 1],
        "A before B, then the album's own order"
    );
    assert_eq!(idx.order(Order::Time), [1, 2, 0]);
}

/// AC-MV-6: no song: nothing to group.
#[test]
fn ac_mv_6_an_empty_catalog_has_no_groups() {
    assert_eq!(MusicIndex::of(&Catalog::default()), MusicIndex::default());
}

/// Owner's library, 2026-12-23: songs with no album tag are one album per folder, and every artist
/// of the folder showed the picture of its first song. An artist's picture is a song of theirs.
#[test]
fn owner_2026_12_23_an_artists_picture_is_their_own() {
    let cat = catalog(&[
        ("a", "One", Some("Amal"), None, 1, 1),
        ("a", "Two", Some("Nour"), None, 1, 1),
        ("b", "Three", Some("Sami"), Some("Zed"), 1, 1),
        ("b", "Four", Some("Rami"), Some("Zed"), 1, 1),
    ]);
    let idx = MusicIndex::of(&cat);
    let untagged = |n: &str| n == "Amal" || n == "Nour";
    for (a, ar) in (idx.artists.iter().enumerate()).filter(|(_, ar)| untagged(&ar.name)) {
        let item = idx.artist_cover(&cat, a as u32).expect("a picture");
        let song = cat.songs.iter().find(|s| s.item == item).expect("a song");
        assert_eq!(song.artist.as_deref(), Some(&*ar.name));
    }
    // in a list: the album's cover where there is an album, else the song's own
    let of = |title: &str| {
        let i = (cat.songs.iter()).position(|s| s.title.as_deref() == Some(title));
        i.expect("the song") as u32
    };
    let album = |song: u32| {
        (idx.albums.iter())
            .position(|a| a.songs.contains(&song))
            .unwrap() as u32
    };
    let two = of("Two");
    let own = cat.songs[two as usize].item;
    assert_eq!(idx.song_cover(&cat, album(two), two), Some(own));
    let four = of("Four");
    assert_eq!(
        idx.song_cover(&cat, album(four), four),
        idx.cover(&cat, album(four))
    );
}
