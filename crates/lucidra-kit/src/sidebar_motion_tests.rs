// SPDX-License-Identifier: GPL-3.0-or-later
//! The card <-> rail motion (owner 2026-12-22: "keep the same edges while shrinking"): every
//! frame is a whole card at its width. Criteria `AC-SB-8..11` are in `docs/specs/sidebar-g2.md`.
use std::time::Duration;

use super::*;
use crate::testing::{golden, shot};
use crate::themes::{self, SAPPHIRE};
use iced::advanced::widget::{Id, Operation, operation::Focusable};
use iced::{Rectangle, Size};
use iced_runtime::user_interface::{Cache, UserInterface};

const SIZE: Size = Size::new(280.0, 560.0);

fn item(icon: Icon, label: &'static str, count: Option<&'static str>) -> Item<'static, ()> {
    Item {
        icon,
        label,
        count,
        active: label == "Timeline",
        lit: None,
        on_press: (),
        on_menu: None,
        id: None,
    }
}

/// The app's sidebar in small: a lit row, counts, two groups, the Storage row.
fn data(collapsed: bool) -> Sidebar<'static, ()> {
    let group = |label, items| Group {
        label,
        open: true,
        on_toggle: (),
        items,
    };
    Sidebar {
        groups: vec![
            group(
                "Your media",
                vec![
                    item(Icon::Picture, "Timeline", Some("12,480")),
                    item(Icon::Music, "Music", Some("932")),
                ],
            ),
            group(
                "Collections",
                vec![
                    item(Icon::Star, "Favorites", Some("41")),
                    item(Icon::Folder, "Categories", Some("18")),
                ],
            ),
        ],
        trash: item(Icon::Flag, "Trash", Some("3")),
        settings: item(Icon::Settings, "Settings", None),
        meter: Some(Meter {
            icon: Icon::Square,
            label: "Storage",
            figure: "412 GB library".into(),
            share: 0.41,
            open: false,
            on_press: (),
            id: "storage-row",
            tip: "Storage · 412 GB library".into(),
        }),
        collapsed,
        toggle_label: "Collapse",
        toggle_keys: "Ctrl+B",
        on_toggle: (),
    }
}

/// A toggle toward the rail (`collapsing`) or the card, started at the returned time.
fn toggled(collapsing: bool) -> (Expand, Instant) {
    crate::fade::set_cpu(false);
    crate::motion::set_reduced(false);
    let t0 = Instant::now();
    let mut e = Expand::new(collapsing, t0);
    e.set(!collapsing, t0);
    (e, t0)
}

fn frame(collapsing: bool, e: Expand, now: Instant) -> Element<'static, ()> {
    crate::fade::set_cpu(false);
    sidebar_with(data(collapsing), Some((e, now)), &[])
}

/// The first moment the card is `k` open or past it on its way.
fn when(collapsing: bool, e: Expand, t0: Instant, k: f32) -> Instant {
    (0..1000)
        .map(|ms| t0 + Duration::from_millis(ms))
        .find(|t| (e.at(*t) <= k) == collapsing)
        .expect("reached")
}

/// Every focus stop's bounds: the rows, the titles, the Storage block.
fn stops(view: Element<'_, ()>) -> Vec<Rectangle> {
    struct Stops(Vec<Rectangle>);
    impl Operation for Stops {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }
        fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, _: &mut dyn Focusable) {
            self.0.push(bounds);
        }
    }
    let mut r = shot::renderer();
    let mut ui = UserInterface::build(view, SIZE, Cache::default(), &mut r);
    let mut s = Stops(Vec::new());
    ui.operate(&r, &mut s);
    s.0
}

/// AC-SB-8: at every point, both ways and both directions, the card is exactly the animated
/// width, every row is a whole pill inside it at its normal inset, and no word is cut.
#[test]
fn ac_sb_8_every_frame_is_a_whole_card_at_its_width() {
    themes::set(&SAPPHIRE);
    for rtl in [false, true] {
        let _dir = crate::dir::scope(rtl);
        for collapsing in [true, false] {
            let (e, t0) = toggled(collapsing);
            for ms in (0..=320).step_by(8) {
                let now = t0 + Duration::from_millis(ms);
                if !e.moving(now) {
                    break;
                }
                let w = between(RAIL, WIDTH, e.at(now).min(1.0));
                let drawn = shot::right_edge(frame(collapsing, e, now), SIZE);
                // (right to left, in a window of its own, the card is still at x 0)
                assert!((drawn - w).abs() < 0.01, "{ms} ms: {drawn} {w}");
                let rows = stops(frame(collapsing, e, now));
                assert!(rows.len() >= 6, "{ms} ms: {rows:?}");
                for r in rows {
                    assert!(
                        (r.x - SLOT).abs() < 0.01 && (r.width - (w - 2.0 * SLOT)).abs() < 0.01,
                        "rtl {rtl} {ms} ms, card {w}: {r:?}"
                    );
                }
                for (b, t) in shot::texts_at(frame(collapsing, e, now), SIZE) {
                    assert!(!t.ends_with('…'), "rtl {rtl} {ms} ms: {t} is cut");
                    assert!(b.x >= 0.0 && b.x + b.width <= w, "{ms} ms: {t} {b:?} {w}");
                }
                let past = shot::drawn_past_their_box(frame(collapsing, e, now), SIZE);
                assert!(past.is_empty(), "rtl {rtl} {ms} ms: {past:?}");
            }
        }
    }
}

