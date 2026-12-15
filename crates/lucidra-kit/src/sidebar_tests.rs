// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::*;
use crate::testing::shot;
use iced::Size;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Go(&'static str),
    Group(usize),
    Toggle,
}

fn item(label: &'static str, active: bool) -> Item<'static, Msg> {
    Item {
        icon: Icon::Folder,
        label,
        count: Some("3"),
        active,
        lit: None,
        quiet: false,
        on_press: Msg::Go(label),
        on_menu: None,
        id: None,
    }
}

fn data(collapsed: bool, open: bool) -> Sidebar<'static, Msg> {
    Sidebar {
        groups: vec![
            Group {
                label: "Library",
                open: true,
                on_toggle: Msg::Group(0),
                items: vec![item("Timeline", true), item("Folders", false)],
                rail: None,
            },
            Group {
                label: "Organise",
                open,
                on_toggle: Msg::Group(1),
                items: vec![item("Duplicates", false)],
                rail: None,
            },
        ],
        storage: None,
        trash: item("Trash", false),
        settings: item("Settings", false),
        collapsed,
        toggle_label: "Collapse sidebar",
        toggle_keys: "Ctrl+B",
        on_toggle: Msg::Toggle,
    }
}

/// Where a text is, in a view laid out in 400 x 600.
fn at(view: Element<'_, Msg>, word: &str) -> iced::Rectangle {
    let texts = shot::texts_at(view, Size::new(400.0, 600.0));
    texts.iter().find(|(_, t)| t == word).expect(word).0
}

fn gpu() {
    crate::fade::set_cpu(false);
    crate::motion::set_reduced(false);
}

/// AC-ML-3 (EXPAND): the sidebar's width is animated for real: what is beside it moves with
/// it, between the rail's and the card's, and at rest it is the card.
#[test]
fn ac_ml_3_the_sidebar_width_animates_and_the_layout_follows() {
    use iced::widget::{row, text};
    gpu();
    let t0 = Instant::now();
    let mut e = Expand::new(false, t0);
    e.set(true, t0);
    let beside = |now: Instant| -> f32 {
        gpu();
        let v = row![
            sidebar_with(data(false, true), Some((e, now)), &[]),
            text("MARK")
        ];
        at(v.into(), "MARK").x
    };
    let mid = beside(t0 + Duration::from_millis(60));
    assert!(mid > RAIL && mid < WIDTH, "{mid}");
    assert!((beside(t0 + Duration::from_secs(1)) - WIDTH).abs() < 1.0);
    // closing: back to the rail
    let t1 = t0 + Duration::from_secs(2);
    e.set(false, t1);
    let mid = {
        gpu();
        let v = row![
            sidebar_with(
                data(true, true),
                Some((e, t1 + Duration::from_millis(40))),
                &[]
            ),
            text("MARK")
        ];
        at(v.into(), "MARK").x
    };
    assert!(mid > RAIL && mid < WIDTH, "closing: {mid}");
}

/// AC-ML-3 (EXPAND): a group's rows open by height: what is under the group (the next header) moves
/// with them, between its closed and its open places.
#[test]
fn ac_ml_3_a_group_opens_by_height_and_the_footer_follows() {
    gpu();
    let t0 = Instant::now();
    let mut e = Expand::new(false, t0);
    e.set(true, t0);
    let trash = |now: Instant| {
        gpu();
        let groups = [Some((e, now)), None];
        at(sidebar_with(data(false, true), None, &groups), "ORGANISE").y
    };
    let (closed, open) = (
        trash(t0), // (just begun: closed)
        trash(t0 + Duration::from_secs(1)),
    );
    let mid = trash(t0 + Duration::from_millis(70));
    assert!(open > closed + 20.0, "{closed} {open}");
    assert!(
        mid > closed + 2.0 && mid < open + 1.0,
        "{closed} {mid} {open}"
    );
}

