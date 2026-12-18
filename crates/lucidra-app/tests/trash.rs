// SPDX-License-Identifier: GPL-3.0-or-later
//! Nyra's Trash page goldens (docs/specs/trash.md AC-TRASH-7), Daylight and Sapphire, LTR and RTL,
//! from a constructed list (no OS trash): the board's page (12 tiles, mixed days left, the warning
//! colour), selected, an offline tile, empty, the Empty Trash card and the restored note. Compared
//! with `design/canvas/Trash.dc.html`; `LUCIDRA_UPDATE_GOLDEN=1` writes them anew.
mod common;

use std::sync::Arc;
use std::time::Duration;

use lucidra_app::app::{Message, Modal, State};
use lucidra_app::route::Route;
use lucidra_app::trash::{Trash, now_ms};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::Direction;
use lucidra_library::trash::{KEEP_MS, Row};

use common::goldens::{self, fill};

const DAY: i64 = 86_400_000;
const THEMES: [(&str, u8); 2] = [("daylight", 24), ("sapphire", 24)];
/// Days ago per tile (the board: just now ×3, 3, 3, 16, 17, 27, 28, 29, 29, 29).
const AGO: [i64; 12] = [0, 0, 0, 3, 3, 16, 17, 27, 28, 29, 29, 29];

fn state(n: usize) -> State {
    common::gpu();
    let mut settings = Settings::default();
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.window_size = goldens::SIZE;
    let cat = common::catalog(12);
    fill(&mut s, cat, true);
    let _ = s.update(Message::Go(Route::Trash));
    let now = now_ms();
    let cat = s.library.catalog.clone().unwrap();
    let rows: Vec<Row> = (0..n)
        .map(|i| Row {
            key: (
                std::path::PathBuf::from(format!("/pics/IMG_{:04}.HEIC", 2000 + i)),
                now - AGO[i] * DAY - 90 * 60_000,
            ),
            asset: None,
            size: 40_000_000,
            handle: Some(b"/t/Trash/info/x.trashinfo".to_vec()),
            kind: None,
            duration_ms: None,
            content_id: Some(cat.items[i].id),
        })
        .collect();
    let rows: Arc<[Row]> = rows.into();
    s.trash.keys = rows.iter().map(Trash::key_of).collect();
    s.trash.rows = rows;
    s.library.trash_summary = lucidra_library::trash::Summary {
        count: n as u64,
        bytes: n as u64 * 40_000_000,
    };
    s
}

fn settle(s: &mut State) {
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

#[test]
fn ac_trash_7_golden_page() {
    goldens::check_in(
        "trash",
        "trash",
        "page",
        || state(12),
        settle,
        &THEMES,
        &Direction::ALL,
    );
}

#[test]
fn ac_trash_7_golden_selected() {
    goldens::check_in(
        "trash",
        "trash",
        "selected",
        || state(12),
        |s| {
            for i in [1, 2, 4] {
                let k = s.trash.keys[i];
                s.trash.sel.toggle(lucidra_app::library::Which::Timeline, k);
            }
            settle(s);
        },
        &THEMES,
        &Direction::ALL,
    );
}

#[test]
fn ac_trash_7_golden_offline_tile() {
    goldens::check_in(
        "trash",
        "trash",
        "offline-tile",
        || state(12),
        |s| {
            let k = s.trash.rows[2].key.clone();
            s.trash.offline.insert(k);
            settle(s);
        },
        &THEMES,
        &Direction::ALL,
    );
}

#[test]
fn ac_trash_7_golden_empty() {
    goldens::check_in(
        "trash",
        "trash",
        "empty",
        || state(0),
        settle,
        &THEMES,
        &Direction::ALL,
    );
}

#[test]
fn ac_trash_7_golden_confirm_empty() {
    goldens::check_in(
        "trash",
        "trash",
        "confirm-empty",
        || state(12),
        |s| {
            s.modal = Modal::EmptyTrash;
            settle(s);
            let _ = KEEP_MS;
        },
        &THEMES,
        &Direction::ALL,
    );
}

#[test]
fn ac_trash_7_golden_restored_toast() {
    goldens::check_in(
        "trash",
        "trash",
        "restored-toast",
        || state(12),
        |s| {
            s.trash.note = Some((s.now, "3 restored".into()));
            settle(s);
        },
        &THEMES,
        &Direction::ALL,
    );
}
