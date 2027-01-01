// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/selection.md AC-SEL-1..8: the selection's set, the press rules, the keys, the bars'
//! actions and the 100k budgets. The goldens and the every-grid click are in `tests/selection.rs`.
use std::path::PathBuf;
use std::time::Instant;

use iced::keyboard::{Key as K, Modifiers, key::Named};
use lucidra_core::settings::Settings;
use lucidra_library::db::Root;
use lucidra_library::{Catalog, Dir, Item, Kind};

use super::*;
use crate::app::{Message, State};
use crate::library::{From, Which};

/// `n` photos in /pics, newest first, 5 a day; the item `i` has asset id `i` and its own file key.
fn cat(n: usize) -> Catalog {
    let mut c = Catalog {
        roots: vec![Root {
            id: 1,
            path: PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: std::ffi::OsString::new(),
            children: vec![],
            items: vec![],
            total: n as u32,
            bytes: n as u64,
        }],
        images: n as u32,
        ..Catalog::default()
    };
    for i in 0..n {
        let mut id = [0u8; 32];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        c.items.push(Item {
            id,
            kind: Kind::Image,
            dir: 0,
            name: std::ffi::OsString::from(format!("IMG_{i:06}.jpg")).into_boxed_os_str(),
            size: 1,
            width: 400,
            height: 300,
            date: 20_400 * 86_400 + 43_200 - (i / 5) as i64 * 86_400 - (i % 5) as i64 * 60,
            modified: 20_400 * 86_400 + 43_200 - (i / 5) as i64 * 86_400 - (i % 5) as i64 * 60,
            duration_ms: 0,
            favorite: false,
            file: i as u64 + 1,
        });
        c.dirs[0].items.push(i as u32);
        c.timeline.push(i as u32);
    }
    c
}

fn state(n: usize) -> State {
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    s.library.show(cat(n));
    s
}

fn key(s: &State, i: u32) -> Key {
    Key::of(&s.library.catalog.as_ref().unwrap().items[i as usize])
}

fn press(s: &mut State, i: u32, mods: Modifiers) {
    lucidra_kit::wrap::set_held(mods);
    let k = key(s, i);
    let _ = s.update(Message::Tile(i, k, From::Timeline));
    lucidra_kit::wrap::set_held(Modifiers::empty());
}

/// AC-SEL-1: Ctrl/Cmd-click selects the tile and opens selection mode, and does not open the
/// Viewer; a plain click still opens the item; in the mode a plain click toggles; the last
/// deselect ends the mode.
#[test]
fn ac_sel_1_ctrl_click_starts_a_selection_and_plain_click_opens() {
    let mut s = state(10);
    press(&mut s, 3, Modifiers::COMMAND);
    assert!(s.select.active_in(Which::Timeline));
    assert!(s.select.has(&key(&s, 3)));
    assert!(!s.viewer.shown, "Ctrl-click never opens the Viewer");
    // in the mode a plain click toggles
    press(&mut s, 4, Modifiers::empty());
    assert_eq!(s.select.len(), 2);
    assert!(!s.viewer.shown);
    press(&mut s, 3, Modifiers::empty());
    press(&mut s, 4, Modifiers::empty());
    assert!(!s.select.active(), "the last deselect ends the mode");
    // a plain click on nothing selected opens
    press(&mut s, 5, Modifiers::empty());
    assert!(s.viewer.shown, "a plain click opens the item as before");
    assert!(!s.select.active());
}

/// AC-SEL-1 guard: the key is `(asset, file)`, so a file whose content another copy shares is
/// selected alone.
#[test]
fn ac_sel_1_twin_copies_select_alone() {
    let mut c = cat(3);
    c.items[2].id = c.items[1].id;
    let mut s = State::new(Settings::default());
    s.library.show(c);
    let (a, b) = (key(&s, 1), key(&s, 2));
    assert_eq!(a.asset, b.asset);
    assert_ne!(a, b);
    s.select.toggle(Which::Timeline, a);
    assert!(s.select.has(&a));
    assert!(!s.select.has(&b), "the twin is not selected");
}

