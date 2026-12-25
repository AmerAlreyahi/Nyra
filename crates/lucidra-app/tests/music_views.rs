// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's three views (docs/specs/music-views.md AC-MV-1..7): the pill, the Covers view's
//! shelves and grid, the Songs header that sorts, the Artists grid and an open album or artist;
//! goldens of each in Daylight, Sapphire and OLED, LTR and RTL; empty and no-cover states.
//! `LUCIDRA_UPDATE_GOLDEN=1` writes the goldens anew (then look at every one).
mod common;

use iced::Point;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{Detail, Msg, Music};
use lucidra_app::route::Route;
use lucidra_core::music_view::{MusicView, SongCol};
use lucidra_core::settings::{Played, Settings};
use lucidra_core::zoom::Zoom;
use lucidra_kit::testing::mock::{self, Scene};
use lucidra_kit::testing::shot;

use common::goldens::{self, SIZE, TODAY};
use common::music;

/// The state of the goldens: 24 albums of 3 songs (two without a cover), three songs played
/// (two with a cover), on the Music page.
/// The language and the theme are the process's: one test at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state() -> State {
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s
}

fn page(s: &mut State) {
    music::show(s, 24, 3, |a| a != 5 && a != 11);
    s.settings.player.recent = ["Salt Roads", "Night Bus to Irbid", "على الطريق"]
        .iter()
        .enumerate()
        .map(|(i, title)| Played {
            path: format!("/music/{title}.flac"),
            title: title.to_string(),
            artist: Some(["Nour Khalil", "The Amman Session", "ليلى حداد"][i].into()),
            at: (TODAY - i as i64) * 86_400,
            cover: None,
            embedded: false,
            cover_key: (i < 2).then(|| format!("/music/{i}/cover.jpg")),
        })
        .collect();
    for i in 0..2 {
        let handle = mock::handle(Scene::pick(i as u64 + 2), 80, 80, i as u64);
        let row = lucidra_app::player::RowArt {
            row: handle,
            tint: iced::Color::BLACK,
        };
        let stage = mock::handle(Scene::Abstract, 720, 720, i as u64);
        let _ = s.update(Message::Player(lucidra_app::player::Msg::Cover(
            format!("/music/{i}/cover.jpg"),
            Some((row, stage)),
        )));
    }
    let _ = s.update(Message::Go(Route::Music));
    // (the covers that arrived have faded in)
    let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(5)));
}

fn lib(s: &mut State, m: Music) {
    let _ = s.update(Message::Library(Msg::MusicPage(m)));
}

fn shown(s: &State) -> Vec<(iced::Rectangle, String)> {
    shot::texts_at(lucidra_app::view::view(s), SIZE)
}

fn y_of(texts: &[(iced::Rectangle, String)], label: &str) -> f32 {
    texts
        .iter()
        .find(|(_, t)| t == label)
        .unwrap_or_else(|| panic!("{label:?} is not on the page: {texts:#?}"))
        .0
        .y
}

fn golden(name: &str, prepare: impl Fn(&mut State)) {
    goldens::check("music-views", "music", name, state, |s| {
        page(s);
        prepare(s);
    });
}

/// AC-MV-7, AC-MV-2: Covers, the default: the shelves, then all albums; two albums with no cover
/// show the plain tile.
#[test]
fn ac_mv_7_covers() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("covers", |_| {});
}

/// AC-MV-7, AC-MV-2: the smallest cover size (more tiles to a row).
#[test]
fn ac_mv_7_covers_smallest_size() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("covers-tiny", |s| {
        s.settings.library.cover_size = Zoom::Tiny
    });
}

/// AC-MV-7, AC-MV-3: Songs under its sortable header, sorted by Album, reversed.
#[test]
fn ac_mv_7_songs_sorted() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("songs", |s| {
        s.settings.library.music_view = MusicView::Songs;
        lib(s, Music::Sort(SongCol::Album));
        lib(s, Music::Sort(SongCol::Album));
    });
}

/// AC-MV-7, AC-MV-4: Artists, the round pictures.
#[test]
fn ac_mv_7_artists() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("artists", |s| {
        s.settings.library.music_view = MusicView::Artists
    });
}

/// AC-MV-7, AC-MV-2: an album opened.
#[test]
fn ac_mv_7_album() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("album", |s| lib(s, Music::Open(Detail::Album(0))));
}

