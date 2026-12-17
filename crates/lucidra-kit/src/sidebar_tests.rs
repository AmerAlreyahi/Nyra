// SPDX-License-Identifier: GPL-3.0-or-later
//! Sidebar G2 (owner 2026-12-15): the Collapse row, the folding groups and the rail built from the
//! same rows. Criteria `AC-SB-n` are in `docs/specs/sidebar-g2.md`.
use std::time::Duration;

use super::*;
use crate::testing::shot;
use iced::Size;
use iced::keyboard::key::Named;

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
        on_press: Msg::Go(label),
        on_menu: None,
        id: None,
    }
}

fn group(label: &'static str, i: usize, open: bool, rows: &[&'static str]) -> Group<'static, Msg> {
    Group {
        label,
        open,
        on_toggle: Msg::Group(i),
        items: rows
            .iter()
            .map(|r| item(r, i == 0 && *r == "Timeline"))
            .collect(),
    }
}

/// Your media (Timeline open, Music, Videos), Collections (Favorites, Folders), and a group with
/// no rows (a hidden group: never drawn). `open` is each group's fold state.
fn data(collapsed: bool, open: [bool; 2]) -> Sidebar<'static, Msg> {
    Sidebar {
        groups: vec![
            group("Your media", 0, open[0], &["Timeline", "Music", "Videos"]),
            group("Collections", 1, open[1], &["Favorites", "Folders"]),
            group("Smart albums", 2, true, &[]),
        ],
        trash: item("Trash", false),
        settings: item("Settings", false),
        meter: None,
        collapsed,
        toggle_label: if collapsed { "Expand" } else { "Collapse" },
        toggle_keys: "Ctrl+B",
        on_toggle: Msg::Toggle,
    }
}

const BOTH: [bool; 2] = [true, true];
const FOLDED: [bool; 2] = [true, false];
const SIZE: Size = Size::new(400.0, 600.0);

/// Where a text is, in a view laid out in 400 x 600.
fn at(view: Element<'_, Msg>, word: &str) -> iced::Rectangle {
    let texts = shot::texts_at(view, SIZE);
    texts.iter().find(|(_, t)| t == word).expect(word).0
}

fn gpu() {
    crate::fade::set_cpu(false);
    crate::motion::set_reduced(false);
}

/// The board's grid, from its markup: the Collapse row 12..48, the first title row 60..88, the
/// first row 88..124, 38 apart; a title row is 28 high.
#[test]
fn ac_sb_5_the_grid_is_the_boards() {
    assert_eq!((TOP, ROW_H, ROW_SPACE, HEAD_H), (12.0, 36.0, 2.0, 28.0));
    let first_title = TOP + ROW_H + TOGGLE_GAP;
    assert_eq!(first_title, 60.0);
    assert_eq!(first_title + HEAD_H, 88.0, "the first row");
    assert_eq!((RAIL_TILE, BAR, GLYPH), (48.0, (3.0, 20.0), 20.0));
}

/// AC-SB-1: the top row is the Collapse button with its label, a row like the others; in the rail
/// it is the icon only, at the same place, and a press on either sends the toggle.
#[test]
fn ac_sb_1_the_top_row_is_the_collapse_button_with_its_label() {
    let card = at(sidebar(data(false, BOTH)), "Collapse");
    assert!(
        (card.center_y() - (TOP + ROW_H / 2.0)).abs() < 1.5,
        "{card:?}"
    );
    let rail = shot::texts(sidebar(data(true, BOTH)));
    assert!(
        !rail.iter().any(|t| t == "Collapse" || t == "Expand"),
        "{rail:?}"
    );
    for (collapsed, x) in [(false, 100.0), (true, 32.0)] {
        let got = shot::click(
            sidebar(data(collapsed, BOTH)),
            SIZE,
            iced::Point::new(x, TOP + ROW_H / 2.0),
        );
        assert_eq!(got, vec![Msg::Toggle], "collapsed {collapsed}");
    }
}

/// AC-SB-2: a group without rows is not drawn: no title, no room.
#[test]
fn ac_sb_2_a_group_with_no_rows_is_not_drawn() {
    for collapsed in [false, true] {
        let texts = shot::texts(sidebar(data(collapsed, BOTH)));
        assert!(!texts.iter().any(|t| t == "SMART ALBUMS"), "{texts:?}");
    }
    let mut d = data(false, BOTH);
    d.groups.remove(2);
    let (with, without) = (
        at(sidebar(data(false, BOTH)), "Settings").y,
        at(sidebar(d), "Settings").y,
    );
    assert_eq!(with, without, "an undrawn group takes no room");
}

