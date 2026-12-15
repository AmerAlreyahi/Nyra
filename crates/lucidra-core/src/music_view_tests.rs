// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/music-views.md AC-MV-1..3: the remembered choices.
use super::*;
use crate::settings::Settings;

/// AC-MV-1: Covers is the default view; Ctrl+1 / 2 / 3 pick the three.
#[test]
fn ac_mv_1_covers_is_the_default_and_the_keys_pick() {
    assert_eq!(MusicView::default(), MusicView::Covers);
    assert_eq!(MusicView::of_key("1"), Some(MusicView::Covers));
    assert_eq!(MusicView::of_key("2"), Some(MusicView::Songs));
    assert_eq!(MusicView::of_key("3"), Some(MusicView::Artists));
    assert_eq!(MusicView::of_key("4"), None);
}

/// AC-MV-1, AC-MV-2, AC-MV-3: the view, the cover size and the sort are remembered.
#[test]
fn ac_mv_1_the_choices_are_remembered() {
    let mut s = Settings::default();
    s.library.music_view = MusicView::Artists;
    s.library.cover_size = Zoom::Large;
    s.library.songs_sort = SongsSort {
        col: Some(SongCol::Album),
        desc: true,
    };
    let text = toml::to_string(&s).unwrap();
    let back: Settings = toml::from_str(&text).unwrap();
    assert_eq!(back.library.music_view, MusicView::Artists);
    assert_eq!(back.library.cover_size, Zoom::Large);
    assert_eq!(back.library.songs_sort, s.library.songs_sort);
}

/// AC-MV-1: a junk value falls back to its default and keeps the rest.
#[test]
fn ac_mv_1_junk_falls_back_to_the_default() {
    let back: Settings = toml::from_str(
        "[library]\nmusic_view = \"tiles\"\ncover_size = 7\n[library.songs_sort]\ncol = \"colour\"\ndesc = true\n",
    )
    .unwrap();
    assert_eq!(back.library.music_view, MusicView::Covers);
    assert_eq!(back.library.cover_size, Zoom::Medium);
    assert_eq!(back.library.songs_sort.col, None);
    assert!(back.library.songs_sort.desc);
}

/// AC-MV-3: a click sorts ascending, the same header again reverses, another starts over.
#[test]
fn ac_mv_3_a_click_sorts_then_reverses() {
    let a = SongsSort::default().click(SongCol::Title);
    assert_eq!((a.col, a.desc), (Some(SongCol::Title), false));
    let b = a.click(SongCol::Title);
    assert!(b.desc);
    let c = b.click(SongCol::Time);
    assert_eq!((c.col, c.desc), (Some(SongCol::Time), false));
}

/// AC-MV-2: the slider's four steps are the four tile zoom levels, smallest first; the overview
/// levels are the smallest size.
#[test]
fn ac_mv_2_cover_sizes_step_through_the_timeline_zoom() {
    assert_eq!(cover_at(0), Zoom::Tiny);
    assert_eq!(cover_at(3), Zoom::Large);
    assert_eq!(cover_at(99), Zoom::Large);
    assert_eq!(cover_step(Zoom::Medium), 2);
    assert_eq!(cover_step(Zoom::Months), 0);
    assert_eq!(cover_size(Zoom::Years), Zoom::Tiny);
}
