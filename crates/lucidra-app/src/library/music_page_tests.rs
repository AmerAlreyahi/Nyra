// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's state (docs/specs/music-views.md): the groups are made off the UI thread
//! (AC-MV-6), only the covers on screen are asked and the rest cancelled (AC-MV-6), the views,
//! sort, size and the open album or artist change as the messages say (AC-MV-1..4).
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use iced::futures::channel::mpsc;
use lucidra_core::music_view::{MusicView, SongCol};
use lucidra_core::settings;
use lucidra_core::zoom::Zoom;
use lucidra_library::catalog::{Catalog, Dir, Item, Song};
use lucidra_library::db::Root;
use lucidra_library::kind::Kind;

use super::*;

/// `albums` albums of `per` songs in one folder (album `a`: "Album a" by "Artist a/4", song `t`
/// "Song a-t"), in the catalog's order.
fn catalog(dir: &Path, albums: usize, per: usize) -> Catalog {
    let n = albums * per;
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: dir.to_path_buf(),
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
            total: n as u32,
            bytes: 0,
        }],
        ..Catalog::default()
    };
    for i in 0..n {
        let (a, t) = (i / per, i % per);
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64 + 1).to_le_bytes());
        cat.items.push(Item {
            id,
            kind: Kind::Audio,
            dir: 0,
            name: OsString::from(format!("{i:06}.mp3")).into_boxed_os_str(),
            size: 10,
            width: 0,
            height: 0,
            date: 1000 + a as i64,
            modified: 1000 + a as i64,
            // (descending: the Time sort is the reverse of the catalog's order)
            duration_ms: (n - i) as u32 * 1000,
            favorite: false,
            file: 0,
        });
        cat.dirs[0].items.push(i as u32);
        cat.songs.push(Song {
            item: i as u32,
            title: Some(format!("Song {a}-{t}").into()),
            artist: Some(format!("Artist {:05}", a / 4).into()),
            album: Some(format!("Album {a:05}").into()),
            disc: 0,
            track: t as u32 + 1,
            ..Song::default()
        });
    }
    cat.audio = n as u32;
    cat
}

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("lucidra-music-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A library that asks into a channel (what `State::start` makes), over `albums` albums.
fn library(dir: &Path, albums: usize, per: usize) -> (Library, mpsc::UnboundedReceiver<Inbox>) {
    let mut l = Library::default();
    let (to, from) = mpsc::unbounded();
    l.to_app = Some(to);
    l.cache = Some(dir.join("cache"));
    l.show(catalog(dir, albums, per));
    (l, from)
}

/// Takes the groups the worker sends and hands them to the library, as `update` does.
fn groups_arrive(l: &mut Library, from: &mut mpsc::UnboundedReceiver<Inbox>) {
    for _ in 0..20_000_000 {
        match from.try_recv() {
            Ok(Inbox::Music(g, idx)) => return l.music_made(g, idx),
            Ok(_) => {}
            Err(_) => std::thread::yield_now(),
        }
    }
    panic!("the groups did not arrive");
}

fn update(l: &mut Library, s: &mut settings::Library, m: Music) -> Effects {
    l.update(Msg::MusicPage(m), s).1
}

/// AC-MV-6: the groups are made on a worker thread, once per catalog: showing a catalog leaves
/// the UI thread with none, and the worker's answer for an older catalog is dropped.
#[test]
fn ac_mv_6_grouping_runs_off_the_ui_thread_once_per_catalog() {
    let dir = temp("off");
    let (mut l, mut from) = library(&dir, 10, 5);
    assert!(
        l.index.is_none(),
        "not grouped on the thread that showed it"
    );
    let first = l.generation;
    groups_arrive(&mut l, &mut from);
    assert_eq!(l.index.as_ref().unwrap().albums.len(), 10);
    // a newer catalog: the old groups stay until the new ones come; a stale answer is dropped
    l.show(catalog(&dir, 3, 5));
    assert_eq!(
        l.index.as_ref().unwrap().albums.len(),
        10,
        "the old ones stay"
    );
    let stale = std::sync::Arc::new(lucidra_library::albums::MusicIndex::default());
    l.music_made(first, stale);
    assert_eq!(l.index.as_ref().unwrap().albums.len(), 10, "stale: dropped");
    groups_arrive(&mut l, &mut from);
    assert_eq!(l.index.as_ref().unwrap().albums.len(), 3);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-6: 10,000 songs: the covers asked are those of the tiles on screen and a screen around
/// them, never the whole library; scrolled away, the old ones are cancelled.
#[test]
fn ac_mv_6_only_the_covers_on_screen_are_asked_and_the_rest_cancelled() {
    let dir = temp("visible");
    let (mut l, mut from) = library(&dir, 1_000, 10);
    groups_arrive(&mut l, &mut from);
    let (width, h) = (1100.0, 800.0);
    l.covers_scroll = (0.0, h);
    l.want_covers(
        MusicView::Covers,
        Zoom::Medium,
        &[Path::new("/elsewhere.mp3")],
        width,
        h,
    );
    let at_top: std::collections::HashSet<_> = l.pending.keys().copied().collect();
    assert!(!at_top.is_empty());
    assert!(
        at_top.len() < 120,
        "{} covers asked of 1,000 albums",
        at_top.len()
    );
    // far down: the shelves are off screen, other tiles are asked, the top's are cancelled
    let plan = l.plan(width, Zoom::Medium, true);
    l.covers_scroll = (plan.grid_top() + 40.0 * plan.geo.pitch(), h);
    l.want_covers(
        MusicView::Covers,
        Zoom::Medium,
        &[Path::new("/elsewhere.mp3")],
        width,
        h,
    );
    let there: std::collections::HashSet<_> = l.pending.keys().copied().collect();
    assert!(there.len() < 120);
    assert!(
        there.is_disjoint(&at_top),
        "the covers of the top are no longer asked"
    );
    // Songs asks none of these
    l.want_covers(
        MusicView::Songs,
        Zoom::Medium,
        &[Path::new("/elsewhere.mp3")],
        width,
        h,
    );
    assert_eq!(l.pending.len(), there.len());
    l.cancel_all();
    let _ = std::fs::remove_dir_all(&dir);
}

/// Bug (screenshots, 2026-12-16): the Recently played shelf's songs that are in the library are
/// asked at the tile's size, like the albums' covers (the shelf drew the player's 40 px row picture
/// stretched to a tile: blurry); a song outside the library asks nothing.
#[test]
fn bug_recently_played_covers_are_asked_at_the_tile_size() {
    let dir = temp("recent");
    let (mut l, mut from) = library(&dir, 40, 4);
    groups_arrive(&mut l, &mut from);
    let (width, h) = (1100.0, 800.0);
    l.covers_scroll = (0.0, h);
    let played = dir.join("000077.mp3");
    let elsewhere = Path::new("/elsewhere/song.mp3");
    l.want_covers(
        MusicView::Covers,
        Zoom::Medium,
        &[played.as_path(), elsewhere],
        width,
        h,
    );
    let id = l.catalog.as_ref().unwrap().items[77].id;
    let tile = l.plan(width, Zoom::Medium, true).geo.tile;
    let px = lucidra_media::image::thumb::tier_for(tile * l.scale);
    assert_eq!(
        l.pending.get(&id).map(|p| p.1),
        Some(px),
        "the played song's cover is asked at the tile's size"
    );
    l.cancel_all();
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-4: the Artists view asks the covers of the artists on screen only.
#[test]
fn ac_mv_4_artists_ask_only_the_covers_on_screen() {
    let dir = temp("artists");
    let (mut l, mut from) = library(&dir, 2_000, 4);
    groups_arrive(&mut l, &mut from);
    l.covers_scroll = (0.0, 800.0);
    l.want_covers(MusicView::Artists, Zoom::Medium, &[], 1100.0, 800.0);
    let n = l.pending.len();
    assert!(n > 0 && n < 120, "{n} covers asked of 500 artists");
    l.cancel_all();
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-1: the pill's choice is the setting; opening something and switching closes it.
#[test]
fn ac_mv_1_a_view_is_remembered_and_closes_what_is_open() {
    let dir = temp("view");
    let (mut l, _from) = library(&dir, 4, 3);
    let mut s = settings::Library::default();
    assert_eq!(
        s.music_view,
        MusicView::Covers,
        "the default of a new install"
    );
    l.index = Some(std::sync::Arc::new(
        lucidra_library::albums::MusicIndex::of(l.catalog.as_ref().unwrap()),
    ));
    let fx = update(&mut l, &mut s, Music::Open(Detail::Album(1)));
    assert_eq!(l.detail, Some(Detail::Album(1)));
    assert!(!fx.save);
    let fx = update(&mut l, &mut s, Music::View(MusicView::Artists));
    assert_eq!((s.music_view, l.detail), (MusicView::Artists, None));
    assert!(fx.save, "remembered");
    let fx = update(&mut l, &mut s, Music::View(MusicView::Artists));
    assert!(!fx.save, "nothing changed: nothing saved");
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-2: an album opens, plays from a song of it (the badge: from the first), and closes; an
/// album that is gone (a smaller catalog) closes.
#[test]
fn ac_mv_2_an_album_opens_plays_and_closes() {
    let dir = temp("album");
    let (mut l, mut from) = library(&dir, 4, 3);
    groups_arrive(&mut l, &mut from);
    let mut s = settings::Library::default();
    let _ = update(&mut l, &mut s, Music::Open(Detail::Album(2)));
    assert_eq!(l.detail, Some(Detail::Album(2)));
    let from_second = update(&mut l, &mut s, Music::PlayFrom(Detail::Album(2), 1));
    let Some(Open::Music(paths)) = from_second.open else {
        panic!("nothing to play")
    };
    assert_eq!(paths.len(), 2, "the album's second and third songs");
    let cat = l.catalog.clone().unwrap();
    let album = l.index.clone().unwrap().albums[2].songs.clone();
    assert_eq!(
        paths[0],
        cat.path(cat.songs[album[1] as usize].item).unwrap()
    );
    let _ = update(&mut l, &mut s, Music::Close);
    assert_eq!(l.detail, None);
    // an album number the groups do not have opens nothing
    let _ = update(&mut l, &mut s, Music::Open(Detail::Album(99)));
    assert_eq!(l.detail, None);
    // an open album that a smaller catalog no longer has closes
    let _ = update(&mut l, &mut s, Music::Open(Detail::Album(3)));
    l.show(catalog(&dir, 2, 3));
    groups_arrive(&mut l, &mut from);
    assert_eq!(l.detail, None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-4: an artist's songs are its own (an album it shares with others lists only its songs),
/// album by album.
#[test]
fn ac_mv_4_an_artist_lists_its_albums_songs() {
    let dir = temp("artist");
    let (mut l, mut from) = library(&dir, 8, 2);
    groups_arrive(&mut l, &mut from);
    let m = l.index.clone().unwrap();
    // 8 albums over artists of 4 albums each: two artists
    assert_eq!(m.artists.len(), 2);
    let list = l.detail_list(Detail::Artist(1)).unwrap();
    assert_eq!(list.len(), 8, "4 albums of 2 songs");
    let cat = l.catalog.clone().unwrap();
    assert!(
        list.iter()
            .all(|&(_, s)| cat.songs[s as usize].artist.as_deref() == Some("Artist 00001"))
    );
    assert!(list.windows(2).all(|w| w[0].0 <= w[1].0), "album by album");
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-3: a header click sorts, the same again reverses, the sort is remembered; a click on a
/// song plays from it in the sorted order.
#[test]
fn ac_mv_3_sorted_songs_play_in_the_sorted_order() {
    let dir = temp("sort");
    let (mut l, mut from) = library(&dir, 3, 4);
    groups_arrive(&mut l, &mut from);
    let mut s = settings::Library::default();
    let n = l.catalog.as_ref().unwrap().songs.len();
    // the library's own order until a column is chosen
    assert_eq!(l.song_at(s.songs_sort, 5), Some(5));
    let fx = update(&mut l, &mut s, Music::Sort(SongCol::Time));
    assert!(fx.save);
    assert_eq!(
        (s.songs_sort.col, s.songs_sort.desc),
        (Some(SongCol::Time), false)
    );
    // shortest first: the catalog's last song (durations fall along it)
    assert_eq!(l.song_at(s.songs_sort, 0), Some(n - 1));
    let _ = update(&mut l, &mut s, Music::Sort(SongCol::Time));
    assert!(s.songs_sort.desc);
    assert_eq!(
        l.song_at(s.songs_sort, 0),
        Some(0),
        "reversed: the longest first"
    );
    assert_eq!(l.song_at(s.songs_sort, n), None);
    // playing the list's third row plays the sorted order from there
    let cat = l.catalog.clone().unwrap();
    let id = cat.items[cat.songs[2].item as usize].id;
    let (_, fx) = l.update(Msg::PlaySong(2, id), &mut s);
    let Some(Open::Music(paths)) = fx.open else {
        panic!("nothing to play")
    };
    assert_eq!(paths.len(), n - 2);
    assert_eq!(paths[0], cat.path(cat.songs[2].item).unwrap());
    assert_eq!(paths[1], cat.path(cat.songs[3].item).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-2: Ctrl + wheel and the slider step the Timeline's four tile levels, remembered, never the
/// overview levels.
#[test]
fn ac_mv_2_the_size_steps_the_four_tile_levels() {
    use lucidra_kit::zoom_input::Zoomed;
    let dir = temp("size");
    let (mut l, _from) = library(&dir, 2, 2);
    let mut s = settings::Library::default();
    let wheel = |steps| {
        Music::Wheel(Zoomed {
            steps,
            at: iced::Point::ORIGIN,
            area: iced::Size::new(900.0, 700.0),
        })
    };
    assert_eq!(s.cover_size, Zoom::Medium);
    assert!(update(&mut l, &mut s, wheel(1)).save);
    assert_eq!(s.cover_size, Zoom::Large);
    assert!(!update(&mut l, &mut s, wheel(3)).save, "the biggest stays");
    let _ = update(&mut l, &mut s, wheel(-9));
    assert_eq!(s.cover_size, Zoom::Tiny, "no month or year level");
    let _ = update(&mut l, &mut s, Music::Size(Zoom::Small));
    assert_eq!(s.cover_size, Zoom::Small);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The filter's answer for the songs of albums 2 and 3 and the first song of album 5.
fn filtered(l: &mut Library) {
    let mut hits: Vec<u32> = (10..20).collect();
    hits.push(25);
    l.music.hits = Some(std::sync::Arc::new(crate::music_filter::Answer {
        hits,
        ..Default::default()
    }));
}

/// AC-MV-2, AC-MV-4 with AC-MF-3: Covers and Artists follow the filter: an album with no shown song
/// disappears, an artist counts only the songs shown, Recently added keeps its order.
#[test]
fn ac_mf_3_covers_and_artists_follow_the_filter() {
    let dir = temp("follow");
    let (mut l, mut from) = library(&dir, 10, 5);
    groups_arrive(&mut l, &mut from);
    assert_eq!(l.visible().albums.len(), 10, "no filter: every album");
    filtered(&mut l);
    let v = l.visible();
    assert_eq!(v.albums, [2, 3, 5]);
    assert_eq!(v.added, [5, 3, 2], "newest first");
    assert_eq!(v.artists, [(0, 10), (1, 1)], "artist 2's albums are gone");
    // the album's page lists the shown songs only
    assert_eq!(l.detail_list(Detail::Album(5)).unwrap().len(), 1);
    assert_eq!(l.detail_list(Detail::Artist(0)).unwrap().len(), 10);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-3 with AC-MF-3: the Songs list is the filter's songs in the chosen order.
#[test]
fn ac_mf_3_the_song_list_is_the_filtered_songs_sorted() {
    let dir = temp("rows");
    let (mut l, mut from) = library(&dir, 10, 5);
    groups_arrive(&mut l, &mut from);
    filtered(&mut l);
    let mut sort = lucidra_core::music_view::SongsSort::default();
    assert_eq!(l.rows(sort).len(), 11);
    assert_eq!(l.rows(sort).song(10), Some(25));
    // by Time, shortest first: durations fall along the catalog, so the last song leads
    sort = sort.click(SongCol::Time);
    assert_eq!(
        (l.rows(sort).song(0), l.rows(sort).song(10)),
        (Some(25), Some(10))
    );
    sort = sort.click(SongCol::Time);
    assert_eq!(l.rows(sort).song(0), Some(10), "reversed");
    assert_eq!(l.rows(sort).song(11), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-MV-6 with AC-MF-3: only the covers of the albums the filter shows are asked.
#[test]
fn ac_mf_3_only_shown_albums_ask_their_covers() {
    let dir = temp("follow-covers");
    let (mut l, mut from) = library(&dir, 10, 5);
    groups_arrive(&mut l, &mut from);
    filtered(&mut l);
    l.covers_scroll = (0.0, 800.0);
    l.want_covers(MusicView::Covers, Zoom::Medium, &[], 1100.0, 800.0);
    assert_eq!(l.pending.len(), 3);
    l.cancel_all();
    let _ = std::fs::remove_dir_all(&dir);
}
