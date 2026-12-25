// SPDX-License-Identifier: GPL-3.0-or-later

use lucidra_core::remote;
use lucidra_core::settings::Settings;
use lucidra_core::settings_servers::{Server, ServerKind};
use lucidra_library::{Catalog, Kind};

use super::*;
use crate::app::Message;
use crate::context::{self, Place};
use crate::library::{Msg, Which};
use crate::music_filter::fixture;
use crate::route::Route;

const S: Source = [1; 16];

/// The fixture's items as photos, the last four of them on a server, the first one there too.
fn catalog(kind: Kind) -> Catalog {
    let mut cat = fixture::catalog();
    let mut root = cat.roots[0].clone();
    let music = kind == Kind::Audio;
    root.path = if music {
        remote::music_root(&S)
    } else {
        remote::root(&S)
    };
    root.id = 2;
    cat.roots.push(root);
    let at = cat.dirs.len() as u32;
    let mut dir = cat.dirs[0].clone();
    (dir.root, dir.items, dir.children) = (1, vec![], vec![]);
    cat.dirs.push(dir);
    cat.root_dirs.push(at);
    let n = cat.items.len();
    for (i, it) in cat.items.iter_mut().enumerate() {
        it.kind = kind;
        if i >= n - 4 {
            it.dir = at;
        }
    }
    cat.both = vec![(0, 1)];
    if !music {
        cat.songs.clear();
        cat.timeline = (0..n as u32).collect();
    }
    cat
}

fn state(kind: Kind) -> State {
    let mut s = State::new(Settings::default());
    s.settings.servers = vec![Server {
        kind: if kind == Kind::Audio {
            ServerKind::Music
        } else {
            ServerKind::Immich
        },
        address: "https://photos.example.com".into(),
        source: "01".repeat(16),
        started: true,
        shown: true,
        ..Server::default()
    }];
    s.library.show(catalog(kind));
    s
}

fn pick(s: &mut State, shelf: Shelf, o: Origin) {
    let _ = s.update(Message::Library(Msg::Origin(shelf, o)));
}

fn counts(s: &State, shelf: Shelf) -> Vec<(Origin, String)> {
    let lines = s.origin_lines(shelf).into_iter();
    lines.map(|l| (l.origin, l.count)).collect()
}

/// AC-SF-1, AC-SF-2, AC-SF-3: one list, a file that is on both sides under both.
#[test]
fn ac_sf_2_a_photo_on_both_sides_is_on_each() {
    let mut s = state(Kind::Image);
    let n = s.library.order.len();
    let of = |n: usize| n.to_string();
    let want = [
        (Origin::All, of(n)),
        (Origin::Here, of(n - 4)),
        (Origin::Server(S), of(5)),
    ];
    assert_eq!(counts(&s, Shelf::Media), want);
    pick(&mut s, Shelf::Media, Origin::Server(S));
    assert_eq!(s.library.items_of(Which::Timeline).len(), 5);
    assert!(s.library.items_of(Which::Timeline).contains(&0));
    pick(&mut s, Shelf::Media, Origin::Here);
    assert_eq!(s.library.items_of(Which::Timeline).len(), n - 4);
    // (the layout is the filter's, not the one kept from before)
    let here = s.library.layout(
        Which::Timeline,
        900.0,
        lucidra_core::settings::GridLayout::Justified,
    );
    pick(&mut s, Shelf::Media, Origin::All);
    let all = s.library.layout(
        Which::Timeline,
        900.0,
        lucidra_core::settings::GridLayout::Justified,
    );
    assert!(!std::rc::Rc::ptr_eq(&here, &all));
}

/// AC-SF-3: Videos and Favorites follow the same pick.
#[test]
fn ac_sf_3_videos_and_favorites_share_the_pick() {
    let mut s = state(Kind::Video);
    let all = s.library.videos.order.len();
    pick(&mut s, Shelf::Media, Origin::Server(S));
    assert_eq!(
        (
            s.library.videos.order.len(),
            s.library.favorites.order.len()
        ),
        (5, 0)
    );
    pick(&mut s, Shelf::Media, Origin::All);
    assert_eq!(s.library.videos.order.len(), all);
}

/// AC-SF-3: Music's own pick, with its other chips.
#[test]
fn ac_sf_3_music_has_its_own() {
    let mut s = state(Kind::Audio);
    let cat = s.library.catalog.clone().unwrap();
    assert_eq!(
        s.origins(Shelf::Media).count(),
        0,
        "a music server has no photos"
    );
    pick(&mut s, Shelf::Music, Origin::Server(S));
    assert_eq!(s.library.origin(Shelf::Media), Origin::All);
    let mut f = s.library.music.filter.clone();
    assert!(!f.is_empty());
    assert_eq!(crate::music_filter::apply(&f, &cat).len(), 5);
    assert_eq!(
        f.without(crate::music_filter::Field::Artist).origin,
        f.origin
    );
    f.words = "no such song".into();
    assert_eq!(crate::music_filter::apply(&f, &cat).len(), 0);
}

/// AC-SF-1: the button's list, and none without a server.
#[test]
fn ac_sf_1_the_list() {
    let mut s = state(Kind::Image);
    let rows = context::rows(&Place::Origin(Shelf::Media), &s);
    assert_eq!(
        rows.iter().map(|r| r.checked).collect::<Vec<_>>(),
        [true, false, false]
    );
    let _ = s.update(Message::Go(Route::Timeline));
    let at = iced::Rectangle::new(iced::Point::new(300.0, 100.0), iced::Size::new(120.0, 32.0));
    let _ = s.update(Message::OriginMenuAt(Shelf::Media, Some(at)));
    let _ = s.update(Message::Ctx(context::Msg::Pick(2)));
    assert_eq!(s.library.origin(Shelf::Media), Origin::Server(S));
    s.settings.servers.clear();
    assert!(context::rows(&Place::Origin(Shelf::Media), &s).is_empty());
}

/// AC-SF-4: the server goes, and the pick with it.
#[test]
fn ac_sf_4_a_server_that_goes_takes_the_pick_with_it() {
    let mut s = state(Kind::Image);
    pick(&mut s, Shelf::Media, Origin::Server(S));
    s.library.show(fixture::catalog());
    assert_eq!(s.library.origin(Shelf::Media), Origin::All);
}

/// AC-SF-6: 100,000 items are filtered within a frame (a debug build has room for ten).
#[test]
fn ac_sf_6_a_large_library() {
    let mut s = state(Kind::Image);
    let mut cat = catalog(Kind::Image);
    let few = cat.items.clone();
    cat.items = few.iter().cycle().take(100_000).cloned().collect();
    cat.timeline = (0..100_000).collect();
    s.library.show(cat);
    let took = (0..3).map(|_| {
        pick(&mut s, Shelf::Media, Origin::All);
        let t = std::time::Instant::now();
        pick(&mut s, Shelf::Media, Origin::Server(S));
        t.elapsed()
    });
    let took = took.min().unwrap();
    let most = if cfg!(debug_assertions) { 160 } else { 16 };
    assert!(took.as_millis() <= most, "{took:?}");
}