/// AC-SB-3: a folded group shows no rows (in the card and in the rail), its title stays.
#[test]
fn ac_sb_3_a_folded_group_shows_no_rows() {
    let open = shot::texts(sidebar(data(false, BOTH)));
    let folded = shot::texts(sidebar(data(false, FOLDED)));
    assert!(open.iter().any(|t| t == "Favorites"), "{open:?}");
    assert!(
        !folded.iter().any(|t| t == "Favorites" || t == "Folders"),
        "{folded:?}"
    );
    assert!(folded.iter().any(|t| t == "COLLECTIONS"), "{folded:?}");
    assert!(
        folded.iter().any(|t| t == "Music"),
        "the other group stays open"
    );
    // the rail: the folded group has no tile, so Settings sits higher than with it open
    let (a, b) = (icon_ys(true, BOTH), icon_ys(true, FOLDED));
    assert_eq!(a.len(), b.len() + 2, "{a:?} {b:?}");
}

/// AC-SB-3: a click on a title folds it; so do Enter and Space on the focused title.
#[test]
fn ac_sb_3_a_title_folds_by_click_and_by_keys() {
    let title_y = TOP + ROW_H + TOGGLE_GAP + HEAD_H / 2.0;
    let got = shot::click(
        sidebar(data(false, BOTH)),
        SIZE,
        iced::Point::new(100.0, title_y),
    );
    assert_eq!(got, vec![Msg::Group(0)]);
    let key = |k| shot::named(k, false)[1].clone();
    for k in [Named::Enter, Named::Space] {
        let view = || crate::focus::scope(sidebar(data(false, BOTH)));
        // the stops in reading order: the Collapse row, then the first title
        let (msgs, _) = shot::focus_walk(view, SIZE, &[key(Named::Tab), key(Named::Tab), key(k)]);
        assert_eq!(msgs, vec![Msg::Group(0)], "{k:?}");
    }
}

/// The y of each icon-sized ink run in the column band the icons cover in both modes, in a view
/// laid out 300 x 600, none of its rows active.
fn icon_ys(collapsed: bool, open: [bool; 2]) -> Vec<f32> {
    let (w, h) = (300usize, 600usize);
    let mut d = data(collapsed, open);
    d.groups[0].items[0].active = false;
    let px = shot::render(sidebar(d), w as u32, h as u32);
    let at = |x: usize, y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 4];
    let ink = |y: usize| (26..38).any(|x| at(x, y) != at(x, 2));
    // (an icon's ink comes in pieces: runs less than 10 px apart are one; hairlines and a title's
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
        .filter(|(f, t)| (10..=22).contains(&(t - f)))
        .map(|(f, t)| (f + t) as f32 / 2.0)
        .collect()
}

/// AC-SB-4 (owner 2026-12-15): for every row, the icon's y in the card equals its y in the rail,
/// every group open and one folded.
#[test]
fn ac_sb_4_icons_keep_their_height_when_the_sidebar_collapses() {
    for open in [BOTH, FOLDED] {
        let (card, rail) = (icon_ys(false, open), icon_ys(true, open));
        // the Collapse row, the open rows, Trash, Settings
        let rows = 1 + 3 + if open[1] { 2 } else { 0 } + 2;
        assert_eq!(card.len(), rows, "card {card:?}");
        assert_eq!(rail.len(), rows, "rail {rail:?}");
        for (c, r) in card.iter().zip(&rail) {
            assert!((c - r).abs() < 0.5, "{open:?}: card {card:?} rail {rail:?}");
        }
        // the board: the first row's icon centre is 88 + 18
        assert!((card[1] - 106.0).abs() < 1.5, "{card:?}");
        assert!(
            (card[2] - card[1] - (ROW_H + ROW_SPACE)).abs() < 1.5,
            "{card:?}"
        );
    }
}

/// The rows (y) where the column `x` differs from the card's background, as ranges.
fn ink_rows(px: &[u8], w: usize, h: usize, x: usize) -> Vec<(usize, usize)> {
    let at = |y: usize| &px[(y * w + x) * 4..(y * w + x) * 4 + 4];
    // (row 54 is the card's own colour: the gap between the Collapse row and the first title)
    let mut out: Vec<(usize, usize)> = vec![];
    for y in 0..h {
        if at(y) != at(54) {
            match out.last_mut() {
                Some(l) if l.1 == y => l.1 = y + 1,
                _ => out.push((y, y + 1)),
            }
        }
    }
    out
}

