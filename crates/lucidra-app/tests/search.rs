// SPDX-License-Identifier: GPL-3.0-or-later
//! Search (docs/specs/search.md): the state's side of AC-SR-1, AC-SR-5, AC-SR-6 (the page, Esc,
//! the order of the results, stale answers, the empty states) and the goldens of AC-SR-7: the
//! results, the zero state and a token query in Daylight, Sapphire and OLED, English (LTR) and
//! Arabic (RTL), at 1280 x 800. `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (then look at every
//! one). Files: `fixtures/search-<name>-<theme>-<dir>@1x.png`.
mod common;

use std::time::Duration;

use lucidra_app::app::{Message, State};
use lucidra_app::library::{From, Inbox, Msg, Open, Which};
use lucidra_app::route::Route;
use lucidra_core::settings::Settings;
use lucidra_library::search::worker::Found;
use lucidra_library::{Catalog, Event, Kind, Progress};

use common::goldens::{self, SIZE, TODAY, fill};

/// A few years of days of ten photos; every 9th is ultrawide, every 7th a film, every 13th a song.
fn catalog(n: usize) -> Catalog {
    let mut cat = common::catalog(n);
    let mut day = TODAY;
    for (i, it) in cat.items.iter_mut().enumerate() {
        if i % 10 == 0 && i > 0 {
            day -= [1, 3, 9, 22, 41, 6, 15, 30][i / 10 % 8];
        }
        it.date = day * 86_400 + 3600 * (9 + (i % 10) as i64);
        if i % 9 == 0 {
            (it.width, it.height) = (3440, 1440);
        }
        if i % 7 == 3 {
            it.kind = Kind::Video;
            it.duration_ms = 42_000;
        }
    }
    cat
}

fn state(n: usize) -> State {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    fill(&mut s, catalog(n), false);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    s
}

/// Types `text` and answers it with `items` (newest first, as the search thread sends them).
fn search(s: &mut State, text: &str, items: Vec<u32>, complete: bool) {
    let _ = s.update(Message::Search(text.into()));
    let generation = s.library.hits.generation;
    answer(s, generation, items, complete);
}

fn answer(s: &mut State, generation: u64, items: Vec<u32>, complete: bool) {
    let found = Found {
        generation,
        items,
        complete,
        millis: 12,
        failed: false,
    };
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Found(found)))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

fn every(n: u32, of: u32) -> Vec<u32> {
    (0..of).filter(|i| i % n == 0).collect()
}

/// AC-SR-1: typing shows the Search page (its grid is the results); Esc ends it and the page it
/// came from is back, scrolled where it was.
#[test]
fn ac_sr_1_a_query_shows_the_results_and_esc_brings_the_page_back_where_it_was() {
    let mut s = state(600);
    let width = lucidra_app::view::library::grid_width(s.content_width(), true).floor();
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        1200.0,
        700.0,
        width,
    )));
    assert_eq!(s.shown_grid(), Some(Which::Timeline));
    search(&mut s, "wadi", every(5, 600), true);
    assert_eq!(s.shown_grid(), Some(Which::Search));
    assert_eq!(s.library.items_of(Which::Search).len(), 120);
    assert_eq!(s.route(), Route::Timeline, "the route did not change");
    let _ = s.update(Message::Escape);
    assert!(s.search.is_empty());
    assert_eq!(s.shown_grid(), Some(Which::Timeline));
    assert_eq!(s.library.scroll[&Which::Timeline].0, 1200.0);
    assert!(s.library.items_of(Which::Search).is_empty());
    // clearing the field does the same
    search(&mut s, "wadi", every(5, 600), true);
    let _ = s.update(Message::Search(String::new()));
    assert_eq!(s.shown_grid(), Some(Which::Timeline));
}

/// AC-SR-1: Esc in the field (its own key press comes as "captured") ends the search too, and a
/// click on a sidebar page leaves it, for the page it is on as for another.
#[test]
fn ac_sr_1_esc_in_the_field_and_the_sidebar_end_the_search() {
    let mut s = state(100);
    search(&mut s, "x", every(2, 100), true);
    let _ = s.update(Message::EscapeCaptured);
    assert!(s.search.is_empty() && s.shown_grid() == Some(Which::Timeline));
    search(&mut s, "x", every(2, 100), true);
    let _ = s.update(Message::Go(Route::Timeline));
    assert!(s.search.is_empty() && s.shown_grid() == Some(Which::Timeline));
    search(&mut s, "x", every(2, 100), true);
    let _ = s.update(Message::Go(Route::Folders));
    assert!(s.search.is_empty());
    assert_eq!(s.route(), Route::Folders);
}

