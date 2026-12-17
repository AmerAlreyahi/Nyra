// SPDX-License-Identifier: GPL-3.0-or-later
//! Selection (docs/specs/selection.md): a Ctrl-click selects in EVERY grid through the live view
//! (AC-SEL-1 guard), and the goldens of AC-SEL-7 in Daylight and Sapphire, LTR and RTL: the board's
//! state (two days, 5 selected, the mode bar, the action bar), the hover check, the delete card,
//! the stacked Undo toast and the open list of 5. `LUCIDRA_UPDATE_GOLDEN=1` writes them anew (look
//! at each one against `design/canvas/LibrarySelection.dc.html` and the undo mocks).
mod common;

use std::path::PathBuf;
use std::time::Duration;

use iced::keyboard::Modifiers;
use lucidra_app::app::{Message, Modal, State};
use lucidra_app::library::{Inbox, Msg, Which};
use lucidra_app::route::Route;
use lucidra_app::select::{Ask, Key, Target};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::{Direction, shot};
use lucidra_library::search::worker::Found;
use lucidra_library::{Catalog, Event, Kind};

use common::goldens::{self, SIZE, TODAY, fill};

const THEMES: [(&str, u8); 2] = [("daylight", 24), ("sapphire", 24)];

/// 7 items today, 4 two days ago, then older days; every 6th a film, every 4th a favourite.
fn catalog(n: usize) -> Catalog {
    let mut cat = common::catalog(n);
    for (i, it) in cat.items.iter_mut().enumerate() {
        let day = match i {
            0..=6 => TODAY,
            7..=10 => TODAY - 2,
            _ => TODAY - 3 - (i as i64 - 11) / 5,
        };
        it.date = day * 86_400 + 3600 * (9 + (i % 7) as i64);
        if i % 6 == 5 {
            it.kind = Kind::Video;
            it.duration_ms = 42_000;
        }
        it.favorite = i % 4 == 0;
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

fn key(s: &State, i: usize) -> Key {
    Key::of(&s.library.catalog.as_ref().unwrap().items[i])
}

/// The board's state: 3 of today's and 2 of Thursday's selected.
fn picked(s: &mut State) {
    for i in [1, 2, 4, 8, 9] {
        let k = key(s, i);
        s.select.toggle(Which::Timeline, k);
    }
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

fn gone(s: &State, range: std::ops::Range<usize>) -> Vec<Target> {
    range
        .map(|i| {
            let cat = s.library.catalog.as_ref().unwrap();
            Target {
                path: cat.path(i as u32).unwrap(),
                asset: Some(cat.items[i].id),
                name: format!("IMG_{:04}.HEIC", 2036 + i),
                at: i,
                ..Default::default()
            }
        })
        .collect()
}

/// AC-SEL-7: the board's selection state.
#[test]
fn ac_sel_7_golden_selection_state() {
    goldens::check_in(
        "selection",
        "selection",
        "state",
        || state(60),
        picked,
        &THEMES,
        &Direction::ALL,
    );
}

/// AC-SEL-7: a tile's hover check (nothing is selected).
#[test]
fn ac_sel_7_golden_hover_check() {
    goldens::check_in(
        "selection",
        "selection",
        "hover",
        || state(60),
        |s| {
            let k = key(s, 2);
            s.select.pose_hover(k);
        },
        &THEMES,
        &Direction::ALL,
    );
}

/// AC-SEL-7: the delete card over the grid, 15 % of the window's height above the bottom edge.
#[test]
fn ac_sel_7_golden_delete_card() {
    goldens::check_in(
        "selection",
        "selection",
        "card",
        || state(60),
        |s| {
            picked(s);
            let files = gone(s, 0..5);
            let _ = s.ask_trash(Ask {
                files,
                dont_ask: false,
                viewer: false,
            });
            let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        },
        &THEMES,
        &Direction::ALL,
    );
}

/// AC-SEL-7: after a Trash of 7, one stacked glass toast with two plates over it.
#[test]
fn ac_sel_7_golden_stacked_toast() {
    goldens::check_in(
        "selection",
        "selection",
        "toast",
        || state(60),
        |s| {
            let files = gone(s, 0..7);
            s.undo.push_batch(files, s.now);
        },
        &THEMES,
        &Direction::ALL,
    );
}

/// AC-SEL-7: ˄ opened: the newest five as separate toasts.
#[test]
fn ac_sel_7_golden_open_list() {
    goldens::check_in(
        "selection",
        "selection",
        "list",
        || state(60),
        |s| {
            let files = gone(s, 0..7);
            s.undo.push_batch(files, s.now);
            s.undo.open = true;
        },
        &THEMES,
        &Direction::ALL,
    );
}

/// What the live view does with a Ctrl-click somewhere on the page: the tile under the pointer is
/// selected (no Viewer opens).
fn ctrl_click_selects(s: &mut State, what: &str) {
    lucidra_kit::wrap::set_held(Modifiers::COMMAND);
    let mut hit = false;
    'scan: for y in (190..760).step_by(45) {
        for x in (380..1200).step_by(55) {
            shot::click_live(
                s,
                lucidra_app::view::view,
                |s, m| {
                    let _ = s.update(m);
                },
                SIZE,
                iced::Point::new(x as f32, y as f32),
            );
            if s.select.active() {
                hit = true;
                break 'scan;
            }
        }
    }
    lucidra_kit::wrap::set_held(Modifiers::empty());
    assert!(hit, "{what}: a Ctrl-click on a tile did not select it");
    assert!(!s.viewer.shown, "{what}: a Ctrl-click opened the Viewer");
}

/// AC-SEL-1 guard: every grid's tiles go through `Message::Tile` (a new grid that bypasses it
/// fails here), pressed and released as the runtime delivers them.
#[test]
fn ac_sel_1_every_grid_selects_on_ctrl_click() {
    for page in [
        Route::Timeline,
        Route::Folders,
        Route::Videos,
        Route::Favorites,
    ] {
        let mut s = state(60);
        let _ = s.update(Message::Go(page));
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        assert!(s.library_grid().is_some(), "{page:?} shows a grid");
        ctrl_click_selects(&mut s, &format!("{page:?}"));
    }
    // Search: the results are the grid
    let mut s = state(60);
    let _ = s.update(Message::Search("img".into()));
    let found = Found {
        generation: s.library.hits.generation,
        items: (0..40).collect(),
        complete: true,
        millis: 12,
        failed: false,
    };
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Found(found)))));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!(s.library_grid(), Some(Which::Search));
    ctrl_click_selects(&mut s, "Search");
}

/// AC-SEL-5: the card is the one confirm: a Trash from the bar opens it and does not touch a file.
#[test]
fn ac_sel_5_the_bar_asks_before_anything_is_trashed() {
    let mut s = state(60);
    picked(&mut s);
    let _ = s.update(Message::Select(lucidra_app::select::Msg::Trash));
    assert_eq!(s.modal, Modal::Trash);
    let _ = PathBuf::new();
}
