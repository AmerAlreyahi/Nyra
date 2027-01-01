// SPDX-License-Identifier: GPL-3.0-or-later
//! Favorites (docs/specs/favorites.md): AC-FAV-1 mark, AC-FAV-2 page, AC-FAV-3 sidebar order,
//! AC-FAV-4 rules. The goldens (AC-FAV-5) are in `tests/favorites.rs`.
use std::ffi::OsString;
use std::path::PathBuf;

use iced::keyboard;
use lucidra_core::settings::Settings;
use lucidra_library::catalog::{Dir, Item};
use lucidra_library::db::Root;

use super::*;
use crate::app::{Message, State};
use crate::context::{Action, Place, rows};
use crate::route::Route;

const DAY: i64 = 86_400;

fn item(n: u8, kind: Kind, name: &str, date: i64, favorite: bool) -> Item {
    Item {
        id: [n; 32],
        kind,
        dir: 0,
        name: OsString::from(name).into_boxed_os_str(),
        size: 10,
        width: 300,
        height: 200,
        date,
        modified: date,
        duration_ms: 0,
        favorite,
        file: 0,
    }
}

/// /Photos: a.jpg (fav), clip.mp4 (fav, newest), b.jpg, song.mp3 (fav, never listed), an Arabic
/// name (fav, oldest).
fn catalog() -> Catalog {
    let items = vec![
        item(1, Kind::Image, "a.jpg", 20_000 * DAY, true),
        item(2, Kind::Video, "clip.mp4", 20_100 * DAY, true),
        item(3, Kind::Image, "b.jpg", 20_050 * DAY, false),
        item(4, Kind::Audio, "song.mp3", 20_010 * DAY, true),
        item(5, Kind::Image, "صورة العائلة.jpg", 19_000 * DAY, true),
    ];
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/Photos"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: vec![],
            items: (0..5).collect(),
            total: 5,
            bytes: 50,
        }],
        ..Catalog::default()
    };
    cat.images = 3;
    cat.videos = 1;
    cat.audio = 1;
    cat.items = items;
    // newest first, as `catalog::load` makes it
    cat.timeline = vec![1, 2, 0, 4];
    cat
}

fn state() -> State {
    let mut s = State::new(Settings::default());
    s.library.show(catalog());
    s
}

fn names(s: &State, which: Which) -> Vec<String> {
    let cat = s.library.catalog.as_ref().unwrap();
    s.library
        .items_of(which)
        .iter()
        .map(|&i| cat.items[i as usize].name.to_string_lossy().into_owned())
        .collect()
}

/// AC-FAV-2: the page holds the favourite photos and videos, newest first, no song, no other
/// photo; the Arabic file name is there.
#[test]
fn ac_fav_2_the_page_is_the_favourites_newest_first_videos_included() {
    let s = state();
    assert_eq!(
        names(&s, Which::Favorites),
        ["clip.mp4", "a.jpg", "صورة العائلة.jpg"]
    );
    // the Timeline is the whole (photos and videos)
    assert_eq!(names(&s, Which::Timeline).len(), 4);
    assert!(!s.library.favorites.sections.is_empty());
}

/// AC-FAV-3: the count beside Favorites is the page's items.
#[test]
fn ac_fav_3_the_count_is_the_favourites() {
    let s = state();
    assert_eq!(s.library.counts[4], "3");
}

/// AC-FAV-2: a Favorites page with items has its grid on screen; with none, no grid (the empty
/// state shows) until a favourite appears.
#[test]
fn ac_fav_2_the_route_shows_the_grid_or_the_empty_state() {
    let mut s = state();
    let _ = s.update(Message::Go(Route::Favorites));
    assert_eq!(s.shown_grid(), Some(Which::Favorites));
    let mut none = catalog();
    for it in &mut none.items {
        it.favorite = false;
    }
    s.library.show(none);
    let _ = s.update(Message::Tick(s.now));
    assert_eq!(s.shown_grid(), None);
    assert_eq!(
        *s.favorites_body.value(),
        crate::view::library::Body::Empty,
        "the empty state, faded to"
    );
}

/// AC-FAV-2: the empty state says so in English and Arabic.
#[test]
fn ac_fav_2_the_empty_state_is_in_both_languages() {
    for (code, head) in [("en", "No favourites yet"), ("ar", "لا مفضلة بعد")] {
        let mut settings = Settings::default();
        settings.appearance.language = code.into();
        let mut s = State::new(settings);
        let mut none = catalog();
        for it in &mut none.items {
            it.favorite = false;
        }
        s.library.show(none);
        let _ = s.update(Message::Go(Route::Favorites));
        let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(5)));
        let texts = lucidra_kit::testing::shot::texts_at(
            crate::view::view(&s),
            iced::Size::new(1280.0, 800.0),
        );
        assert!(
            texts
                .iter()
                .any(|(_, t)| t.trim_start_matches('\u{200f}') == head),
            "{code}: {head} in {texts:?}"
        );
    }
}