/// AC-SR-1: a result opens in the Viewer with the results as the order (and a song plays the
/// results' songs from it).
#[test]
fn ac_sr_1_a_result_opens_with_the_results_as_the_order() {
    let mut s = state(100);
    let cat = s.library.catalog.clone().unwrap();
    let images: Vec<u32> = (0..100u32)
        .filter(|i| cat.items[*i as usize].kind == Kind::Image)
        .collect();
    let items = vec![images[9], images[3], images[40], images[1]];
    search(&mut s, "x", items.clone(), true);
    let id = cat.items[items[2] as usize].id;
    let (_, fx) = s.library.update(
        Msg::Open(items[2], id, From::Search),
        &mut s.settings.library,
    );
    let Some(Open::Photos(paths, at)) = fx.open else {
        panic!("{:?}", fx.open)
    };
    let want: Vec<_> = items.iter().filter_map(|i| cat.path(*i)).collect();
    assert_eq!((paths, at), (want, 2));
    // the grid opens its tiles with that order
    let film = (0..100u32)
        .find(|i| cat.items[*i as usize].kind == Kind::Video)
        .unwrap();
    let (_, fx) = s.library.update(
        Msg::Open(film, cat.items[film as usize].id, From::Search),
        &mut s.settings.library,
    );
    assert!(matches!(fx.open, Some(Open::Video(_))));
}

/// AC-SR-5: an answer of an older question is dropped; the first page shows while the rest is
/// counted ("300+ results") and the whole answer replaces it; the grid starts at its top for a
/// new query but a catalog that reloads under the same query keeps the offset.
#[test]
fn ac_sr_5_stale_answers_are_dropped_and_the_first_page_shows_while_counting() {
    let mut s = state(600);
    let _ = s.update(Message::Search("wa".into()));
    let old = s.library.hits.generation;
    let _ = s.update(Message::Search("wadi".into()));
    assert!(s.library.hits.generation > old);
    answer(&mut s, old, every(2, 600), true);
    assert!(s.library.hits.is_empty(), "a stale answer shows nothing");
    let now = s.library.hits.generation;
    answer(&mut s, now, every(5, 600), false);
    assert_eq!(s.shown_grid(), Some(Which::Search));
    let s_en = lucidra_app::i18n::s();
    assert_eq!(
        lucidra_app::view::search::count(&s.library.hits, s_en),
        "120+ results"
    );
    let now = s.library.hits.generation;
    answer(&mut s, now, every(3, 600), true);
    assert_eq!(
        lucidra_app::view::search::count(&s.library.hits, s_en),
        "200 results · 12 ms"
    );
    // a new catalog (the library is indexing) asks again; the answer to the old question is stale
    let before = s.library.hits.generation;
    let cat = catalog(600);
    s.library.show(cat);
    assert!(s.library.hits.generation > before);
    answer(&mut s, before, Vec::new(), true);
    assert_eq!(s.library.items_of(Which::Search).len(), 200);
}

/// AC-SR-6: no result is the kit's empty state with the query and "Clear search"; a library that
/// is still indexing says so; with no library the field says there is nothing to search yet and
/// typing opens nothing.
#[test]
fn ac_sr_6_nothing_found_says_so_with_a_way_back_and_indexing_and_no_library_are_told() {
    let mut s = state(100);
    search(&mut s, "zzzz", Vec::new(), true);
    assert_eq!(s.shown_grid(), None);
    assert!(s.searching());
    s.library.hits.retitle(lucidra_app::i18n::s());
    assert_eq!(
        s.library.hits.headline,
        "No results for \u{2068}zzzz\u{2069}"
    );
    // (the long query is quoted short)
    search(&mut s, &"x".repeat(500), Vec::new(), true);
    s.library.hits.retitle(lucidra_app::i18n::s());
    assert!(s.library.hits.headline.chars().count() < 80);
    // Clear search = the field emptied
    let _ = s.update(Message::Search(String::new()));
    assert!(!s.searching() && s.shown_grid() == Some(Which::Timeline));
    // indexing: results are what is indexed
    s.library.progress = Some(Progress {
        root: 1,
        of: 1,
        done_roots: 0,
        found: 10,
        done: 5,
        changed: 0,
        walked: false,
        paused: false,
    });
    search(&mut s, "zzzz", Vec::new(), true);
    let _ = lucidra_app::view::view(&s);
    // no library
    let mut e = State::new(Settings::default());
    e.window_size = SIZE;
    e.library.show(Catalog::default());
    let _ = e.update(Message::Search("wadi".into()));
    assert!(!e.searching(), "nothing to search: no results page");
    let _ = lucidra_app::view::view(&e);
}