/// The middle of each icon-sized mark in the column the icons stand in.
fn icons(view: Element<'_, ()>, rtl: bool, card: f32) -> Vec<(f32, f32)> {
    let (w, h) = (SIZE.width as usize, SIZE.height as usize);
    let px = shot::render(view, w as u32, h as u32);
    let right = card.round() as usize;
    let column = match rtl {
        false => 20..44,
        true => right - 44..right - 20,
    };
    let at = |x: usize, y: usize| &px[(y * w + x) * 4..][..3];
    let differs = |x: usize, y: usize| {
        let beside = match rtl {
            false => column.start,
            true => column.end - 1,
        };
        (at(x, y).iter().zip(at(beside, y))).any(|(a, b)| a.abs_diff(*b) > 40)
    };
    let mut runs: Vec<[usize; 4]> = vec![]; // x0, x1, y0, y1
    for y in 0..h {
        let xs: Vec<usize> = column.clone().filter(|&x| differs(x, y)).collect();
        let (Some(&a), Some(&b)) = (xs.first(), xs.last()) else {
            continue;
        };
        match runs.last_mut() {
            Some(r) if y - r[3] < 8 => *r = [r[0].min(a), r[1].max(b), r[2], y],
            _ => runs.push([a, b, y, y]),
        }
    }
    (runs.iter().filter(|r| (10..=22).contains(&(r[3] - r[2]))))
        .map(|r| {
            let x = (r[0] + r[1]) as f32 / 2.0;
            // (measured from the card's start edge, which right to left moves with its width)
            let x = if rtl { card - 1.0 - x } else { x };
            (x, (r[2] + r[3]) as f32 / 2.0)
        })
        .collect()
}

/// AC-SB-9: the hand-over at both ends is invisible: the first and the last moving frame have
/// every icon within 1 px of where the resting state has it.
#[test]
fn ac_sb_9_the_end_frames_are_the_resting_ones() {
    themes::set(&SAPPHIRE);
    for rtl in [false, true] {
        let _dir = crate::dir::scope(rtl);
        for collapsing in [true, false] {
            let (e, t0) = toggled(collapsing);
            let last = (0..1000)
                .map(|ms| t0 + Duration::from_millis(ms))
                .take_while(|t| e.moving(*t))
                .last()
                .unwrap();
            for (now, rail) in [(t0, !collapsing), (last, collapsing)] {
                let w = between(RAIL, WIDTH, e.at(now));
                let moving = icons(frame(collapsing, e, now), rtl, w);
                let rest_w = if rail { RAIL } else { WIDTH };
                let rest = icons(sidebar(data(rail)), rtl, rest_w);
                // the toggle, the four rows, Trash, Settings (the rail: the Storage glyph too)
                assert_eq!(rest.len(), if rail { 8 } else { 7 }, "{rest:?}");
                assert_eq!(moving.len(), rest.len(), "{moving:?} {rest:?}");
                for (m, r) in moving.iter().zip(&rest) {
                    assert!(
                        (m.0 - r.0).abs() <= 1.0 && (m.1 - r.1).abs() <= 1.0,
                        "rtl {rtl} collapsing {collapsing} rail {rail}: {moving:?} {rest:?}"
                    );
                }
            }
        }
    }
}

/// AC-SB-10: no tooltip while the sidebar moves (it covered the page's title).
#[test]
fn ac_sb_10_no_tooltip_while_it_moves() {
    themes::set(&SAPPHIRE);
    let over_toggle = iced::Point::new(30.0, TOP + ROW_H / 2.0);
    let hover = [iced::Event::Mouse(iced::mouse::Event::CursorMoved {
        position: over_toggle,
    })];
    // whether anything is drawn right of a card `card` wide, beside the toggle
    let beside = |view: Element<'_, ()>, card: f32| {
        let size = Size::new(440.0, 560.0);
        let px = shot::render_with(view, size, Some(over_toggle), &hover);
        let at = |x: usize, y: usize| &px[(y * 440 + x) * 4..][..4];
        (8..50).any(|y| (card as usize + 2..440).any(|x| at(x, y) != at(439, 0)))
    };
    assert!(
        beside(sidebar(data(true)), RAIL),
        "at rest the rail's toggle has its tooltip"
    );
    let (e, t0) = toggled(true);
    for k in [0.8, 0.4, 0.05] {
        let now = when(true, e, t0, k);
        let w = between(RAIL, WIDTH, e.at(now));
        assert!(!beside(frame(true, e, now), w), "{k}");
    }
}

/// AC-SB-11: pressed again mid-way it turns back from the width it has.
#[test]
fn ac_sb_11_a_second_press_reverses_from_where_it_is() {
    let (mut e, t0) = toggled(true);
    let now = when(true, e, t0, 0.5);
    let before = shot::right_edge(frame(true, e, now), SIZE);
    e.set(true, now);
    let after = shot::right_edge(frame(false, e, now), SIZE);
    assert!((before - after).abs() < 1.0, "{before} {after}");
    let later = shot::right_edge(frame(false, e, now + Duration::from_millis(120)), SIZE);
    assert!(later > after + 10.0, "{after} {later}");
}

/// AC-SB-8: what the frames look like a quarter, half and three quarters of the way.
#[test]
fn ac_sb_8_the_goldens_of_the_motion() {
    let mut failed = Vec::new();
    for (theme, name) in [(&SAPPHIRE, "sapphire"), (&themes::DAYLIGHT, "daylight")] {
        themes::set(theme);
        for (rtl, dir) in [(false, "ltr"), (true, "rtl")] {
            let _dir = crate::dir::scope(rtl);
            let (e, t0) = toggled(true);
            for done in [25, 50, 75] {
                let now = when(true, e, t0, 1.0 - done as f32 / 100.0);
                failed.extend(golden::check(
                    "motion",
                    &format!("sidebar-{done}-{name}-{dir}"),
                    SIZE,
                    &[1.0],
                    || frame(true, e, now),
                ));
            }
        }
    }
    themes::set(&SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}