/// AC-FAV-3: Timeline, Favorites, Folders, then Media; Albums is not there.
#[test]
fn ac_fav_3_the_sidebar_order_and_no_albums() {
    let mut s = state();
    let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(5)));
    let texts =
        lucidra_kit::testing::shot::texts_at(crate::view::view(&s), iced::Size::new(1280.0, 800.0));
    let y = |w: &str| texts.iter().find(|(_, t)| t == w).map(|(b, _)| b.y);
    let (t, f, d, m) = (y("Timeline"), y("Favorites"), y("Folders"), y("Music"));
    assert!(
        t.is_some() && f.is_some() && d.is_some() && m.is_some(),
        "{texts:?}"
    );
    // (sidebar G2: Your media (Timeline, Music) above Collections (Favorites, Folders))
    assert!(t < m && m < f && f < d, "{t:?} {f:?} {d:?} {m:?}");
    assert!(y("Albums").is_none(), "Albums waits until it is built");
}

fn press(key: keyboard::Key, modifiers: keyboard::Modifiers) -> Option<crate::viewer::Msg> {
    let event = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::KeyD),
        location: keyboard::Location::Standard,
        modifiers,
        text: None,
        repeat: false,
    });
    crate::viewer::on_event(
        event,
        iced::event::Status::Ignored,
        iced::window::Id::unique(),
    )
}

/// AC-FAV-1: Ctrl+D (the key the design names) is the Viewer's favourite; a plain d is nothing.
#[test]
fn ac_fav_1_ctrl_d_is_the_viewers_key() {
    use crate::viewer::{Key, Msg};
    let d = || keyboard::Key::Character("d".into());
    assert!(matches!(
        press(d(), keyboard::Modifiers::COMMAND),
        Some(Msg::Key(Key::Favourite))
    ));
    assert!(press(d(), keyboard::Modifiers::empty()).is_none());
}

/// Opens `place`'s menu and picks the row of `action`.
fn pick(s: &mut State, place: Place, action: Action) {
    use crate::context::Msg as Ctx;
    let _ = s.update(Message::Ctx(Ctx::Open(place, iced::Point::ORIGIN, false)));
    let at = s
        .ctx
        .as_ref()
        .and_then(|m| m.rows.iter().position(|r| r.action == action))
        .expect("the row is in the menu");
    let _ = s.update(Message::Ctx(Ctx::Pick(at)));
}

fn viewing(s: &mut State, name: &str) {
    let cat = s.library.catalog.clone().unwrap();
    let at = cat.items.iter().position(|i| *i.name == *name).unwrap() as u32;
    s.viewer.shown = true;
    s.viewer.files = vec![cat.path(at).unwrap()];
    s.viewer.index = 0;
}

/// AC-FAV-1, AC-FAV-4: the Viewer's key, toolbar press and menu row all send one `Cmd::Favorite`
/// by asset id, to the library's own thread (nothing is written here); an Arabic name works.
#[test]
fn ac_fav_1_the_viewer_marks_and_unmarks_by_asset_id() {
    for (name, id, on) in [
        ("b.jpg", [3u8; 32], true),
        ("صورة العائلة.jpg", [5; 32], false),
    ] {
        let mut s = state();
        viewing(&mut s, name);
        let row = |s: &State| {
            rows(&Place::ViewerImage, s)
                .into_iter()
                .find(|r| matches!(r.action, Action::AddFavorite | Action::RemoveFavorite))
                .map(|r| r.action)
        };
        let want = match on {
            true => Action::AddFavorite,
            false => Action::RemoveFavorite,
        };
        assert_eq!(row(&s), Some(want), "{name}: the menu names what it does");
        for press in [
            Message::Viewer(crate::viewer::Msg::Key(crate::viewer::Key::Favourite)),
            Message::Viewer(crate::viewer::Msg::Favourite),
        ] {
            let before = s.library.sent_count();
            let _ = s.update(press);
            assert_eq!(s.library.sent_count(), before + 1, "{name}");
            assert_eq!(s.library.sent.borrow().last(), Some(&Cmd::Favorite(id, on)));
        }
        let before = s.library.sent_count();
        pick(&mut s, Place::ViewerImage, want);
        assert_eq!(s.library.sent_count(), before + 1, "{name}: the menu row");
    }
}