/// AC-SR-5: a catalog that comes under a search maps the matches by asset id: a smaller one
/// neither panics the grid nor shows files that are gone.
#[test]
fn ac_sr_5_a_smaller_catalog_under_a_search_does_not_panic_and_keeps_the_matches() {
    let mut s = state(600);
    search(&mut s, "wadi", every(5, 600), true);
    assert_eq!(s.shown_grid(), Some(Which::Search));
    let ids = |s: &State| {
        s.library
            .items_of(Which::Search)
            .iter()
            .map(|&i| s.library.catalog.as_ref().unwrap().items[i as usize].id)
            .collect::<Vec<_>>()
    };
    // a rescan removed files: the new catalog is smaller, the answer to the re-asked query is not here yet
    s.library.show(catalog(100));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = lucidra_kit::testing::render_rgba_in(
        || lucidra_app::view::view(&s),
        goldens::SIZE,
        1.0,
        lucidra_kit::testing::ThemeId::Daylight.theme(),
        lucidra_kit::testing::Direction::Ltr,
    );
    // (the matches that are still in the library stay)
    assert_eq!(ids(&s).len(), 20);
}

/// AC-SR-5: a renumbered catalog leaves the results on the same files.
#[test]
fn ac_sr_5_a_renumbered_catalog_keeps_the_results_on_the_same_files() {
    let mut s = state(600);
    search(&mut s, "wadi", vec![0, 1, 2], true);
    let before: Vec<_> = s
        .library
        .items_of(Which::Search)
        .iter()
        .map(|&i| s.library.catalog.as_ref().unwrap().items[i as usize].id)
        .collect();
    let mut cat = catalog(600);
    cat.items.rotate_left(1);
    s.library.show(cat);
    let after: Vec<_> = s
        .library
        .items_of(Which::Search)
        .iter()
        .map(|&i| s.library.catalog.as_ref().unwrap().items[i as usize].id)
        .collect();
    assert_eq!(
        before, after,
        "results point at other files until the new answer comes"
    );
}

/// AC-SR-6: a query that could not be answered is a quiet error line, not "No results"; asking
/// again clears it.
#[test]
fn ac_sr_6_a_failed_query_is_not_the_zero_state() {
    let mut s = state(100);
    let _ = s.update(Message::Search("wadi".into()));
    let generation = s.library.hits.generation;
    let failed = Found {
        generation,
        items: Vec::new(),
        complete: true,
        millis: 1,
        failed: true,
    };
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Found(
        failed,
    )))));
    assert!(s.library.hits.failed && s.searching());
    let _ = lucidra_app::view::view(&s);
    let _ = s.update(Message::Search("wadi rum".into()));
    assert!(!s.library.hits.failed, "a new question starts clean");
}

/// Owner review: the heading is made once per query and language, not with every update.
#[test]
fn review_retitle_does_not_rebuild_an_unchanged_heading() {
    let mut s = state(100);
    search(&mut s, "wadi", Vec::new(), true);
    let en = lucidra_app::i18n::s();
    s.library.hits.retitle(en);
    let first = s.library.hits.headline.as_ptr();
    s.library.hits.retitle(en);
    assert_eq!(first, s.library.hits.headline.as_ptr());
}

// ---- goldens (AC-SR-7) ----

fn check(name: &str, prepare: impl Fn(&mut State)) {
    goldens::check("search", "search", name, || state(900), prepare);
}

/// The results: every 4th of 900 items, a query of words.
#[test]
fn ac_sr_7_golden_results() {
    check("results", |s| search(s, "wadi rum", every(4, 900), true));
}

/// Nothing found.
#[test]
fn ac_sr_7_golden_zero() {
    check("zero", |s| {
        search(s, "wadi rum year:2019", Vec::new(), true)
    });
}

/// A query of tokens: the ultrawide photos.
#[test]
fn ac_sr_7_golden_tokens() {
    check("tokens", |s| {
        search(s, "is:ultrawide year:2026 -type:video", every(9, 900), true)
    });
}