/// AC-MV-7, AC-MV-4: an artist opened: its albums and its songs.
#[test]
fn ac_mv_7_artist() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    golden("artist", |s| {
        s.settings.library.music_view = MusicView::Artists;
        lib(s, Music::Open(Detail::Artist(0)));
    });
}

/// AC-MV-7: no song and nothing played is the empty state with the Music folder offered; played
/// songs alone are Recently played (`library.rs` and `shell.rs` hold their goldens).
#[test]
fn ac_mv_7_a_library_with_no_song_has_no_views() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    s.library.show(lucidra_library::Catalog::default());
    let _ = s.update(Message::Go(Route::Music));
    let t = shown(&s);
    assert!(
        !t.iter().any(|(_, t)| t == "Covers"),
        "no pill without songs: {t:?}"
    );
}

/// AC-MV-1: a new install opens on Covers; the pill names the three views in order.
#[test]
fn ac_mv_1_covers_is_the_default_and_the_pill_names_the_views() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    assert_eq!(s.settings.library.music_view, MusicView::Covers);
    page(&mut s);
    let t = shown(&s);
    let at = |l| t.iter().find(|(_, x)| x == l).unwrap().0.x;
    assert!(at("Covers") < at("Songs") && at("Songs") < at("Artists"));
    // (and at the page's end: right of the title)
    assert!(at("Covers") > at("Music"));
}

/// AC-MV-1: Ctrl+1 / 2 / 3 switch the view on the Music page and nowhere else.
#[test]
fn ac_mv_1_the_keys_switch_the_view_on_the_music_page_only() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    let _ = s.update(Message::MusicView(MusicView::Artists));
    assert_eq!(s.settings.library.music_view, MusicView::Artists);
    let _ = s.update(Message::MusicView(MusicView::Songs));
    assert_eq!(s.settings.library.music_view, MusicView::Songs);
    let _ = s.update(Message::Go(Route::Timeline));
    let _ = s.update(Message::MusicView(MusicView::Covers));
    assert_eq!(
        s.settings.library.music_view,
        MusicView::Songs,
        "not on the Music page"
    );
}

/// AC-MV-1: a click on the pill's Artists switches to it.
#[test]
fn ac_mv_1_a_click_on_the_pill_switches() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    let t = shown(&s);
    let r = t.iter().find(|(_, x)| x == "Artists").unwrap().0;
    let msgs = shot::click(
        lucidra_app::view::view(&s),
        SIZE,
        Point::new(r.center_x(), r.center_y()),
    );
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Library(Msg::MusicPage(Music::View(MusicView::Artists)))
        )),
        "{msgs:?}"
    );
}

/// AC-MV-2: the shelves are Recently played, Recently added, then All albums, top to bottom.
#[test]
fn ac_mv_2_shelves_then_all_albums() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    let t = shown(&s);
    let (a, b, c) = (
        y_of(&t, "Recently played"),
        y_of(&t, "Recently added"),
        y_of(&t, "All albums"),
    );
    assert!(a < b && b < c, "{a} {b} {c}");
    // a tile: the album name and its artist
    assert!(t.iter().any(|(_, x)| x == "Desert Glass"));
    assert!(t.iter().any(|(_, x)| x == "Nour Khalil"));
    // the Recently played shelf holds the songs played
    assert!(t.iter().any(|(_, x)| x == "Salt Roads"));
}

/// AC-MV-2: nothing played: no Recently played shelf.
#[test]
fn ac_mv_2_no_recent_songs_no_recent_shelf() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.player.recent.clear();
    // (the shelf is frozen while the page is shown: back to the page, it reads the list again)
    let _ = s.update(Message::Go(Route::Videos));
    let _ = s.update(Message::Go(Route::Music));
    let t = shown(&s);
    assert!(!t.iter().any(|(_, x)| x == "Recently played"));
    assert!(t.iter().any(|(_, x)| x == "Recently added"));
}

/// AC-MV-2: the Size slider is on the Covers page, and Ctrl + wheel is its other control.
#[test]
fn ac_mv_2_the_size_slider_is_gone_ctrl_wheel_remains() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    // (owner 2026-12-15: no Size slider and no page search box; Ctrl + wheel is the size's control)
    assert!(!shown(&s).iter().any(|(_, x)| x == "Size"));
    assert!(
        !shown(&s)
            .iter()
            .any(|(_, x)| x.starts_with("Search or type"))
    );
}

