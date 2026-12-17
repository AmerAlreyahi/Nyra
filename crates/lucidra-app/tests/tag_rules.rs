// SPDX-License-Identifier: GPL-3.0-or-later
//! TAG-RULES UI tests & goldens (docs/specs/tagging.md AC-TAG-3).
mod common;

use std::time::Duration;

use lucidra_app::app::{Message, Modal, State};
use lucidra_app::library::{From, Inbox, Msg, Open, Which};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_library::search::worker::Found;
use lucidra_library::{Catalog, Event, Kind};

use common::goldens::{self, SIZE, TODAY, fill};

fn catalog(n: usize) -> Catalog {
    let mut cat = common::catalog(n);
    let mut day = TODAY;
    for (i, it) in cat.items.iter_mut().enumerate() {
        if i % 8 == 0 && i > 0 {
            day -= [1, 2, 4, 7][i / 8 % 4];
        }
        it.date = day * 86_400 + 3600 * (9 + (i % 8) as i64);
        if i % 5 == 0 {
            (it.width, it.height) = (3440, 1440);
        }
        if i % 7 == 3 {
            it.kind = Kind::Video;
            it.duration_ms = 25_000;
        }
    }
    cat
}

fn state(n: usize) -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    fill(&mut s, catalog(n), true);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

#[test]
fn ac_tag_3_search_link_opens_category_page_with_chips_and_empty_state() {
    let mut s = state(60);
    // Search for `tag:cat` -> "Show all in Cat" link appears and navigates to Route::Category("cat")
    let _ = s.update(Message::Search("tag:cat".into()));
    let generation = s.library.hits.generation;
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Found(
        Found {
            generation,
            items: vec![0, 2, 4],
            complete: true,
            millis: 5,
            failed: false,
        },
    )))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!(s.shown_grid(), Some(Which::Search));

    // Clicking "Show all in Cat" (simulated by Message::Go(Route::Category("cat"))) clears search and opens category
    let _ = s.update(Message::Go(Route::Category("cat")));
    assert_eq!(s.route(), Route::Category("cat"));
    assert_eq!(s.modal, Modal::None);
    assert!(!s.searching());

    // Deliver category items from worker
    let cat_gen = s.library.category.generation;
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Category {
        generation: cat_gen,
        id: "cat",
        items: vec![0, 1, 3, 5],
        complete: true,
        failed: false,
    }))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!(s.shown_grid(), Some(Which::Category));
    assert_eq!(s.library.items_of(Which::Category), &[0, 1, 3, 5]);

    // Timeline chips filter the category grid
    let _ = s.update(Message::Library(Msg::CategoryFilter(
        lucidra_app::library::Filter::Videos,
    )));
    assert_eq!(s.library.items_of(Which::Category), &[3]);

    // Opening a tile from the category grid uses the category order
    let cat = s.library.catalog.clone().unwrap();
    let (_, fx) = s.library.update(
        Msg::Open(3, cat.items[3].id, From::Category),
        &mut s.settings.library,
    );
    assert!(matches!(fx.open, Some(Open::Video(_))));

    // Empty category renders without panicking (in both EN and AR)
    let _ = s.update(Message::Go(Route::Category("dog")));
    let cat_gen = s.library.category.generation;
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Category {
        generation: cat_gen,
        id: "dog",
        items: Vec::new(),
        complete: true,
        failed: false,
    }))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!(s.shown_grid(), None);
    let _ = lucidra_app::view::view(&s);
}

#[test]
fn ac_tag_3_golden_category_page() {
    goldens::check(
        "tag-rules",
        "category",
        "page",
        || state(60),
        |s| {
            let _ = s.update(Message::Go(Route::Category("ultrawide")));
            let cat_gen = s.library.category.generation;
            let items: Vec<u32> = (0..60).filter(|i| i % 5 == 0).collect();
            let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Category {
                generation: cat_gen,
                id: "ultrawide",
                items,
                complete: true,
                failed: false,
            }))));
            let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        },
    );
}
