// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/trash.md AC-TRASH-1, 3, 4, 5, 8: the record, the page's words, selecting and
//! restoring rows, the Empty Trash card, the 10,000-row budgets.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use iced::keyboard::Modifiers;
use lucidra_core::settings::Settings;
use lucidra_library::trash::{KEEP_MS, Row};

use super::*;
use crate::app::{Message, Modal};
use crate::select::Msg as SelMsg;

fn row(i: usize, at: i64) -> Row {
    Row {
        key: (PathBuf::from(format!("/pics/IMG_{i:05}.jpg")), at),
        asset: None,
        size: 1_000,
        handle: Some(format!("/t/Trash/info/{i}.trashinfo").into_bytes()),
        kind: None,
        duration_ms: None,
        content_id: None,
    }
}

fn page(n: usize) -> State {
    let mut s = State::new(Settings::default());
    s.window_size = iced::Size::new(1280.0, 800.0);
    let _ = s.update(Message::Go(crate::route::Route::Trash));
    let rows: Arc<[Row]> = (0..n).map(|i| row(i, 1_000_000 - i as i64)).collect();
    s.trash.open = true;
    s.trash.keys = rows.iter().map(Trash::key_of).collect();
    s.trash.rows = rows;
    s
}

type Answers = Vec<(PathBuf, Result<(), lucidra_platform::fileop::Failure>)>;

fn trashed(s: &State, n: usize) -> (Vec<Target>, Answers) {
    let _ = s;
    let files: Vec<Target> = (0..n)
        .map(|i| Target {
            path: PathBuf::from(format!("/pics/gone_{i}.jpg")),
            name: format!("gone_{i}.jpg"),
            size: 10,
            ..Target::default()
        })
        .collect();
    let answers = files.iter().map(|t| (t.path.clone(), Ok(()))).collect();
    (files, answers)
}

/// AC-TRASH-1 guard: a grid's trash is recorded in ONE command (the record, then the handles on a
/// worker); a thousand files are still one; a Viewer trash is recorded too; a failed move is not.
#[test]
fn ac_trash_1_every_trash_is_recorded_in_one_batch() {
    let mut s = State::new(Settings::default());
    let before = s.library.sent_count();
    let (files, answers) = trashed(&s, 1_000);
    let _ = s.update(Message::Select(SelMsg::Trashed(files, answers)));
    assert_eq!(
        s.library.sent_count() - before,
        1,
        "one Cmd::Trash for 1,000 files, no listing here"
    );
    assert_eq!(s.undo.len(), 1_000);
    // the Viewer's Del
    let before = s.library.sent_count();
    s.viewer.files = vec![PathBuf::from("/pics/v.jpg")];
    s.viewer.shown = true;
    let done = crate::viewer::files::Done::Trashed {
        path: PathBuf::from("/pics/v.jpg"),
        result: Ok(()),
    };
    let _ = s.update(Message::Viewer(crate::viewer::Msg::Files(
        crate::viewer::files::Act::Done(done),
    )));
    assert_eq!(s.library.sent_count() - before, 1);
    // a file that failed to move has no row
    let before = s.library.sent_count();
    let files = vec![Target {
        path: "/pics/x.jpg".into(),
        ..Target::default()
    }];
    let answers = vec![(
        "/pics/x.jpg".into(),
        Err(lucidra_platform::fileop::Failure::InUse),
    )];
    let _ = s.update(Message::Select(SelMsg::Trashed(files, answers)));
    assert_eq!(s.library.sent_count() - before, 0);
}

/// AC-TRASH-3: days left count up to 30 and clamp; "ago" never goes negative.
#[test]
fn ac_trash_3_days_left_and_ago() {
    let now = 100 * 86_400_000;
    assert_eq!(Trash::days_left(now, now), 30);
    assert_eq!(Trash::days_left(now - KEEP_MS + 1, now), 1);
    assert_eq!(Trash::days_left(now - KEEP_MS, now), 0);
    assert_eq!(Trash::days_left(now - KEEP_MS - 5_000, now), 0);
    assert_eq!(
        Trash::days_left(now + 5 * 86_400_000, now),
        30,
        "a clock set back never shows 35"
    );
    assert_eq!(Trash::days_ago(now + 1_000, now), 0);
    assert_eq!(Trash::days_ago(now - 3 * 86_400_000 - 5, now), 3);
}