/// AC-SEL-1 guard: a grid opens an item through `select::update` only.
#[test]
fn ac_sel_1_open_is_built_in_one_place() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut stack = vec![root];
    let mut bad = Vec::new();
    // (these handle the message or define it; none builds one for a grid)
    let handles = [
        "select/update.rs",
        "library/update.rs",
        "app/library_state.rs",
    ];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let name = p.to_string_lossy().replace('\\', "/");
            if !name.ends_with(".rs")
                || name.ends_with("_tests.rs")
                || handles.iter().any(|h| name.ends_with(h))
            {
                continue;
            }
            let src = std::fs::read_to_string(&p).unwrap();
            if ["library::Msg::Open(", "lm(Msg::Open(", "LibMsg::Open("]
                .iter()
                .any(|pat| src.contains(pat))
            {
                bad.push(name);
            }
        }
    }
    assert!(bad.is_empty(), "a grid opens an item on its own: {bad:?}");
}

/// AC-SEL-2: Shift-click selects every item between the anchor and the target, inclusive, in the
/// grid's order, across rows that were never built (100k: item 10 to item 90,000).
#[test]
fn ac_sel_2_range_crosses_unbuilt_rows() {
    let n = 100_000;
    let mut s = state(n);
    press(&mut s, 10, Modifiers::COMMAND);
    press(&mut s, 90_000, Modifiers::SHIFT);
    assert_eq!(s.select.len(), 89_991);
    assert!(s.select.has(&key(&s, 10)) && s.select.has(&key(&s, 90_000)));
    assert!(!s.select.has(&key(&s, 9)) && !s.select.has(&key(&s, 90_001)));
}

/// AC-SEL-2: Shift-click with nothing selected selects from the first tile.
#[test]
fn ac_sel_2_shift_click_with_nothing_selected_starts_at_the_first_tile() {
    let mut s = state(20);
    press(&mut s, 6, Modifiers::SHIFT);
    assert_eq!(s.select.len(), 7);
    assert!(s.select.has(&key(&s, 0)) && s.select.has(&key(&s, 6)));
}

/// AC-SEL-3: Select all takes every item of the shown grid, the bar counts it grouped, the day
/// counts follow, and Deselect day undoes one day.
#[test]
fn ac_sel_3_select_all_counts_by_day_and_deselect_day() {
    let mut s = state(12);
    let _ = s.update(Message::Select(Msg::All));
    assert_eq!(s.select.len(), 12);
    s.select.relabel(crate::i18n::s());
    assert_eq!(s.select.label(), "12 selected");
    let lib = &s.library;
    let counts = s.select.day_counts(
        lib.select_stamp(),
        Which::Timeline,
        lib.catalog.as_ref().unwrap(),
        lib.items_of(Which::Timeline),
        lib.sections_of(Which::Timeline).0,
    );
    assert_eq!(&*counts, &[5, 5, 2]);
    let _ = s.update(Message::Select(Msg::Day(0, false)));
    assert_eq!(s.select.len(), 7);
    let _ = s.update(Message::Select(Msg::Day(0, true)));
    assert_eq!(s.select.len(), 12);
    // grouped digits
    let mut big = state(12_480);
    let _ = big.update(Message::Select(Msg::All));
    big.select.relabel(crate::i18n::s());
    assert_eq!(big.select.label(), "12,480 selected");
}

/// AC-SEL-3: a filter chip change keeps only what is still shown, and the count follows; a route
/// change clears the selection.
#[test]
fn ac_sel_3_a_filter_drops_hidden_selections_and_a_route_change_clears() {
    let mut c = cat(10);
    for i in [2usize, 3] {
        c.items[i].kind = Kind::Video;
    }
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    s.library.show(c);
    let _ = s.update(Message::Select(Msg::All));
    assert_eq!(s.select.len(), 10);
    let _ = s.update(Message::Library(crate::library::Msg::Filter(
        crate::library::Filter::Photos,
    )));
    assert_eq!(s.select.len(), 8, "the two films are hidden: not selected");
    let _ = s.update(Message::Go(crate::route::Route::Folders));
    assert!(!s.select.active(), "a route change clears the selection");
}

