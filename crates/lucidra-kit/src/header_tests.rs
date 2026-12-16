// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/header.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
#[test]
fn a_menu_bar_header_is_laid_out_the_same_in_arabic_as_in_english() {
    use crate::testing::shot;
    let size = Size::new(900.0, 40.0);
    let place = |ar: bool| -> Vec<(String, f32)> {
        let _dir = super::super::dir::scope(ar);
        let menu: Element<'static, ()> = row![
            iced::widget::text("File").width(60.0),
            iced::widget::text("Edit").width(60.0),
            iced::widget::text("View").width(60.0)
        ]
        .spacing(8.0)
        .into();
        let head = with_menu(
            super::super::logo::logo(16),
            Some(menu),
            "Title",
            false,
            Space::new(),
            Some(false),
            |_| (),
        );
        shot::texts_at(head, size)
            .into_iter()
            .map(|(r, t)| (t, r.x))
            .collect()
    };
    let (en, ar) = (place(false), place(true));
    // (the menus have fixed widths, so fonts don't matter; the title's own width differs a
    // little between the two languages' font settings on some systems: it is centred)
    let x = |v: &[(String, f32)], name: &str| v.iter().find(|(t, _)| t == name).unwrap().1;
    for name in ["File", "Edit", "View"] {
        assert_eq!(
            x(&en, name),
            x(&ar, name),
            "{name}: the same place in Arabic"
        );
    }
    assert!(
        (x(&en, "Title") - x(&ar, "Title")).abs() < 12.0,
        "the title stays centred"
    );
    for v in [&en, &ar] {
        assert!(x(v, "File") < x(v, "Edit") && x(v, "Edit") < x(v, "View"));
        assert!(x(v, "View") < x(v, "Title"));
    }
}

use super::*;
use crate::testing::shot;
use iced::Size;

/// What one click at `at` reports, by name.
fn pressing(at: (f32, f32), mode: Mode) -> Vec<String> {
    let page: Element<'_, Event> = text("page").into();
    let logo = crate::logo::logo(16);
    let view = frame(logo, "Settings", mode, page, |e| e);
    let size = Size::new(400.0, 300.0);
    let events = shot::click(view, size, iced::Point::new(at.0, at.1));
    events.iter().map(|e| format!("{e:?}")).collect()
}

fn is(got: Vec<String>, want: &[&str]) {
    assert_eq!(got, want);
}

const FREE: Mode = Mode {
    resizable: true,
    maximised: false,
};

#[test]
fn header_hit_zones_drag_buttons_and_edges() {
    // Free header area: drag; the three caption buttons at the right end.
    is(pressing((200.0, 20.0), FREE), &["Caption(Drag)"]);
    is(pressing((284.0, 20.0), FREE), &["Caption(Minimise)"]);
    is(pressing((330.0, 20.0), FREE), &["Caption(Maximise)"]);
    is(pressing((380.0, 20.0), FREE), &["Caption(Close)"]);
    // The page below does nothing.
    is(pressing((200.0, 150.0), FREE), &[]);
    // Edges and corners resize from their side.
    let edge = |x, y| pressing((x, y), FREE);
    is(edge(2.0, 150.0), &["Resize(West)"]);
    is(edge(397.0, 150.0), &["Resize(East)"]);
    is(edge(200.0, 297.0), &["Resize(South)"]);
    is(edge(200.0, 2.0), &["Resize(North)"]);
    is(edge(2.0, 2.0), &["Resize(NorthWest)"]);
    is(edge(397.0, 2.0), &["Resize(NorthEast)"]);
    is(edge(2.0, 297.0), &["Resize(SouthWest)"]);
    is(edge(397.0, 297.0), &["Resize(SouthEast)"]);
}

#[test]
fn a_fixed_or_maximised_window_has_no_edges_and_a_fixed_one_no_maximise() {
    for mode in [
        Mode {
            resizable: true,
            maximised: true,
        },
        Mode {
            resizable: false,
            maximised: false,
        },
    ] {
        is(pressing((2.0, 150.0), mode), &[]);
        is(pressing((200.0, 297.0), mode), &[]);
        is(pressing((200.0, 20.0), mode), &["Caption(Drag)"]);
    }
    // Fixed: close sits where maximise would be, one slot over.
    let fixed = Mode {
        resizable: false,
        maximised: false,
    };
    is(pressing((380.0, 20.0), fixed), &["Caption(Close)"]);
    is(pressing((330.0, 20.0), fixed), &["Caption(Minimise)"]);
}