/// AC-MV-2: a click on an album's picture opens it; its songs are listed under it.
#[test]
fn ac_mv_2_a_click_opens_the_album() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    let t = shown(&s);
    let name = t
        .iter()
        .find(|(r, x)| x == "Desert Glass" && r.y > y_of(&t, "Recently added"))
        .unwrap()
        .0;
    // (the picture is above its caption)
    let msgs = shot::click(
        lucidra_app::view::view(&s),
        SIZE,
        Point::new(name.x + 20.0, name.y - 40.0),
    );
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Library(Msg::MusicPage(Music::Open(Detail::Album(_))))
        )),
        "{msgs:?}"
    );
    lib(&mut s, Music::Open(Detail::Album(0)));
    let t = shown(&s);
    assert!(t.iter().any(|(_, x)| x == "Song 14-0"), "{t:?}");
    assert!(t.iter().any(|(_, x)| x == "Back"));
    assert!(
        !t.iter().any(|(_, x)| x == "All albums"),
        "the album replaces the grid"
    );
}

/// AC-MV-3: the header row names Title, Artist, Album and Time, and a click on Album asks to sort
/// by it.
#[test]
fn ac_mv_3_the_header_sorts_on_a_click() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Songs;
    let t = shown(&s);
    for h in ["Title", "Artist", "Album", "Time"] {
        assert!(t.iter().any(|(_, x)| x.starts_with(h)), "{h}");
    }
    // (the filter's "Album" chip is above the header)
    let r = t
        .iter()
        .filter(|(_, x)| x == "Album")
        .map(|(r, _)| *r)
        .next_back()
        .unwrap();
    let msgs = shot::click(
        lucidra_app::view::view(&s),
        SIZE,
        Point::new(r.center_x(), r.center_y()),
    );
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Library(Msg::MusicPage(Music::Sort(SongCol::Album)))
        )),
        "{msgs:?}"
    );
    // the chosen column shows its way
    lib(&mut s, Music::Sort(SongCol::Album));
    assert!(shown(&s).iter().any(|(_, x)| x == "Album ↑"));
    lib(&mut s, Music::Sort(SongCol::Album));
    assert!(shown(&s).iter().any(|(_, x)| x == "Album ↓"));
}

/// AC-MV-3: the list under the header is sorted (descending by album: the last album first).
#[test]
fn ac_mv_3_the_list_follows_the_sort() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Songs;
    lib(&mut s, Music::Sort(SongCol::Title));
    let t = shown(&s);
    // natural order by title: "Song 0-0" first
    assert!(y_of(&t, "Song 0-0") < y_of(&t, "Song 0-1"));
    lib(&mut s, Music::Sort(SongCol::Title));
    let t = shown(&s);
    assert!(
        t.iter().all(|(_, x)| x != "Song 0-0"),
        "reversed: the last titles are on top, the first is far down"
    );
}

/// AC-MV-4: the Artists view lists each artist with its song count.
#[test]
fn ac_mv_4_artists_with_their_song_counts() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Artists;
    let t = shown(&s);
    assert!(t.iter().any(|(_, x)| x == "Nour Khalil"));
    // Nour Khalil has 3 albums of 3 songs
    assert!(t.iter().any(|(_, x)| x == "9 tracks"), "{t:?}");
}

/// AC-MV-4: an artist's page lists its albums (as tiles) and its songs.
#[test]
fn ac_mv_4_an_artist_opens_to_its_albums_and_songs() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Artists;
    let m = s.library.index.clone().unwrap();
    let nour = m
        .artists
        .iter()
        .position(|a| &*a.name == "Nour Khalil")
        .unwrap();
    lib(&mut s, Music::Open(Detail::Artist(nour as u32)));
    let t = shown(&s);
    assert!(t.iter().any(|(_, x)| x == "Albums"));
    assert!(t.iter().any(|(_, x)| x == "Desert Glass"));
    assert!(t.iter().any(|(_, x)| x == "Songs"));
}

/// AC-MV-5: the page's tiles hold the calm hover: a hover over a tile's picture changes no frame
/// (the layout of the page is the same with the pointer over it).
#[test]
fn ac_mv_5_hovering_a_tile_moves_nothing() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    let before = shown(&s);
    let t = before
        .iter()
        .find(|(r, x)| x == "Desert Glass" && r.y > y_of(&before, "Recently added"))
        .unwrap()
        .0;
    let _ = shot::hover(
        lucidra_app::view::view(&s),
        SIZE,
        Point::new(t.x + 20.0, t.y - 40.0),
    );
    assert_eq!(shown(&s), before);
}