/// AC-SEL-1: a new catalog keeps the selection (by key, not by index).
#[test]
fn ac_sel_1_a_new_catalog_keeps_the_selection() {
    let mut s = state(10);
    press(&mut s, 4, Modifiers::COMMAND);
    let k = key(&s, 4);
    // a scan lands: one more photo, newest, so every index moves
    let old = s.library.catalog.clone().unwrap();
    let mut c = cat(11);
    c.items[0].id = [9; 32];
    c.items[0].file = 99;
    for (i, it) in c.items.iter_mut().enumerate().skip(1) {
        *it = old.items[i - 1].clone();
    }
    for (i, it) in c.items.iter_mut().enumerate() {
        it.date = 20_400 * 86_400 - i as i64;
    }
    s.library.show(c);
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(s.select.has(&k), "still selected under its new index");
    assert_eq!(s.select.len(), 1);
}

/// AC-SEL-4: the keys of a focused tile.
#[test]
fn ac_sel_4_the_keys_of_a_focused_tile() {
    let key = |n: Named, m: Modifiers| Act::of(&K::Named(n), m);
    assert_eq!(
        key(Named::ArrowRight, Modifiers::empty()),
        Some(Act::Move {
            dx: 1,
            dy: 0,
            extend: false
        })
    );
    assert_eq!(
        key(Named::ArrowDown, Modifiers::SHIFT),
        Some(Act::Move {
            dx: 0,
            dy: 1,
            extend: true
        })
    );
    assert_eq!(key(Named::Space, Modifiers::empty()), Some(Act::Toggle));
    assert_eq!(key(Named::Enter, Modifiers::empty()), Some(Act::Open));
    assert_eq!(key(Named::Delete, Modifiers::empty()), Some(Act::Trash));
    assert_eq!(key(Named::Escape, Modifiers::empty()), Some(Act::Clear));
    // Ctrl+arrow is the player's (previous / next), not the tile's
    assert_eq!(key(Named::ArrowRight, Modifiers::COMMAND), None);
}

/// AC-SEL-4: ← and → follow the reading order (right to left, ← goes on); ↑ and ↓ move a row.
#[test]
fn ac_sel_4_arrows_follow_the_reading_order() {
    use crate::grid::Grid;
    let g = Grid::build(12, |_| 1.0, &[], 400.0, crate::library::FOLDER);
    // three columns of 154 px in 400 px: items 0 1 2 / 3 4 5 / ...
    let w = |dx, dy, rtl, k| super::keys::step(&g, k, dx, dy, rtl, 12);
    assert_eq!(w(1, 0, false, 4), Some(5));
    assert_eq!(w(-1, 0, false, 4), Some(3));
    assert_eq!(w(1, 0, true, 4), Some(3), "right to left: → goes back");
    assert_eq!(w(-1, 0, true, 4), Some(5), "← goes on");
    assert_eq!(w(-1, 0, false, 0), None);
    assert_eq!(w(1, 0, false, 11), None);
    let per = (0..12)
        .take_while(|&k| g.place(k).is_some_and(|p| p.1 == g.place(0).unwrap().1))
        .count() as u32;
    assert!(per > 1);
    assert_eq!(w(0, 1, false, 1), Some(1 + per));
    assert_eq!(w(0, -1, false, 1 + per), Some(1));
    assert_eq!(w(0, -1, false, 1), None);
}

