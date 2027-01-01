// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_library::catalog::{Catalog, Dir, Item};
use lucidra_library::db::Root;

use super::*;
use crate::app::{Message, State};
use crate::context::{self, Action, Place};
use crate::route::Route;

/// Two episodes of one series (a season each), a film, and a video that is none.
fn catalog() -> Catalog {
    let item = |n: u8, name: &str| Item {
        id: [n; 32],
        kind: Kind::Video,
        dir: 0,
        name: std::ffi::OsString::from(name).into(),
        size: 1,
        width: 0,
        height: 0,
        date: i64::from(n),
        modified: i64::from(n),
        duration_ms: 3_600_000,
        favorite: n == 3,
        file: u64::from(n),
    };
    let film = |item, title: &str, episode| Film {
        item,
        title: title.into(),
        episode,
        ..Film::default()
    };
    Catalog {
        roots: vec![Root {
            id: 1,
            path: "/v".into(),
            added_at: 0,
            last_scan_at: None,
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: "".into(),
            children: vec![],
            items: vec![0, 1, 2, 3],
            total: 4,
            bytes: 4,
        }],
        items: vec![
            item(1, "a.mkv"),
            item(2, "b.mkv"),
            item(3, "c.mkv"),
            item(4, "clip.mp4"),
        ],
        timeline: vec![3],
        films: vec![
            film(0, "night shift", Some((1, 1))),
            film(1, "Night Shift", Some((2, 1))),
            film(2, "The Long Coast", None),
        ],
        videos: 4,
        ..Catalog::default()
    }
}

fn state() -> State {
    let mut s = State::new(Default::default());
    s.library.show(catalog());
    let _ = s.update(Message::Go(Route::Films));
    s
}

fn send(s: &mut State, m: FilmMsg) {
    let _ = s.update(Message::Library(Msg::Films(m)));
}

/// AC-FM-3, AC-FM-4: a series once, a film apart; Videos and its count without them, Favorites with them.
#[test]
fn ac_fm_4_what_the_pages_list() {
    let mut s = state();
    let series = |s: &State| {
        s.library
            .films
            .shown()
            .map(|e| e.series)
            .collect::<Vec<_>>()
    };
    assert_eq!(series(&s), [true, false]);
    assert!(s.library.films.both());
    send(&mut s, FilmMsg::Kind(Kinds::Films));
    assert_eq!(series(&s), [false]);
    assert_eq!(s.library.videos.order, [3]);
    assert_eq!((&*s.library.counts[3], &*s.library.counts[5]), ("1", "2"));
    assert_eq!(s.library.favorites.order, [2]);
}

/// AC-FM-5: a series opens on the season to go on with; a catalog that comes in between keeps it; its last
/// episode gone, the page is the list again.
#[test]
fn ac_fm_5_a_series() {
    let mut s = state();
    let mut cat = catalog();
    cat.films[0].seen = true;
    s.library.show(cat);
    send(&mut s, FilmMsg::Open("Night Shift".into()));
    assert_eq!(
        (s.library.films.season, s.library.films.names.len()),
        (2, 2)
    );
    let mut cat = catalog();
    cat.films.remove(1);
    s.library.show(cat);
    assert_eq!(s.library.films.season, 1);
    let mut cat = catalog();
    cat.films.drain(..2);
    s.library.show(cat);
    assert!(s.library.films.open.is_none());
    // (its page's own row in the sidebar: back to the list)
    s.library.show(catalog());
    send(&mut s, FilmMsg::Open("Night Shift".into()));
    let _ = s.update(Message::Go(Route::Films));
    assert!(s.library.films.open.is_none());
    send(&mut s, FilmMsg::Open("nobody".into()));
    assert!(s.library.films.open.is_none());
}

/// AC-FM-5: what was left half way, by the list of places; not what is past its end, nor what is no film.
#[test]
fn ac_fm_5_going_on() {
    let mut s = state();
    let at = |path: &str, at| Resume {
        path: path.into(),
        at,
    };
    s.settings.video.resume = vec![
        at("/v/clip.mp4", 60.0),
        at("/v/c.mkv", 1800.0),
        at("/v/a.mkv", 9999.0),
    ];
    let _ = s.update(Message::Focus(true));
    let going = Going {
        film: 2,
        share: 0.5,
        left: 30,
    };
    assert_eq!(s.library.films.going, [going]);
    // (its picture is asked for, with the posters)
    assert_eq!(s.library.film_pictures(900.0, 600.0), [2, 0, 2]);
}

/// AC-FM-2: the menus say it, and tell the library.
#[test]
fn ac_fm_2_the_users_word() {
    let mut s = state();
    let place = |item: u32| Place::Tile {
        item,
        id: [item as u8 + 1; 32],
        file: u64::from(item) + 1,
        from: From::Timeline,
    };
    let has = |s: &State, item, a| context::rows(&place(item), s).iter().any(|r| r.action == a);
    assert!(has(&s, 3, Action::IsFilm) && !has(&s, 3, Action::NotFilm));
    assert!(
        has(&s, 2, Action::NotFilm) && has(&s, 2, Action::Watched) && !has(&s, 2, Action::IsFilm)
    );
    let mut pick = |place: Place, action| {
        let _ = s.update(Message::Ctx(context::Msg::Open(
            place.clone(),
            iced::Point::ORIGIN,
            false,
        )));
        let at = context::rows(&place, &s)
            .iter()
            .position(|r| r.action == action)
            .unwrap();
        let _ = s.update(Message::Ctx(context::Msg::Pick(at)));
    };
    pick(place(2), Action::NotFilm);
    pick(place(2), Action::Watched);
    let folder = Place::Folder {
        dir: 0,
        path: "/v".into(),
    };
    pick(folder, Action::FilmFolder);
    s.library.film_seen(std::path::Path::new("/v/c.mkv"));
    s.library.film_seen(std::path::Path::new("/v/clip.mp4"));
    let sent = s.library.sent_cmds();
    let want = [
        Cmd::Film(vec![[3; 32]], false),
        Cmd::Seen([3; 32], true),
        Cmd::FilmFolder("/v".into(), true),
        Cmd::Seen([3; 32], true),
    ];
    assert_eq!(sent[sent.len() - 4..], want);
}

/// AC-FM-5: a film that ends is watched, though its last picture still shows.
#[test]
fn ac_fm_5_a_film_that_ends_is_watched() {
    let mut s = state();
    s.video.path = Some("/v/c.mkv".into());
    (s.video.shown, s.video.loaded) = (true, true);
    let _ = s.update(Message::Video(crate::video::Msg::Engine(
        lucidra_player::video::VideoEvent::Ended,
    )));
    assert_eq!(
        s.library.sent_cmds().last(),
        Some(&Cmd::Seen([3; 32], true))
    );
}

/// AC-FM-6: what is drawn is what is near the screen, whatever the size.
#[test]
fn ac_fm_6_only_the_rows_near_the_screen() {
    for (width, going) in [(1.0, false), (320.0, true), (924.0, true), (3800.0, false)] {
        let p = Plan::of(width, going);
        let n = 10_000;
        let rows = p.rows(0.0, 800.0, n);
        assert!(
            rows.start == 0 && rows.len() as f32 * p.pitch() < 3.0 * 800.0 + 2.0 * p.pitch(),
            "{width}"
        );
        let end = p.rows(1e9, 800.0, n);
        assert_eq!(end.end, n.div_ceil(p.cols));
        assert_eq!(p.rows(0.0, 800.0, 0), 0..0);
    }
}