/// AC-ML-3 (GLIDE): a row's mark is as lit as it is told (the tint and the bar fade in and out
/// as the open page changes): a half-lit row is between the unlit and the lit one.
#[test]
fn ac_ml_3_a_rows_mark_is_as_lit_as_it_is_told() {
    use crate::themes::{self, SAPPHIRE};
    themes::set(&SAPPHIRE);
    let at = |lit: f32| -> [u8; 3] {
        let mut d = data(false, true);
        d.groups[0].items[1].lit = Some(lit);
        let px = shot::render(sidebar(d), WIDTH as u32, 300);
        // the second row's middle, between its label and its count
        let (x, y) = (
            WIDTH as usize / 2,
            (PAD + 34.0 + 2.0 * ROW_SPACE + ROW_H * 1.5) as usize,
        );
        let i = (y * WIDTH as usize + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let (off, half, on) = (at(0.0), at(0.5), at(1.0));
    let d = |a: [u8; 3], b: [u8; 3]| {
        a.iter()
            .zip(b)
            .map(|(a, b)| (*a as i32 - b as i32).abs())
            .sum::<i32>()
    };
    assert!(d(off, on) > 6, "{off:?} {on:?}");
    assert!(
        d(off, half) > 2 && d(half, on) > 2,
        "{off:?} {half:?} {on:?}"
    );
}

#[test]
fn a_closed_group_hides_its_rows_but_the_rail_shows_them() {
    let open = shot::texts(sidebar(data(false, true)));
    let closed = shot::texts(sidebar(data(false, false)));
    assert!(open.iter().any(|t| t == "Duplicates"), "{open:?}");
    assert!(!closed.iter().any(|t| t == "Duplicates"), "{closed:?}");
    assert!(closed.iter().any(|t| t == "ORGANISE"), "{closed:?}");
}

/// AC-POLISH-4: a long label (English or Arabic) is cut with "…" before it reaches the count
/// or the card's edge: no text is drawn past its own box, and the box is inside the card.
#[test]
fn ac_polish_4_long_labels_stop_short_of_the_card_edge() {
    const EN: &str = "A very long smart album name that never fits in the sidebar";
    const AR: &str = "ألبوم ذكي باسم طويل جدًا لا يتسع له الشريط الجانبي أبدًا";
    let size = Size::new(400.0, 600.0);
    for (label, rtl) in [(EN, false), (AR, true)] {
        let _dir = crate::dir::scope(rtl);
        let view = || {
            let mut d = data(false, true);
            d.groups[0].items[1].label = label;
            d.groups[0].items[0].label = label;
            sidebar(d)
        };
        let past = shot::drawn_past_their_box(view(), size);
        assert!(past.is_empty(), "{past:?}");
        let texts = shot::texts_at(view(), size);
        let cut: Vec<_> = texts.iter().filter(|(_, t)| t.ends_with('…')).collect();
        assert_eq!(cut.len(), 2, "{texts:?}");
        for (b, t) in cut {
            // inside the card's padding, clear of the count
            assert!(b.x >= PAD && b.x + b.width <= WIDTH - PAD, "{t}: {b:?}");
        }
    }
}

/// AC-POLISH-5: nav rows 40 high and 42 apart (the rail's tiles: the icons keep their y when the
/// sidebar collapses), 14 px labels (the open one 600), 18 px icons;
/// group headings stay UPPERCASE (owner) in `text_sub`, quieter than the rows' 80 % text.
#[test]
fn ac_polish_5_rows_are_42_apart_and_headings_upper_case() {
    use iced::font::Weight;
    assert_eq!((ROW_H, ROW_H + ROW_SPACE, GLYPH), (40.0, 42.0, 18.0));
    assert_eq!((LABEL.size, LABEL.weight), (14.0, Weight::Normal));
    assert_eq!((LABEL_ON.size, LABEL_ON.weight), (14.0, Weight::Semibold));
    assert_eq!(Role::PAGE.size, 28.0);
    let texts = shot::texts_at(sidebar(data(false, true)), Size::new(400.0, 600.0));
    let y = |t: &str| texts.iter().find(|(_, s)| s == t).unwrap().0.center_y();
    assert!(
        (y("Folders") - y("Timeline") - 42.0).abs() < 0.5,
        "{texts:?}"
    );
    assert!(texts.iter().any(|(_, t)| t == "LIBRARY"), "{texts:?}");
    // the heading is quieter than an idle row: text_sub's alpha under nav_ink's
    crate::themes::set(&crate::themes::SAPPHIRE);
    assert!(c().text_sub.a < themes::nav_ink().a);
}

/// AC-POLISH-6: the open row is a soft accent tint (16 % dark, 10 % light) with a 3 x 16
/// accent bar at its start edge, mirrored right to left; the others have neither.
#[test]
fn ac_polish_6_the_open_row_is_a_tint_and_a_start_bar() {
    use crate::themes::{self, DAYLIGHT, SAPPHIRE};
    themes::set(&SAPPHIRE);
    assert_eq!(themes::selected().a, 0.16);
    assert_eq!(themes::selected().r, SAPPHIRE.c.accent.r);
    themes::set(&DAYLIGHT);
    assert_eq!(themes::selected().a, 0.10);
    themes::set(&SAPPHIRE);
    assert_eq!(BAR, (3.0, 16.0));
    let size = Size::new(WIDTH, 300.0);
    let accent = SAPPHIRE.c.accent.into_rgba8();
    for rtl in [false, true] {
        let _dir = crate::dir::scope(rtl);
        let px = shot::render(sidebar(data(false, true)), size.width as u32, 300);
        let w = size.width as usize;
        // the accent's pixels: only on the open row (Timeline, the first), at its start edge
        let hits: Vec<(usize, usize)> = (0..300 * w)
            .filter(|i| px[i * 4..i * 4 + 3] == accent[..3])
            .map(|i| (i % w, i / w))
            .collect();
        let (xs, ys): (Vec<_>, Vec<_>) = hits.iter().copied().unzip();
        assert!(!hits.is_empty(), "rtl {rtl}: no bar");
        let edge = PAD + BAR_INSET;
        let (lo, hi) = match rtl {
            false => (edge, edge + BAR.0 + 1.0),
            true => (WIDTH - edge - BAR.0 - 1.0, WIDTH - edge),
        };
        // (the open row's glyph is in the accent too: only count the bar's column)
        let bar_px: Vec<_> = hits
            .iter()
            .filter(|(x, _)| (*x as f32) >= lo - 1.0 && (*x as f32) <= hi)
            .collect();
        assert!(bar_px.len() >= 3 * 14, "rtl {rtl}: {} bar px", bar_px.len());
        let first_row = (PAD + 34.0 + HEAD_H + ROW_SPACE) as usize
            ..(PAD + 34.0 + HEAD_H + ROW_SPACE + ROW_H) as usize;
        assert!(
            ys.iter().all(|y| first_row.contains(y)),
            "rtl {rtl}: {ys:?}"
        );
        let _ = xs;
    }
}

#[test]
fn rows_send_their_message_and_the_card_is_its_width() {
    let size = Size::new(400.0, 600.0);
    // the second Library row: the toggle line (34 + the hairline block 15) + two rows' room, in its middle
    let got = shot::click(
        sidebar(data(false, true)),
        size,
        iced::Point::new(
            60.0,
            PAD + 34.0 + HEAD_H + 2.0 * ROW_SPACE + ROW_H + ROW_H / 2.0,
        ),
    );
    assert_eq!(got, vec![Msg::Go("Folders")]);
    let right = shot::right_edge(sidebar(data(false, true)), size);
    assert_eq!(right, WIDTH);
    assert_eq!(shot::right_edge(sidebar(data(true, true)), size), RAIL);
}

/// The y of each icon-sized ink run in the column band a 18 px icon covers in both modes
/// (x 26..36), in a view laid out 300 x 600, none of its rows active.
fn icon_ys(collapsed: bool) -> Vec<f32> {
    let (w, h) = (300usize, 600usize);
    let mut d = data(collapsed, true);
    d.groups[0].items[0].active = false;
    let px = shot::render(sidebar(d), w as u32, h as u32);
    let at = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 4];
    let ink = |y: usize| (26..36).any(|x| at(x, y) != at(x, 2));
    // (an icon's ink comes in pieces: runs less than 10 px apart are one; hairlines and a heading's
    // text are shorter than an icon)
    let (mut runs, mut from): (Vec<(usize, usize)>, _) = (vec![], None);
    for y in 0..=h {
        match (y < h && ink(y), from) {
            (true, None) => from = Some(y),
            (false, Some(f)) => {
                match runs.last_mut() {
                    Some(l) if f - l.1 < 10 => l.1 = y,
                    _ => runs.push((f, y)),
                }
                from = None;
            }
            _ => {}
        }
    }
    runs.iter()
        .filter(|(f, t)| (10..=20).contains(&(t - f)))
        .map(|(f, t)| (f + t) as f32 / 2.0)
        .collect()
}

/// Owner 2026-12-15: every group item's icon sits at the same y expanded and collapsed (the rail is
/// the reference: its hairlines and the card's group headings take the same room).
#[test]
fn icons_keep_their_height_when_the_sidebar_collapses() {
    let (card, rail) = (icon_ys(false), icon_ys(true));
    // the card: three items, then Trash; the rail: the toggle, three items, Trash, Settings
    let (card, rail) = (&card[..3], &rail[1..4]);
    for (c, r) in card.iter().zip(rail) {
        // (the card's glyph is 18 px, the rail's 16: the ink differs by a pixel, the centres do not)
        assert!((c - r).abs() < 1.5, "card {card:?} rail {rail:?}");
    }
    assert!((card[2] - card[1] - (ROW_H + HEAD_H + ROW_SPACE)).abs() < 1.5);
}