/// AC-SEL-4 guard: a key the focused tile takes is captured, so it never reaches the player's
/// keys (`on_event` reads a captured key as not free).
#[test]
fn ac_sel_4_space_on_a_tile_does_not_pause() {
    use iced::advanced::clipboard;
    use iced_runtime::user_interface::{Cache, UserInterface};
    let mut s = state(10);
    s.library.today = 20_400;
    let size = iced::Size::new(1280.0, 800.0);
    let mut renderer = lucidra_kit::testing::shot::renderer();
    let mut cache = Cache::default();
    // Tab puts the focus on the first tile (the scope walks the stops)
    let space = iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
        key: K::Named(Named::Space),
        modified_key: K::Named(Named::Space),
        physical_key: iced::keyboard::key::Physical::Code(iced::keyboard::key::Code::Space),
        location: iced::keyboard::Location::Standard,
        modifiers: Modifiers::empty(),
        text: None,
        repeat: false,
    });
    // the keyboard's tile has the focus (Tab walks the sidebar's stops first; the arrows go
    // straight to a tile: it is the one with an id)
    let k0 = key(&s, 0);
    s.select.toggle(Which::Timeline, k0);
    let first = k0.tile_id();
    let mut ui = UserInterface::build(crate::view::view(&s), size, cache, &mut renderer);
    ui.operate(
        &renderer,
        &mut iced::advanced::widget::operation::focusable::focus(iced::widget::Id::from(first)),
    );
    cache = ui.into_cache();
    let mut seen = Vec::new();
    {
        let mut ui = UserInterface::build(crate::view::view(&s), size, cache, &mut renderer);
        let mut messages = Vec::new();
        let (_, statuses) = ui.update(
            &[space],
            iced::mouse::Cursor::Unavailable,
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        seen.push((statuses, messages));
    }
    let (statuses, messages) = &seen[0];
    assert_eq!(
        statuses[0],
        iced::event::Status::Captured,
        "the tile took Space"
    );
    assert!(
        messages
            .iter()
            .any(|m| matches!(m, Message::Select(Msg::Key(.., Act::Toggle)))),
        "Space toggles the tile: {messages:?}"
    );
}

/// AC-SEL-5: Move to Trash asks first (the one card, `prefs.trash`), "Don't ask again" skips the
/// card from then on, and Settings brings it back.
#[test]
fn ac_sel_5_the_card_asks_and_dont_ask_again_skips_it() {
    use crate::prefs::Msg as P;
    let mut s = state(6);
    press(&mut s, 1, Modifiers::COMMAND);
    press(&mut s, 2, Modifiers::COMMAND);
    let _ = s.update(Message::Select(Msg::Trash));
    assert_eq!(s.prefs.trash.as_ref().unwrap().ask.files.len(), 2);
    let _ = s.update(Message::Prefs(P::TrashTick(true)));
    let _ = s.update(Message::Prefs(P::TrashConfirm));
    assert!(s.prefs.trash.is_none());
    assert!(
        !s.settings.general.ask_trash,
        "Don't ask again is remembered"
    );
    // the next Trash goes straight through (no card)
    let _ = s.update(Message::Select(Msg::Trash));
    assert!(s.prefs.trash.is_none());
    // Settings turns the card back on
    let _ = s.update(Message::Prefs(P::AskTrash(true)));
    let _ = s.update(Message::Select(Msg::Trash));
    assert!(s.prefs.trash.is_some());
    let _ = s.update(Message::Prefs(P::TrashCancel));
    assert!(s.prefs.trash.is_none());
}

/// AC-SEL-5: the worker's answer: what is gone leaves in one go and is one Undo batch; a file that
/// failed stays, and the line says how many and why; the selection clears.
#[test]
fn ac_sel_5_a_trash_answer_clears_the_selection_and_says_what_failed() {
    let mut s = state(6);
    let _ = s.update(Message::Select(Msg::All));
    let files: Vec<Target> = (0..3)
        .map(|i| Target {
            path: PathBuf::from(format!("/pics/IMG_{i:06}.jpg")),
            asset: Some(key(&s, i).asset),
            name: format!("IMG_{i:06}.jpg"),
            at: 0,
            ..Default::default()
        })
        .collect();
    let answers = vec![
        (files[0].path.clone(), Ok(())),
        (
            files[1].path.clone(),
            Err(lucidra_platform::fileop::Failure::Denied),
        ),
        (files[2].path.clone(), Ok(())),
    ];
    let _ = s.update(Message::Select(Msg::Trashed(files, answers)));
    assert!(!s.select.active());
    assert_eq!(s.undo.len(), 2, "the two that went are on the stack");
    let line = &s.trash_failed.as_ref().expect("a failure line").1;
    assert!(line.starts_with("1 couldn't be moved to Trash."), "{line}");
}

