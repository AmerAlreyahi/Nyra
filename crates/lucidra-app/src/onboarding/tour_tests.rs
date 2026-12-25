// SPDX-License-Identifier: GPL-3.0-or-later
use iced::{Point, Rectangle, Size};

use super::*;

const WINDOW: Size = Size::new(1280.0, 800.0);
const NOTE: Size = Size::new(360.0, 180.0);

fn at(x: f32, y: f32, w: f32, h: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(w, h))
}

fn all() -> Vec<(Anchor, Rectangle)> {
    Anchor::ALL
        .map(|a| (a, at(10.0, 10.0, 40.0, 20.0)))
        .to_vec()
}

#[test]
fn ac_onboard_9_a_mark_without_a_target_is_skipped_and_the_count_follows() {
    let mut t = Tour::new(false);
    let mut found = all();
    found.retain(|(a, _)| !matches!(a, Anchor::Tile | Anchor::Rail));
    t.found(found);
    assert_eq!(
        t.marks,
        [
            Anchor::Pill,
            Anchor::Search,
            Anchor::Sidebar,
            Anchor::Settings
        ]
    );
    assert_eq!(t.count(), (1, 4));
}

#[test]
fn ac_onboard_9_the_coach_mark_is_the_pill_alone() {
    let mut t = Tour::new(true);
    t.found(all());
    assert_eq!(t.marks, [Anchor::Pill]);
    let mut none = Tour::new(true);
    none.found(Vec::new());
    assert!(none.current().is_none());
}

#[test]
fn ac_onboard_9_a_target_in_the_bar_gets_the_note_under_it_kept_inside() {
    let pill = at(1050.0, 14.0, 80.0, 28.0);
    let (p, side) = place(pill, NOTE, WINDOW);
    assert_eq!(side, Side::Top);
    assert!(p.y > pill.y + pill.height);
    assert!(p.x + NOTE.width <= WINDOW.width);
}

#[test]
fn ac_onboard_9_a_side_target_gets_the_note_toward_the_centre() {
    let (p, side) = place(at(20.0, 143.0, 240.0, 38.0), NOTE, WINDOW);
    assert_eq!(side, Side::Left);
    assert!(p.x > 260.0);
    let (p, side) = place(at(1240.0, 190.0, 12.0, 24.0), NOTE, WINDOW);
    assert_eq!(side, Side::Right);
    assert!(p.x + NOTE.width < 1240.0);
}

#[test]
fn ac_onboard_9_the_shortcut_reads_for_the_platform() {
    let k = shortcut("K");
    assert_eq!(
        k,
        if cfg!(target_os = "macos") {
            "⌘K"
        } else {
            "Ctrl K"
        }
    );
}

#[test]
fn ac_onboard_9_mark_three_names_people_only_while_faces_are_on() {
    let s = crate::i18n::s();
    assert_eq!(Anchor::Sidebar.body(s, true), s.tour_3_d);
    assert_eq!(Anchor::Sidebar.body(s, false), s.tour_3_d_nopeople);
}
