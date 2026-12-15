// SPDX-License-Identifier: GPL-3.0-or-later
//! The title bar's search field sits centred between the window's top edge and the content card's
//! top edge (owner, 2026-12-15): the gap above equals the gap below, measured on the real render.
use iced::Size;
use lucidra_app::app::State;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::{self, Direction, ThemeId};

/// `(top gap, bottom gap)` in px: the field's top edge below the window's, and its bottom edge
/// above the content card's top edge, read down the field's end part (clear of icon and text).
fn gaps(theme: ThemeId, dir: Direction) -> (usize, usize) {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.build_id = "0000000";
    let size = Size::new(1280.0, 800.0);
    s.window_size = size;
    let (w, _, px) = testing::render_rgba(|| lucidra_app::view::view(&s), size, 1.0, theme, dir);
    let w = w as usize;
    // a column inside the field's end (LTR: right part; RTL: left part)
    let x = match dir {
        Direction::Ltr => w / 2 + 200,
        Direction::Rtl => w / 2 - 200,
    };
    let at = |y: usize| {
        let i = (y * w + x) * 4;
        [px[i], px[i + 1], px[i + 2]]
    };
    let pane = at(0);
    let differs = |y: usize| at(y).iter().zip(pane).any(|(a, b)| a.abs_diff(b) > 3);
    let top = (0..60).find(|&y| differs(y)).expect("the field");
    let bottom = (top..60).find(|&y| !differs(y)).expect("the field ends");
    let card = (bottom..80).find(|&y| differs(y)).expect("the card");
    (top, card - bottom)
}

/// Owner 2026-12-15: the field is vertically centred in the bar: top gap == bottom gap (±1 px).
#[test]
fn owner_2026_12_15_search_field_is_centred_in_the_title_bar() {
    for theme in ThemeId::ALL {
        for dir in Direction::ALL {
            let (top, bottom) = gaps(theme, dir);
            eprintln!("{} {}: top {top} bottom {bottom}", theme.id(), dir.id());
            assert!(
                top.abs_diff(bottom) <= 1,
                "{theme:?} {dir:?}: {top} vs {bottom}"
            );
        }
    }
}