/// AC-FAV-1: a photo that is not in the library has no heart (no asset to mark), and nothing is
/// sent; neither does a slideshow.
#[test]
fn ac_fav_1_no_asset_no_heart_and_not_during_a_slideshow() {
    let mut s = state();
    s.viewer.shown = true;
    s.viewer.files = vec![PathBuf::from("/elsewhere/x.jpg")];
    s.viewer.index = 0;
    assert!(
        rows(&Place::ViewerImage, &s)
            .iter()
            .all(|r| !matches!(r.action, Action::AddFavorite | Action::RemoveFavorite))
    );
    let _ = s.update(Message::Viewer(crate::viewer::Msg::Favourite));
    assert_eq!(s.library.sent_count(), 0);
    viewing(&mut s, "a.jpg");
    s.viewer.slideshow.active = true;
    let _ = s.update(Message::Viewer(crate::viewer::Msg::Favourite));
    assert_eq!(s.library.sent_count(), 0, "a slideshow ignores the key");
}

/// AC-FAV-1, AC-SH-4: a tile's menu has the toggle (named by what it does), a song's too; picking it sends the command for that asset.
#[test]
fn ac_fav_1_a_tiles_menu_toggles_photos_videos_and_songs() {
    let mut s = state();
    let which = |name: &str| {
        let cat = s.library.catalog.as_ref().unwrap();
        let i = cat.items.iter().position(|it| *it.name == *name).unwrap();
        Place::Tile {
            item: i as u32,
            id: cat.items[i].id,
            file: cat.items[i].file,
            from: From::Timeline,
        }
    };
    let toggle = |s: &State, p: &Place| {
        rows(p, s)
            .into_iter()
            .find(|r| matches!(r.action, Action::AddFavorite | Action::RemoveFavorite))
            .map(|r| r.action)
    };
    assert_eq!(toggle(&s, &which("b.jpg")), Some(Action::AddFavorite));
    assert_eq!(toggle(&s, &which("clip.mp4")), Some(Action::RemoveFavorite));
    assert_eq!(toggle(&s, &which("song.mp3")), Some(Action::RemoveFavorite));
    let p = which("clip.mp4");
    pick(&mut s, p, Action::RemoveFavorite);
    assert_eq!(
        s.library.sent.borrow().last(),
        Some(&Cmd::Favorite([2; 32], false))
    );
}

/// AC-FAV-1: once the marked copy of the catalog is shown, the page and the count follow; the
/// stale copy (a newer catalog came meanwhile) is dropped.
#[test]
fn ac_fav_1_the_marked_copy_updates_the_page_and_a_stale_one_is_dropped() {
    let mut s = state();
    let cat = s.library.catalog.clone().unwrap();
    let b = cat.items.iter().position(|i| &*i.name == "b.jpg").unwrap() as u32;
    let stale = s.library.generation;
    let marked = cat.favored(b, true).map(Arc::new);
    let _ = s.update(Message::Library(Msg::Patched(stale, marked.clone())));
    assert_eq!(
        names(&s, Which::Favorites),
        ["clip.mp4", "b.jpg", "a.jpg", "صورة العائلة.jpg"]
    );
    assert_eq!(s.library.counts[4], "4");
    // a copy made from the catalog before this one is no longer the newest: dropped
    let unmarked = marked.unwrap().favored(b, false).map(Arc::new);
    let _ = s.update(Message::Library(Msg::Patched(stale, unmarked)));
    assert_eq!(s.library.counts[4], "4", "stale: not applied");
}

/// AC-FAV-1: opening a photo on the Favorites page steps through the favourite photos only.
#[test]
fn ac_fav_2_the_viewer_opened_from_favorites_steps_through_favourite_photos() {
    let s = state();
    let cat = s.library.catalog.as_ref().unwrap();
    let a = cat.items.iter().position(|i| &*i.name == "a.jpg").unwrap() as u32;
    let Some(Open::Photos(paths, at)) = s.library.open(a, From::Favorites) else {
        panic!("photos");
    };
    let names: Vec<_> = paths
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["a.jpg", "صورة العائلة.jpg"]);
    assert_eq!(at, 0);
}