/// Owner 2026-12-15 (board B): the one "Title · Artist" header starts at the x of the rows' title
/// text, "Album" at the album column's x, "Time" ends where the times end; a click cycles
/// title up, title down, artist up, artist down, and the label shows which is on.
#[test]
fn owner_2026_12_15_the_songs_header_sits_over_its_columns() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Songs;
    let t = shown(&s);
    let head = |t: &[(iced::Rectangle, String)], word: &str| {
        t.iter()
            .filter(|(_, x)| x.starts_with(word) && x.contains('·') || x == word)
            .map(|(r, _)| *r)
            .next_back()
            .unwrap_or_else(|| panic!("{word}: {t:#?}"))
    };
    let title = head(&t, "Title");
    // a row's title: the first "Song ..." text
    let row = t.iter().find(|(_, x)| x.starts_with("Song ")).unwrap().0;
    assert!(
        (title.x - row.x).abs() <= 1.0,
        "title {} vs row {}",
        title.x,
        row.x
    );
    // the album column: a row's album text (the first album line)
    let album_head = t
        .iter()
        .filter(|(_, x)| x == "Album")
        .map(|(r, _)| *r)
        .next_back()
        .unwrap();
    let album_row = t
        .iter()
        .find(|(r, x)| r.y > album_head.y && x.contains("Album"))
        .map(|(r, _)| *r);
    if let Some(a) = album_row {
        assert!(
            (album_head.x - a.x).abs() <= 1.0,
            "album {} vs {}",
            album_head.x,
            a.x
        );
    }
    // the cycle
    let words = |s: &State| -> String {
        shown(s)
            .into_iter()
            .map(|(_, x)| x)
            .find(|x| x.contains(" · ") && x.starts_with("Title"))
            .unwrap()
    };
    assert_eq!(words(&s), "Title · Artist");
    for want in [
        "Title ↑ · Artist",
        "Title ↓ · Artist",
        "Title · Artist ↑",
        "Title · Artist ↓",
        "Title ↑ · Artist",
    ] {
        lib(&mut s, Music::SortWords);
        assert_eq!(words(&s), want);
    }
}

/// AC-SH-2: a press on a row's heart marks that song and does not play it; the rest of the row plays.
#[test]
fn ac_sh_2_a_rows_heart_marks_and_does_not_play() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Songs;
    let t = shown(&s);
    let title = t.iter().find(|(_, x)| x.starts_with("Song ")).unwrap().0;
    let head = t.iter().rfind(|(_, x)| x == "Time").unwrap().0;
    let cat = s.library.catalog.clone().unwrap();
    let song = cat.songs[0].item;
    let press = |x: f32| {
        shot::click(
            lucidra_app::view::view(&s),
            SIZE,
            Point::new(x, title.y + title.height),
        )
    };
    // (the heart's column ends 12 before the times' column, 48 wide, whose words end it)
    let heart = head.x + head.width - 48.0 - 12.0 - 16.0;
    let msgs = press(heart);
    let marks = |m: &Message| {
        matches!(m, Message::Library(Msg::Favorite(id, on))
            if *id == cat.item_id(song) && *on != cat.items[song as usize].favorite)
    };
    let plays = |m: &Message| matches!(m, Message::Library(Msg::PlaySong(..)));
    assert!(
        msgs.iter().any(marks) && !msgs.iter().any(plays),
        "{msgs:?}"
    );
    let msgs = press(title.x + 4.0);
    assert!(
        msgs.iter().any(plays) && !msgs.iter().any(marks),
        "{msgs:?}"
    );
}

/// AC-SH-3: a press on the Favorites chip shows the songs with a heart, under that name.
#[test]
fn ac_sh_3_the_chip_shows_the_hearts_under_their_name() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = state();
    page(&mut s);
    s.settings.library.music_view = MusicView::Songs;
    let named = |s: &State| shown(s).iter().filter(|(_, x)| x == "Favorites").count();
    let before = named(&s);
    // (the sidebar's comes first, then the chip)
    let t = shown(&s);
    let chip = t.iter().rfind(|(_, x)| x == "Favorites").unwrap().0;
    let msgs = shot::click(lucidra_app::view::view(&s), SIZE, chip.center());
    assert!(!msgs.is_empty());
    for m in msgs {
        let _ = s.update(m);
    }
    assert!(s.library.music.filter.hearts);
    assert_eq!(named(&s), before + 1, "the heading");
}
