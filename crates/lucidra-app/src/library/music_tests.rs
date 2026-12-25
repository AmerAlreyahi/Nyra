use std::sync::Arc;

use lucidra_core::settings;

use super::*;
use crate::music_filter::{Field, Msg as Filter, fixture, run};

fn library() -> Library {
    let mut l = Library::default();
    l.show(fixture::catalog());
    l
}

/// Delivers the worker's answer to the last question.
fn answer(l: &mut Library) {
    let cat = l.catalog.clone().unwrap();
    let a = Arc::new(run(&l.music.filter, &cat, None));
    let n = l.music.asked();
    let mut set = settings::Library::default();
    let _ = l.update(Msg::Music(Filter::Done(n, Some(a))), &mut set);
}

fn send(l: &mut Library, m: Filter) {
    let mut set = settings::Library::default();
    let _ = l.update(Msg::Music(m), &mut set);
}

/// AC-MF-3: the filter is the library's, not a view's: switching the Music page's view keeps it,
/// and every view reads the same list through `music_shown`.
#[test]
fn ac_mf_3_the_filter_survives_switching_views() {
    let mut l = library();
    assert_eq!(l.music_shown().len(), 8);
    send(&mut l, Filter::Toggle(Field::Artist, "ليلى حداد".into()));
    answer(&mut l);
    assert_eq!(l.music_shown().len(), 2);
    let mut set = settings::Library::default();
    for v in [
        lucidra_core::music_view::MusicView::Artists,
        lucidra_core::music_view::MusicView::Covers,
        lucidra_core::music_view::MusicView::Songs,
    ] {
        let _ = l.update(Msg::MusicPage(Music::View(v)), &mut set);
    }
    assert_eq!(l.music_shown().len(), 2);
    assert_eq!(
        (l.music_shown().song(0), l.music_shown().song(1)),
        (Some(4), Some(5))
    );
}

/// AC-MF-3: a new run starts unfiltered (nothing is saved: the state is not in the settings).
#[test]
fn ac_mf_3_a_new_library_shows_everything() {
    assert_eq!(library().music_shown().len(), 8);
    assert!(Library::default().music.filter.is_empty());
}

/// A click on a filtered row plays the filter's songs from it, not the whole library.
#[test]
fn ac_mf_3_a_click_in_a_filtered_list_queues_the_filtered_songs() {
    let mut l = library();
    send(&mut l, Filter::Toggle(Field::Format, "flac".into()));
    answer(&mut l);
    let cat = l.catalog.clone().unwrap();
    let id = cat.items[4].id;
    let mut set = settings::Library::default();
    let (_, fx) = l.update(Msg::PlaySong(4, id), &mut set);
    let Some(Open::Music(paths)) = fx.open else {
        panic!("{:?}", fx.open)
    };
    // (flac: songs 0, 1, 4, 7; from 4: 4 and 7)
    assert_eq!(paths, [cat.path(4).unwrap(), cat.path(7).unwrap()]);
}

/// AC-MF-3: the list a view reads is the filter's answer.
#[test]
fn ac_mf_3_every_view_reads_the_filtered_list() {
    let mut l = library();
    send(&mut l, Filter::Toggle(Field::Genre, "Jazz".into()));
    answer(&mut l);
    let s = l.music_shown();
    assert_eq!((s.len(), s.song(0)), (1, Some(3)));
}

/// AC-SUB-6: a playlist opens in the Songs view in its own order, and plays in it; with another filter only
/// the songs of both; a column's order when one is pressed.
#[test]
fn ac_sub_6_a_playlist_shows_and_plays_in_its_own_order() {
    use lucidra_core::music_view::{MusicView, SongCol, SongsSort};
    let mut cat = fixture::catalog();
    let list = |name: &str, songs: &[u32]| lucidra_library::catalog::Playlist {
        name: name.into(),
        songs: songs.to_vec(),
    };
    cat.playlists = vec![
        list("Drive", &[5, 0, 3]),
        list("drive", &[0, 7]),
        list("Calm", &[6]),
    ];
    let mut l = Library::default();
    l.show(cat);
    let mut set = settings::Library {
        songs_sort: SongsSort::default().click(SongCol::Title),
        ..settings::Library::default()
    };
    let (_, fx) = l.update(
        Msg::Music(Filter::Toggle(Field::Playlist, "Drive".into())),
        &mut set,
    );
    assert_eq!(
        (set.music_view, set.songs_sort),
        (MusicView::Songs, SongsSort::default())
    );
    assert!(fx.save);
    answer(&mut l);
    let rows = |l: &Library, sort| {
        let r = l.rows(sort);
        (0..r.len()).map(|k| r.song(k).unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(rows(&l, set.songs_sort), [5, 0, 3, 7], "each once");
    let cat = l.catalog.clone().unwrap();
    let (_, fx) = l.update(Msg::PlaySong(1, cat.items[0].id), &mut set);
    let Some(Open::Music(paths)) = fx.open else {
        panic!("{:?}", fx.open)
    };
    assert_eq!(paths, [0, 3, 7].map(|i| cat.path(i).unwrap()));
    let by_artist = SongsSort::default().click(SongCol::Artist);
    assert_eq!(rows(&l, by_artist), [0, 3, 5, 7], "the library's own order");
    // the other filters' lists count inside it, and it counts inside them
    let drive = l.music.filter.clone();
    let folk = crate::music_filter::facet(&drive, &cat, Field::Genre);
    assert!(folk.rows.contains(&("Folk".into(), 1)));
    send(&mut l, Filter::Toggle(Field::Format, "flac".into()));
    answer(&mut l);
    assert_eq!(rows(&l, SongsSort::default()), [0, 7]);
    let lists = crate::music_filter::facet(&l.music.filter, &cat, Field::Playlist);
    assert_eq!(lists.rows, [("Drive".into(), 2)], "one row for one name");
}

/// Until the filter has answered for a smaller catalog, a playlist's rows it no longer has are none (they were
/// drawn from the old numbers).
#[test]
fn ac_sub_6_a_playlist_of_a_larger_catalog_names_no_song_that_is_gone() {
    let mut cat = fixture::catalog();
    cat.playlists = vec![lucidra_library::catalog::Playlist {
        name: "Drive".into(),
        songs: vec![7, 0],
    }];
    let mut l = Library::default();
    l.show(cat);
    send(&mut l, Filter::Toggle(Field::Playlist, "Drive".into()));
    answer(&mut l);
    let sort = lucidra_core::music_view::SongsSort::default();
    assert_eq!(l.rows(sort).song(0), Some(7));
    l.show(fixture::many(fixture::SONGS.iter().copied().take(2)));
    let rows = l.rows(sort);
    assert!((0..rows.len()).all(|k| rows.song(k).is_none_or(|i| i < 2)));
}