/// RC break: a second Del while the first trash is on its worker starts no second job.
#[test]
fn rc_a_double_del_starts_one_trash_job() {
    use crate::prefs::Msg as P;
    let mut s = state(6);
    let _ = s.update(Message::Prefs(P::AskTrash(false)));
    let _ = s.update(Message::Select(Msg::All));
    let first = s.update(Message::Select(Msg::Trash));
    assert!(
        s.trashing && first.units() > 0,
        "the first press starts the job"
    );
    let second = s.update(Message::Select(Msg::Trash));
    assert_eq!(second.units(), 0, "the second press waits for the answer");
    let _ = s.update(Message::Select(Msg::Trashed(Vec::new(), Vec::new())));
    assert!(!s.trashing);
}

/// AC-SEL-5: ♥ Favorite is one command per item (the db thread), one catalog copy for the batch;
/// with all of them favourites it reads Unfavorite and clears them.
#[test]
fn ac_sel_5_favorite_marks_every_selected_item() {
    let mut s = state(5);
    let before = s.library.sent_count();
    let _ = s.update(Message::Select(Msg::All));
    assert!(!s.selection_all_favorite());
    let _ = s.update(Message::Select(Msg::Favorite));
    assert_eq!(s.library.sent_count() - before, 5, "one write per item");
    // (owner 2026-12-23: the action done, nothing stays selected)
    assert!(!s.select.active(), "the selection ends with its action");
}

/// AC-SEL-5 guard: 1,000 trashes are one patch, not 1,000.
#[test]
fn ac_sel_5_one_patch_for_1000_trashes() {
    let c = cat(2_000);
    let changes: Vec<crate::files::Change> = (0..1_000)
        .map(|i| {
            crate::files::Change::Removed(PathBuf::from(format!("/pics/IMG_{:06}.jpg", i * 2)))
        })
        .collect();
    let t = Instant::now();
    let out = crate::library::patched_for_tests(&c, &changes).expect("patched");
    assert_eq!(out.items.len(), 1_000);
    assert_eq!(out.timeline.len(), 1_000);
    assert!(
        t.elapsed().as_millis() < 2_000,
        "one pass, not a copy per file"
    );
}

/// AC-SEL-8: Select all, a full range and `reconcile` of 100k are within 50 ms (release; the
/// debug ceilings are ten times that, as `grid_tests.rs:112`).
#[test]
fn ac_sel_8_budgets_at_100k() {
    let ceiling = if cfg!(debug_assertions) { 500 } else { 50 };
    let c = cat(100_000);
    let order: Vec<u32> = (0..100_000).collect();
    let mut sel = Selection::default();
    let t = Instant::now();
    sel.select_all(Which::Timeline, &c, &order);
    let all = t.elapsed().as_millis();
    sel.clear();
    sel.toggle(Which::Timeline, Key::of(&c.items[0]));
    let t = Instant::now();
    sel.range(Which::Timeline, &c, &order, 99_999, false);
    let range = t.elapsed().as_millis();
    let t = Instant::now();
    sel.reconcile(&c, &order);
    let reconcile = t.elapsed().as_millis();
    assert_eq!(sel.len(), 100_000);
    eprintln!("PERF select_all={all}ms range={range}ms reconcile={reconcile}ms");
    for (what, ms) in [
        ("select all", all),
        ("range", range),
        ("reconcile", reconcile),
    ] {
        assert!(ms <= ceiling, "{what} took {ms} ms (ceiling {ceiling})");
    }
    // the day counts are cached per change: the second ask is the same allocation
    let sections: Vec<crate::grid::Section> = (0..20_000)
        .map(|i| crate::grid::Section {
            start: i * 5,
            len: 5,
        })
        .collect();
    let a = sel.day_counts(1, Which::Timeline, &c, &order, &sections);
    let b = sel.day_counts(1, Which::Timeline, &c, &order, &sections);
    assert!(
        std::rc::Rc::ptr_eq(&a, &b),
        "counted once per change, not per frame"
    );
}