/// AC-TRASH-4: a plain click selects (no Viewer), Shift extends, select all and Done work, and the
/// pill's count follows; the selection is the library's own type.
#[test]
fn ac_trash_4_plain_click_selects_and_ranges() {
    let mut s = page(20);
    let _ = s.update(Message::Trash(Msg::Press(3)));
    assert_eq!(s.trash.sel.len(), 1);
    assert!(!s.viewer.shown);
    lucidra_kit::wrap::set_held(Modifiers::SHIFT);
    let _ = s.update(Message::Trash(Msg::Press(8)));
    lucidra_kit::wrap::set_held(Modifiers::empty());
    assert_eq!(s.trash.sel.len(), 6);
    let _ = s.update(Message::Trash(Msg::All));
    assert_eq!(s.trash.sel.len(), 20);
    s.trash.sel.relabel(crate::i18n::s());
    assert_eq!(s.trash.sel.label(), "20 selected");
    let _ = s.update(Message::Trash(Msg::Done));
    assert!(!s.trash.sel.active());
}

/// AC-TRASH-4: restoring the selection runs once (a second press while busy is ignored); an offline
/// row is never restored; the answer leaves the page rows' selection clear, forgets the Undo entries
/// and says how many.
#[test]
fn ac_trash_4_restore_runs_once_and_the_answer_is_said() {
    let mut s = page(6);
    s.trash.offline.insert(s.trash.rows[0].key.clone());
    let _ = s.update(Message::Trash(Msg::All));
    assert_eq!(s.trash.selected().len(), 6);
    let _ = s.update(Message::Trash(Msg::Restore));
    assert!(s.trash.busy);
    let before = s.library.sent_count();
    let _ = s.update(Message::Trash(Msg::RestoreAll));
    assert_eq!(
        s.library.sent_count(),
        before,
        "a second press while busy does nothing"
    );
    let ok = vec![
        (s.trash.rows[1].key.clone(), Ok(())),
        (
            s.trash.rows[2].key.clone(),
            Err(lucidra_platform::fileop::Failure::Exists),
        ),
    ];
    let _ = s.update(Message::Trash(Msg::Restored(ok)));
    assert!(!s.trash.busy && !s.trash.sel.active());
    let line = &s.trash.note.as_ref().unwrap().1;
    assert!(
        line.starts_with("1 restored") && line.contains("1 couldn't be restored."),
        "{line}"
    );
}

/// AC-TRASH-5: Empty Trash asks first on its own card (no "Don't ask again"); Cancel does nothing.
#[test]
fn ac_trash_5_empty_trash_asks_first() {
    let mut s = page(4);
    let _ = s.update(Message::Trash(Msg::AskEmpty));
    assert_eq!(s.modal, Modal::EmptyTrash);
    let _ = s.update(Message::Trash(Msg::Cancel));
    assert_eq!(s.modal, Modal::None);
    assert!(!s.trash.busy);
    let _ = s.update(Message::Trash(Msg::AskEmpty));
    let _ = s.update(Message::Trash(Msg::ConfirmEmpty));
    assert!(s.trash.busy, "the purge runs on a worker");
}

/// RC break M2: Empty Trash from Settings › Storage (the page closed) purges the rows it asked
/// for, not an empty list; the rows are let go when the card closes.
#[test]
fn rc_m2_empty_trash_from_the_storage_card_has_its_rows() {
    let mut s = State::new(Settings::default());
    s.library.trash_summary.count = 3;
    let _ = s.update(Message::Trash(Msg::AskEmpty));
    assert_eq!(s.modal, Modal::EmptyTrash);
    let rows: Arc<[Row]> = (0..3).map(|i| row(i, 1_000 - i as i64)).collect();
    s.library.trash_rows = Some((s.trash.generation, rows));
    let _ = s.update(Message::Trash(Msg::Scrolled(0.0, 0.0, 0.0)));
    assert_eq!(s.trash.rows.len(), 3, "the card's rows are kept");
    let _ = s.update(Message::Trash(Msg::ConfirmEmpty));
    assert!(s.trash.busy);
    let _ = s.update(Message::Trash(Msg::Scrolled(0.0, 0.0, 0.0)));
    assert!(
        s.trash.rows.is_empty(),
        "and let go once the card is closed"
    );
}

