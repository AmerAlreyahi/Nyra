// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/option_list.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
use super::*;
use crate::testing::shot;

/// F-04: every floating menu takes its width from the one token family (design `.mn` widths).
#[test]
fn f04_menus_are_drawn_at_their_token_widths() {
    let drawn = |view: Element<'static, ()>| shot::drawn_width(view, 340, 300);
    let rows = || vec![floating_item("Copy", false, None, false, false, ())];
    assert_eq!(drawn(floating_menu(rows())), 244);
    assert_eq!(drawn(menu(vec![item("Copy", false, None, false, ())])), 244);
    assert_eq!(
        drawn(floating_menu_width(widget_e::MENU_W_GLOSSARY, rows())),
        272
    );
    assert_eq!(
        drawn(floating_menu_width(widget_e::MENU_W_REC, rows())),
        280
    );
    assert_eq!(widget_e::MENU_W, 244.0);
    assert_eq!(widget_e::MENU_W_LANG, 264.0);
    assert_eq!(widget_e::MENU_W_GLOSSARY, 272.0);
    assert_eq!(widget_e::MENU_W_REC, 280.0);
    assert_eq!(widget_e::MENU_W_MORE, 290.0);
}