/// AC-SEL-8: no timer runs while selecting: a selection asks for no frame clock.
#[test]
fn ac_sel_8_selecting_asks_for_no_clock() {
    let mut s = state(10);
    press(&mut s, 2, Modifiers::COMMAND);
    let _ = s.update(Message::Tick(
        Instant::now() + std::time::Duration::from_secs(5),
    ));
    assert!(s.select.active());
    assert!(!s.animating(), "selecting is idle: no frame clock");
}

/// Lays the Timeline out once (the keyboard and the rectangle read the grid the view last laid).
fn laid(s: &State) -> std::rc::Rc<crate::grid::Grid> {
    let size = iced::Size::new(1280.0, 800.0);
    let _ = lucidra_kit::testing::shot::texts_at(crate::view::view(s), size);
    let shape = s.shape_of(Some(Which::Timeline));
    let w = s.library.laid_width(Which::Timeline).expect("laid out");
    s.library.layout(Which::Timeline, w as f32, shape)
}

/// AC-SEL-4: Shift+arrow extends from the anchor, an arrow alone moves the keyboard's tile and
/// leaves the selection, Esc clears.
#[test]
fn ac_sel_4_shift_arrow_extends_from_the_anchor_and_esc_clears() {
    let mut s = state(30);
    let _ = laid(&s);
    // the first tile of the order is the anchor
    let first = s.library.items_of(Which::Timeline)[0];
    press(&mut s, first, Modifiers::COMMAND);
    let k = key(&s, first);
    let right = Act::Move {
        dx: 1,
        dy: 0,
        extend: true,
    };
    let _ = s.update(Message::Select(Msg::Key(first, k, From::Timeline, right)));
    assert_eq!(s.select.len(), 2, "Shift+→ extends by one tile");
    let order = s.library.items_of(Which::Timeline).to_vec();
    let k2 = key(&s, order[1]);
    let _ = s.update(Message::Select(Msg::Key(
        order[1],
        k2,
        From::Timeline,
        right,
    )));
    assert_eq!(s.select.len(), 3);
    let left = Act::Move {
        dx: -1,
        dy: 0,
        extend: true,
    };
    let _ = s.update(Message::Select(Msg::Key(
        order[2],
        key(&s, order[2]),
        From::Timeline,
        left,
    )));
    assert_eq!(
        s.select.len(),
        2,
        "Shift+← from the anchor shrinks the range"
    );
    // an arrow alone moves the cursor only
    let plain = Act::Move {
        dx: 1,
        dy: 0,
        extend: false,
    };
    let _ = s.update(Message::Select(Msg::Key(
        order[1],
        key(&s, order[1]),
        From::Timeline,
        plain,
    )));
    assert_eq!(s.select.len(), 2);
    assert_eq!(s.select.cursor(), Some(key(&s, order[2])));
    let _ = s.update(Message::Select(Msg::Key(
        order[2],
        key(&s, order[2]),
        From::Timeline,
        Act::Clear,
    )));
    assert!(!s.select.active(), "Esc clears the selection");
}

