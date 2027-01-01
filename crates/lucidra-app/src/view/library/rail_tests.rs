// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-RL-1, AC-RL-3: the year rail's drag and its one mapping (`docs/specs/fix-rail.md`).
use std::ffi::OsString;

use iced::{Point, Size};
use lucidra_core::settings::Settings;
use lucidra_kit::testing::shot;
use lucidra_library::Kind;
use lucidra_library::catalog::{Catalog, Dir, Item};
use lucidra_library::db::Root;

use super::{offset_of, thumb_y};
use crate::app::{Message, State};
use crate::library::Msg;

const SIZE: Size = Size::new(1280.0, 800.0);

/// AC-RL-3: `offset_of` undoes `thumb_y` over the whole range, and clamps at both ends.
#[test]
fn ac_rl_3_one_mapping_both_ways() {
    let (total, room, view) = (20_000.0, 700.0, 800.0);
    for k in 0..=100 {
        let y = (total - view) * k as f32 / 100.0;
        let back = offset_of(thumb_y(y, total, room), total, room, view);
        assert!((back - y).abs() < 0.5, "{y} -> {back}");
    }
    assert_eq!(offset_of(-50.0, total, room, view), 0.0, "above the rail");
    assert_eq!(
        offset_of(5_000.0, total, room, view),
        total - view,
        "below it"
    );
    assert_eq!(
        offset_of(300.0, 300.0, room, view),
        0.0,
        "a grid shorter than the view"
    );
}

/// 3,000 photos over 2022-2026: a Timeline tall enough to have several years on the rail.
fn state() -> State {
    let item = |n: usize| Item {
        id: [(n % 251) as u8; 32],
        kind: Kind::Image,
        dir: 0,
        name: OsString::from(format!("{n:05}.jpg")).into_boxed_os_str(),
        size: 10,
        width: 300,
        height: 200,
        date: 1_650_000_000 + (3_000 - n as i64) * 86_400 / 2,
        modified: 0,
        duration_ms: 0,
        favorite: false,
        file: 0,
    };
    let items: Vec<Item> = (0..3_000).map(item).collect();
    let cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: "/pics".into(),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: OsString::new(),
            children: vec![],
            total: items.len() as u32,
            items: (0..items.len() as u32).collect(),
            bytes: 0,
        }],
        timeline: (0..items.len() as u32).collect(),
        items,
        ..Catalog::default()
    };
    lucidra_kit::fade::set_cpu(false);
    let mut s = State::new(Settings::default());
    s.library.show(cat);
    let _ = s.update(Message::Tick(s.now + std::time::Duration::from_secs(5)));
    s
}

/// The rail's column: the x of a year label on the right edge.
fn rail_x(s: &State) -> f32 {
    let years = shot::texts_at(crate::view::view(s), SIZE);
    let (b, _) = years
        .iter()
        .find(|(_, t)| t.len() == 4 && t.starts_with("20"))
        .expect("a year");
    b.x + b.width / 2.0
}

/// AC-RL-1: a press on the rail's line and a move send `Scrub` with the grid offset, not `Jump`.
#[test]
fn ac_rl_1_dragging_the_rail_scrubs_the_grid() {
    let s = state();
    let x = rail_x(&s);
    let got = shot::press_move(
        crate::view::view(&s),
        SIZE,
        Point::new(x, 400.0),
        Point::new(x, 500.0),
    );
    let scrubs: Vec<f32> = got
        .iter()
        .filter_map(|m| match m {
            Message::Library(Msg::Scrub(y)) => Some(*y),
            _ => None,
        })
        .collect();
    assert_eq!(scrubs.len(), 2, "one for the press, one for the move");
    assert!(scrubs[1] > scrubs[0], "{scrubs:?}");
}

/// AC-RL-1: a click on a year still jumps (and does not scrub).
#[test]
fn ac_rl_1_a_click_on_a_year_still_jumps() {
    let s = state();
    let years = shot::texts_at(crate::view::view(&s), SIZE);
    let (b, _) = years
        .iter()
        .find(|(_, t)| t.len() == 4 && t.starts_with("20"))
        .unwrap();
    let at = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
    let got = shot::click(crate::view::view(&s), SIZE, at);
    assert!(
        got.iter()
            .any(|m| matches!(m, Message::Library(Msg::Jump(_)))),
        "{}",
        got.len()
    );
    assert!(
        !got.iter()
            .any(|m| matches!(m, Message::Library(Msg::Scrub(_))))
    );
}