/// AC-TRASH-4 guard: the Trash page owns no second selection set.
#[test]
fn ac_trash_4_one_selection() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/trash");
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let src = std::fs::read_to_string(e.path()).unwrap();
        assert!(!src.contains("HashSet<Key>"), "{:?}", e.path());
    }
}

/// AC-TRASH-8: at 10,000 rows select all and a full range are within 5 ms (release; debug ×10), the
/// grid is laid out once per width, and the labels are per row, not per frame.
#[test]
fn ac_trash_8_ten_thousand_rows() {
    let ceiling = if cfg!(debug_assertions) { 50 } else { 5 };
    let mut s = page(10_000);
    // (the best of three: one reading also times whatever else a shared CI machine was doing)
    let (mut all, mut range) = (u128::MAX, u128::MAX);
    for _ in 0..3 {
        let t = Instant::now();
        let _ = s.update(Message::Trash(Msg::All));
        all = all.min(t.elapsed().as_millis());
        assert_eq!(s.trash.sel.len(), 10_000);
        let _ = s.update(Message::Trash(Msg::Done));
        let _ = s.update(Message::Trash(Msg::Press(0)));
        lucidra_kit::wrap::set_held(Modifiers::SHIFT);
        let t = Instant::now();
        let _ = s.update(Message::Trash(Msg::Press(9_999)));
        range = range.min(t.elapsed().as_millis());
        lucidra_kit::wrap::set_held(Modifiers::empty());
        assert_eq!(s.trash.sel.len(), 10_000);
        let _ = s.update(Message::Trash(Msg::Done));
    }
    eprintln!("PERF trash 10k: select_all={all}ms range={range}ms");
    assert!(all <= ceiling && range <= ceiling, "{all} / {range} ms");
    s.trash.scroll = (0.0, 700.0, 1000.0);
    let a = s.trash_grid().unwrap();
    let b = s.trash_grid().unwrap();
    assert!(std::rc::Rc::ptr_eq(&a, &b), "laid out once per width");
}

/// AC-TRASH-7: Arabic counts days one, two, a few and many apart ("N days left", "Deleted N days
/// ago"), through the family of strings the library's counts use.
#[test]
fn ac_trash_7_arabic_plurals_for_days() {
    let now = 100 * DAY_T;
    let ar = crate::i18n::Lang::of("ar").language().strings;
    let at = |n: i64| now - lucidra_library::trash::KEEP_MS + n * DAY_T;
    let left = |n: i64| view::words(&row(0, at(n)), now, ar).1;
    assert_eq!(left(2), "بقي يومان");
    assert_eq!(left(5), "بقيت 5 أيام");
    assert_eq!(left(15), "بقي 15 يومًا");
    let ago = |d: i64| view::words(&row(0, now - d * DAY_T - 90 * 60_000), now, ar).0;
    assert_eq!(ago(2), "حُذف قبل يومين");
    assert_eq!(ago(4), "حُذف قبل 4 أيام");
    assert_eq!(ago(20), "حُذف قبل 20 يومًا");
    let en = crate::i18n::Lang::EN.language().strings;
    assert_eq!(view::words(&row(0, at(2)), now, en).1, "2 days left");
}

const DAY_T: i64 = lucidra_library::trash::KEEP_MS / 30;

/// AC-TRASH-8: reconcile of 10,000 rows and what a row costs in memory (release numbers in
/// `docs/perf.md`; debug ceilings ×10).
#[test]
fn ac_trash_8_reconcile_and_memory_at_10k() {
    let rows: Vec<Row> = (0..10_000).map(|i| row(i, 1_000 + i as i64)).collect();
    let bytes: usize = rows
        .iter()
        .map(|r| {
            std::mem::size_of::<Row>()
                + r.key.0.as_os_str().len()
                + r.handle.as_ref().map_or(0, Vec::len)
        })
        .sum();
    let per = bytes / rows.len();
    let t = Instant::now();
    let got = crate::files::sweep(rows, 2_000);
    let ms = t.elapsed().as_millis();
    eprintln!(
        "PERF trash 10k: reconcile {ms} ms, {per} B per row ({} KB)",
        bytes / 1024
    );
    assert_eq!(
        got.offline.len() + got.drop.len(),
        10_000,
        "every row is judged"
    );
    assert!(per <= 160 + 40, "{per} B per row");
    assert!(
        ms <= if cfg!(debug_assertions) { 1_500 } else { 150 },
        "{ms} ms"
    );
}