/// AC-SEL-2: a rectangle dragged over the gaps selects the tiles it touches (built or not: it uses
/// the grid's maths), Ctrl adds to the selection, and the drag ends on its release.
#[test]
fn ac_sel_2_a_rectangle_selects_the_tiles_it_touches() {
    use lucidra_kit::drag::Sweep;
    let mut s = state(40);
    let grid = laid(&s);
    let (x0, y0, w0, h0) = grid.place(0).unwrap();
    let (x2, _, w2, _) = grid.place(2).unwrap();
    // from the top-left corner of tile 0 to the middle of tile 2, in its row
    let from = iced::Point::new(x0 + 1.0, y0 + 1.0);
    let to = iced::Point::new(x2 + w2 / 2.0, y0 + h0 / 2.0);
    let _ = (w0, x0);
    let order = s.library.items_of(Which::Timeline).to_vec();
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Start(from))));
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Move(to))));
    assert_eq!(s.select.len(), 3, "tiles 0, 1 and 2 are touched");
    for &i in &order[..3] {
        assert!(s.select.has(&key(&s, i)));
    }
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::End)));
    assert!(!s.select.sweeping());
    // Ctrl+drag adds: a second rectangle over the last tile of the row keeps the first three
    lucidra_kit::wrap::set_held(Modifiers::COMMAND);
    let last = grid.place(order.len() as u32 - 1).unwrap();
    let at = iced::Point::new(last.0 + 1.0, last.1 + 1.0);
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Start(at))));
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Move(iced::Point::new(
        at.x + 20.0,
        at.y + 20.0,
    )))));
    lucidra_kit::wrap::set_held(Modifiers::empty());
    assert_eq!(s.select.len(), 4);
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::End)));
}

/// RC break (open since 12-18): a rectangle frame applies the difference to the last frame; it
/// does not copy the selection under it. The result is what it was: the tiles it touches now plus
/// what was selected before (Ctrl), and a tile it left is let go; a plain drag drops the old
/// selection.
#[test]
fn rc_a_rectangle_frame_changes_the_selection_by_the_difference() {
    use lucidra_kit::drag::Sweep;
    let src = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/select/update.rs"),
    )
    .unwrap();
    assert!(
        !src.contains("base.clone()"),
        "a frame must not copy the base selection"
    );
    let mut s = state(40);
    let grid = laid(&s);
    let order = s.library.items_of(Which::Timeline).to_vec();
    let (x0, y0, _, h0) = grid.place(0).unwrap();
    let (x2, _, w2, _) = grid.place(2).unwrap();
    let from = iced::Point::new(x0 + 1.0, y0 + 1.0);
    let wide = iced::Point::new(x2 + w2 / 2.0, y0 + h0 / 2.0);
    // Ctrl over a tile far away as the base, then the rectangle grows and shrinks
    press(&mut s, 30, Modifiers::COMMAND);
    lucidra_kit::wrap::set_held(Modifiers::COMMAND);
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Start(from))));
    lucidra_kit::wrap::set_held(Modifiers::empty());
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Move(wide))));
    assert_eq!(s.select.len(), 4, "tiles 0 to 2 and the base");
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Move(iced::Point::new(
        x0 + 2.0,
        y0 + 2.0,
    )))));
    assert_eq!(
        s.select.len(),
        2,
        "tile 0 and the base: the others are let go"
    );
    assert!(s.select.has(&key(&s, order[30])) && s.select.has(&key(&s, order[0])));
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::End)));
    // a plain drag starts from nothing
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Start(from))));
    let _ = s.update(Message::Select(Msg::Sweep(Sweep::Move(wide))));
    assert_eq!(s.select.len(), 3);
    assert!(!s.select.has(&key(&s, order[30])));
}

/// AC-SEL-2: near the top or bottom edge the grid scrolls (towards the edge, faster at it).
#[test]
fn ac_sel_2_the_edge_scrolls_faster_the_closer_the_pointer() {
    let h = 600.0;
    assert_eq!(super::drag::scroll_speed(300.0, h), 0.0);
    assert!(super::drag::scroll_speed(10.0, h) < 0.0, "near the top: up");
    assert!(
        super::drag::scroll_speed(h - 10.0, h) > 0.0,
        "near the bottom: down"
    );
    assert!(super::drag::scroll_speed(2.0, h) < super::drag::scroll_speed(30.0, h));
}

/// The tile menu of item `i`, right-clicked.
fn menu_on(s: &mut State, i: u32) {
    use crate::context::{Msg as C, Place};
    let k = key(s, i);
    let place = Place::Tile {
        item: i,
        id: k.asset,
        file: k.file,
        from: From::Timeline,
    };
    let _ = s.update(Message::Ctx(C::Open(
        place,
        iced::Point::new(100.0, 100.0),
        false,
    )));
}