/// AC-FAV-1: the Viewer's heart answers from a memo per catalog and path (the toolbar asks on
/// every frame).
#[test]
fn ac_fav_1_the_heart_of_a_path_is_found_by_asset_and_follows_the_catalog() {
    let mut s = state();
    let p = PathBuf::from("/Photos/صورة العائلة.jpg");
    assert_eq!(s.library.favorite_at(&p), Some(([5; 32], true)));
    assert_eq!(s.library.favorite_at(&p), Some(([5; 32], true)), "memo");
    assert_eq!(
        s.library.favorite_at(&PathBuf::from("/Photos/nope.jpg")),
        None
    );
    let mut cat = catalog();
    cat.items[4].favorite = false;
    s.library.show(cat);
    assert_eq!(
        s.library.favorite_at(&p),
        Some(([5; 32], false)),
        "a new catalog"
    );
}

/// AC-FAV-4: the heart never bounces: the toolbar's toggle is the colour change of `on`, no
/// motion of its own (the kit action has none), and the tile badge is plain.
#[test]
fn ac_fav_4_a_favourite_tile_draws_without_a_clock() {
    let mut s = state();
    let _ = s.update(Message::Go(Route::Favorites));
    let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(5)));
    // (nothing animates once the page has settled: the heart adds no frame clock)
    assert!(!s.animating());
}

/// The library with its song in the player.
fn playing(path: &str) -> State {
    let mut s = state();
    (s.player.queue).add([crate::player::Track::new(PathBuf::from(path))]);
    s.player.queue.play(0);
    s.current.expanded = true;
    s
}

fn ctrl_d() -> Message {
    Message::Player(crate::player::Msg::Press(
        lucidra_kit::now_playing::Press::Favourite,
    ))
}

/// AC-SH-1: the open song view's heart is the library's (kept, by asset id); a song that is not in
/// the library has none, and with the view closed the key does nothing.
#[test]
fn ac_sh_1_the_song_views_heart_is_kept_in_the_library() {
    let mut s = playing("/Photos/song.mp3");
    let _ = s.update(ctrl_d());
    assert_eq!(
        s.library.sent.borrow().last(),
        Some(&Cmd::Favorite([4; 32], false))
    );
    s.current.expanded = false;
    let before = s.library.sent_count();
    let _ = s.update(ctrl_d());
    assert_eq!(s.library.sent_count(), before, "closed: nothing");
    let mut s = playing("/elsewhere/song.mp3");
    let _ = s.update(ctrl_d());
    assert_eq!(s.library.sent_count(), 0, "not in the library: no heart");
}

/// AC-SH-3: the Favorites chip shows only the songs with a heart, and follows a heart that comes
/// or goes while it is on; "Clear all" ends it.
#[test]
fn ac_sh_3_the_favorites_chip_follows_the_hearts() {
    use crate::music_filter::{Field, Filter, apply, facet, fixture};
    let cat = fixture::catalog();
    let on = Filter {
        hearts: true,
        ..Filter::default()
    };
    assert!(!on.is_empty() && apply(&on, &cat).is_empty());
    let marked = cat.favored(cat.songs[2].item, true).unwrap();
    assert_eq!(apply(&on, &marked), [2]);
    assert_eq!(apply(&Filter::default(), &marked).len(), cat.songs.len());
    // (another chip's counts are of the hearts too)
    let of_hearts: u32 = (facet(&on, &marked, Field::Artist).rows.iter())
        .map(|r| r.1)
        .sum();
    assert_eq!(of_hearts, 1);
    let mut s = State::new(Settings::default());
    s.library.show(cat);
    let hearts = || Message::Library(Msg::Music(crate::music_filter::Msg::Hearts));
    let _ = s.update(hearts());
    let asked = s.library.music.asked();
    let at = s.library.generation;
    let _ = s.update(Message::Library(Msg::Patched(at, Some(Arc::new(marked)))));
    assert!(s.library.music.asked() > asked, "a new heart: asked again");
    let _ = s.update(Message::Library(Msg::Music(
        crate::music_filter::Msg::Clear,
    )));
    assert!(s.library.music.filter.is_empty());
}

/// AC-IMM-7: "Sync now" asks again for the pictures a server had not made yet, and for no other's.
#[test]
fn ac_imm_7_a_sync_asks_again_for_a_picture_that_was_not_there() {
    let mut l = Library::default();
    let (mut theirs, other) = ([7; 32], [9; 32]);
    theirs[20] = 1;
    for id in [theirs, other] {
        l.failed.insert(id);
        l.thumbs.insert(id, Thumb::None, 64);
    }
    l.look_again(&[7; 16]);
    assert!(l.thumbs.peek(&theirs).is_none() && !l.failed.contains(&theirs));
    assert!(l.thumbs.peek(&other).is_some() && l.failed.contains(&other));
}
