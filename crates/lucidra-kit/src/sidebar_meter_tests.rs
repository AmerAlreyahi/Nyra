// SPDX-License-Identifier: GPL-3.0-or-later
//! The footer's meter row (spec ACT, AC-ACT-6a/b): the Storage row above Trash, a glyph tile in
//! the rail, pressed like any row.
use super::*;
use crate::testing::shot;
use iced::Size;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Storage,
    Other,
}

fn side(collapsed: bool) -> Element<'static, Msg> {
    let item = |label| Item {
        icon: Icon::Folder,
        label,
        count: None,
        active: false,
        lit: None,
        on_press: Msg::Other,
        on_menu: None,
        id: None,
    };
    sidebar(Sidebar {
        groups: vec![],
        trash: item("Trash"),
        settings: item("Settings"),
        meter: Some(Meter {
            icon: Icon::Layers,
            label: "Storage",
            figure: "412 GB library".into(),
            share: 0.41,
            open: false,
            on_press: Msg::Storage,
            id: "storage-row",
            tip: "Storage · 412 GB library".into(),
        }),
        collapsed,
        toggle_label: "Collapse",
        toggle_keys: "Ctrl+B",
        on_toggle: Msg::Other,
    })
}

const SIZE: Size = Size::new(256.0, 700.0);

/// The row shows its name and figure and sits above Trash; a press on it (not on Trash) sends its
/// message.
#[test]
fn ac_act_6a_the_storage_row_sits_above_trash_and_is_pressed() {
    let texts = shot::texts_at(side(false), SIZE);
    let find = |w: &str| texts.iter().find(|(_, t)| t == w).expect(w).0;
    let (storage, trash) = (find("Storage"), find("Trash"));
    assert!(storage.y < trash.y, "{storage:?} {trash:?}");
    assert!(texts.iter().any(|(_, t)| t == "412 GB library"));
    let hit = shot::click(side(false), SIZE, iced::Point::new(60.0, storage.y + 4.0));
    assert_eq!(hit, vec![Msg::Storage]);
    let hit = shot::click(side(false), SIZE, iced::Point::new(60.0, trash.y + 4.0));
    assert_eq!(hit, vec![Msg::Other]);
}

/// AC-ACT-6a: collapsed, the row is a bare glyph tile above Trash (no words in the rail).
#[test]
fn ac_act_6a_collapsed_the_row_is_a_glyph_tile() {
    let texts = shot::texts_at(side(true), Size::new(64.0, 700.0));
    assert!(
        texts.iter().all(|(_, t)| t != "412 GB library"),
        "{texts:?}"
    );
    let hit = shot::click(
        side(true),
        Size::new(64.0, 700.0),
        iced::Point::new(32.0, 700.0 - 14.0 - 36.0 - 2.0 - 36.0 - 2.0 - 18.0),
    );
    assert_eq!(hit, vec![Msg::Storage]);
}