/// AC-SB-4: the open row's pill and its accent bar sit at the same y in both modes (the board:
/// the pill 88..124, the bar 96..116), left to right and right to left, folded or not.
#[test]
fn ac_sb_4_the_pill_and_the_bar_sit_at_the_same_y_in_both_modes() {
    use crate::themes::{self, SAPPHIRE};
    themes::set(&SAPPHIRE);
    let (w, h) = (300usize, 400usize);
    for rtl in [false, true] {
        let _dir = crate::dir::scope(rtl);
        // the pill's column (12 px in: past its corners, left of the glyph) and the bar's
        let edge = |x: usize| {
            if rtl {
                w.min(WIDTH as usize) - 1 - x
            } else {
                x
            }
        };
        for open in [BOTH, FOLDED] {
            let mut seen = vec![];
            for collapsed in [false, true] {
                let width = if collapsed {
                    RAIL as usize
                } else {
                    WIDTH as usize
                };
                let px = shot::render(sidebar(data(collapsed, open)), width as u32, h as u32);
                let col = |x: usize| {
                    let x = if rtl { width - 1 - x } else { x };
                    ink_rows(&px, width, h, x)
                };
                let pill = col(20)
                    .into_iter()
                    .find(|r| r.0 >= 80 && r.0 < 130)
                    .unwrap();
                let bar = col(4).into_iter().find(|r| r.0 >= 80 && r.0 < 130).unwrap();
                seen.push((pill, bar));
            }
            assert_eq!(seen[0], seen[1], "rtl {rtl} {open:?}");
            assert_eq!(seen[0].0, (88, 124), "the pill: {seen:?}");
            assert_eq!(seen[0].1, (96, 116), "the bar: {seen:?}");
        }
        let _ = (w, edge);
    }
}

/// AC-SB-6: a group folds by its height and its opacity: mid-way the rows under it have moved
/// part of the way and its rows are fainter than at rest; reduced motion jumps.
#[test]
fn ac_sb_6_a_group_folds_by_height_and_opacity() {
    gpu();
    let t0 = Instant::now();
    let mut e = Expand::new(true, t0);
    e.set(false, t0);
    let next_title = |now: Instant| {
        gpu();
        let groups = [Some((e, now)), None, None];
        at(
            sidebar_with(data(false, BOTH), None, &groups),
            "COLLECTIONS",
        )
        .y
    };
    let (open, closed) = (next_title(t0), next_title(t0 + Duration::from_secs(1)));
    let mid = next_title(t0 + Duration::from_millis(60));
    assert!(closed < open - 100.0, "{open} {closed}");
    assert!(
        mid < open - 1.0 && mid > closed + 1.0,
        "{open} {mid} {closed}"
    );
    // opacity: the first row's label (Timeline, still inside the shrinking box) is fainter than at
    // rest a moment into the fold
    use crate::themes::{self, SAPPHIRE};
    themes::set(&SAPPHIRE);
    let strongest = |groups: &[Option<Motion>]| -> u32 {
        gpu();
        let px = shot::render(sidebar_with(data(false, BOTH), None, groups), 300, 300);
        let mut best = 0;
        for y in 92..120usize {
            for x in 62..120usize {
                let i = (y * 300 + x) * 4;
                best = best.max(u32::from(px[i]) + u32::from(px[i + 1]) + u32::from(px[i + 2]));
            }
        }
        best
    };
    let rest = strongest(&[]);
    let early = strongest(&[Some((e, t0 + Duration::from_millis(40))), None, None]);
    assert!(early < rest, "early {early} rest {rest}");
    // reduced motion: no motion at all
    crate::motion::set_reduced(true);
    let mut r = Expand::new(true, t0);
    r.set(false, t0);
    assert!(!r.moving(t0 + Duration::from_millis(1)));
    crate::motion::set_reduced(false);
}

/// AC-SB-1: Trash and Settings stay at the bottom, one under the other, as rows (the board's 672
/// and 710 in a 760 card).
#[test]
fn ac_sb_1_trash_and_settings_sit_at_the_bottom_as_rows() {
    let size = Size::new(300.0, 760.0);
    let texts = shot::texts_at(sidebar(data(false, BOTH)), size);
    let y = |t: &str| texts.iter().find(|(_, s)| s == t).unwrap().0.center_y();
    assert!(
        (y("Settings") - (760.0 - BOTTOM - ROW_H / 2.0)).abs() < 1.5,
        "{texts:?}"
    );
    assert!((y("Settings") - y("Trash") - (ROW_H + ROW_SPACE)).abs() < 0.5);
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
    let beside = |e: Expand, now: Instant, collapsed: bool| -> f32 {
        gpu();
        let v = row![
            sidebar_with(data(collapsed, BOTH), Some((e, now)), &[]),
            text("MARK")
        ];
        at(v.into(), "MARK").x
    };
    let mid = beside(e, t0 + Duration::from_millis(60), false);
    assert!(mid > RAIL && mid < WIDTH, "{mid}");
    assert!((beside(e, t0 + Duration::from_secs(1), false) - WIDTH).abs() < 1.0);
    // closing: back to the rail
    let t1 = t0 + Duration::from_secs(2);
    e.set(false, t1);
    let mid = beside(e, t1 + Duration::from_millis(40), true);
    assert!(mid > RAIL && mid < WIDTH, "closing: {mid}");
}

