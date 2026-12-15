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