/// Picks `action`'s row in the open menu.
fn pick(s: &mut State, action: crate::context::Action) {
    let rows = &s.ctx.as_ref().expect("a menu").rows;
    let i = rows.iter().position(|r| r.action == action).expect("a row");
    let _ = s.update(Message::Ctx(crate::context::Msg::Pick(i)));
}

fn rows_of(s: &State) -> Vec<crate::context::Action> {
    let m = s.ctx.as_ref().expect("a menu");
    m.rows.iter().map(|r| r.action).collect()
}

/// AC-SEL-5: a right-click on a selected tile is a menu for the whole selection: one-item rows
/// are not there, the Trash row says the count, and ♥ and Copy take every selected item.
#[test]
fn ac_sel_5_the_menu_on_a_selected_tile_acts_on_every_selected_item() {
    use crate::context::Action as A;
    let mut s = state(10);
    for i in [1, 2, 4] {
        press(&mut s, i, Modifiers::COMMAND);
    }
    menu_on(&mut s, 2);
    assert_eq!(s.select.len(), 3, "the selection stays");
    // (one-item actions hidden for many: no Open, Select, Show in folder, Open with)
    assert_eq!(rows_of(&s), [A::AddFavorite, A::Copy, A::MoveToTrash]);
    assert_eq!(
        s.ctx
            .as_ref()
            .unwrap()
            .label(A::MoveToTrash, crate::i18n::s()),
        "Move 3 to Trash"
    );
    let k = key(&s, 2);
    assert_eq!(s.tile_targets(2, k, true), [1, 2, 4], "Copy's files");
    let before = s.library.sent_count();
    pick(&mut s, A::AddFavorite);
    assert_eq!(s.library.sent_count() - before, 3, "one write per item");
}

/// AC-SEL-5: a right-click outside the selection replaces it with that tile (as file managers
/// do); with nothing selected it starts no selection.
#[test]
fn ac_sel_5_a_right_click_outside_the_selection_replaces_it() {
    use crate::context::Action as A;
    let mut s = state(10);
    menu_on(&mut s, 5);
    assert!(!s.select.active(), "no mode from a right-click");
    press(&mut s, 1, Modifiers::COMMAND);
    press(&mut s, 2, Modifiers::COMMAND);
    menu_on(&mut s, 5);
    assert_eq!(s.select.len(), 1);
    assert!(s.select.has(&key(&s, 5)));
    for one in [A::Open, A::ShowInFolder, A::OpenWith] {
        assert!(rows_of(&s).contains(&one), "{one:?}");
    }
    assert_eq!(
        s.ctx
            .as_ref()
            .unwrap()
            .label(A::MoveToTrash, crate::i18n::s()),
        "Move to trash"
    );
    pick(&mut s, A::MoveToTrash);
    let files = &s.prefs.trash.as_ref().expect("the card").ask.files;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, PathBuf::from("/pics/IMG_000005.jpg"));
}

/// AC-SEL-5, AC-SEL-6: Move to Trash from the menu is the Del key's path: one card for the batch,
/// one Undo batch.
#[test]
fn ac_sel_6_a_menu_trash_is_one_batch_with_one_undo() {
    let mut s = state(10);
    for i in [1, 2, 4] {
        press(&mut s, i, Modifiers::COMMAND);
    }
    menu_on(&mut s, 4);
    pick(&mut s, crate::context::Action::MoveToTrash);
    let files = s.prefs.trash.as_ref().expect("the card").ask.files.clone();
    assert_eq!(files.len(), 3);
    let answers = files.iter().map(|t| (t.path.clone(), Ok(()))).collect();
    let _ = s.update(Message::Select(Msg::Trashed(files, answers)));
    assert_eq!(s.undo.take_last_batch(s.now).len(), 3);
    assert!(s.undo.is_empty());
}