/// AC-ML-3 (EXPAND): what is under a group (the next title) moves with its height.
#[test]
fn ac_ml_3_a_group_opens_by_height_and_the_footer_follows() {
    gpu();
    let t0 = Instant::now();
    let mut e = Expand::new(false, t0);
    e.set(true, t0);
    let title = |now: Instant| {
        gpu();
        let groups = [Some((e, now)), None];
        at(
            sidebar_with(data(false, BOTH), None, &groups),
            "COLLECTIONS",
        )
        .y
    };
    let (closed, open) = (title(t0), title(t0 + Duration::from_secs(1)));
    let mid = title(t0 + Duration::from_millis(70));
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
        let mut d = data(false, BOTH);
        d.groups[0].items[1].lit = Some(lit);
        let px = shot::render(sidebar(d), WIDTH as u32, 300);
        // the second row's middle, between its label and its count
        let (x, y) = (
            WIDTH as usize / 2,
            (88.0 + ROW_H + ROW_SPACE + ROW_H / 2.0) as usize,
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

/// AC-POLISH-4: a long label (English or Arabic) is cut with "…" before it reaches the count
/// or the card's edge: no text is drawn past its own box, and the box is inside the card.
#[test]
fn ac_polish_4_long_labels_stop_short_of_the_card_edge() {
    const EN: &str = "A very long smart album name that never fits in the sidebar";
    const AR: &str = "ألبوم ذكي باسم طويل جدًا لا يتسع له الشريط الجانبي أبدًا";
    for (label, rtl) in [(EN, false), (AR, true)] {
        let _dir = crate::dir::scope(rtl);
        let view = || {
            let mut d = data(false, BOTH);
            d.groups[0].items[1].label = label;
            d.groups[0].items[0].label = label;
            sidebar(d)
        };
        let past = shot::drawn_past_their_box(view(), SIZE);
        assert!(past.is_empty(), "{past:?}");
        let texts = shot::texts_at(view(), SIZE);
        let cut: Vec<_> = texts.iter().filter(|(_, t)| t.ends_with('…')).collect();
        assert_eq!(cut.len(), 2, "{texts:?}");
        for (b, t) in cut {
            // inside the pill, clear of the card's edge
            assert!(b.x >= SLOT && b.x + b.width <= WIDTH - SLOT, "{t}: {b:?}");
        }
    }
}

/// AC-POLISH-5: nav rows 36 high and 38 apart (the rail's tiles: the icons keep their y when the
/// sidebar collapses), 14 px labels (the open one 600), 20 px icons; titles stay UPPERCASE (owner)
/// in `text_sub`, quieter than the rows' 80 % text.
#[test]
fn ac_polish_5_rows_are_38_apart_and_titles_upper_case() {
    use iced::font::Weight;
    assert_eq!((ROW_H, ROW_H + ROW_SPACE, GLYPH), (36.0, 38.0, 20.0));
    assert_eq!((LABEL.size, LABEL.weight), (14.0, Weight::Normal));
    assert_eq!((LABEL_ON.size, LABEL_ON.weight), (14.0, Weight::Semibold));
    let texts = shot::texts_at(sidebar(data(false, BOTH)), SIZE);
    let y = |t: &str| texts.iter().find(|(_, s)| s == t).unwrap().0.center_y();
    assert!((y("Videos") - y("Music") - 38.0).abs() < 0.5, "{texts:?}");
    assert!(texts.iter().any(|(_, t)| t == "YOUR MEDIA"), "{texts:?}");
    crate::themes::set(&crate::themes::SAPPHIRE);
    assert!(c().text_sub.a < themes::nav_ink().a);
}

#[test]
fn rows_send_their_message_and_the_card_is_its_width() {
    // the second row of Your media: the Collapse row, its gap, the title and one row, in the middle
    let got = shot::click(
        sidebar(data(false, BOTH)),
        SIZE,
        iced::Point::new(
            60.0,
            TOP + ROW_H + TOGGLE_GAP + HEAD_H + ROW_H + ROW_SPACE + ROW_H / 2.0,
        ),
    );
    assert_eq!(got, vec![Msg::Go("Music")]);
    assert_eq!(shot::right_edge(sidebar(data(false, BOTH)), SIZE), WIDTH);
    assert_eq!(shot::right_edge(sidebar(data(true, BOTH)), SIZE), RAIL);
}
