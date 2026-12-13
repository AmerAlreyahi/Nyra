// SPDX-License-Identifier: GPL-3.0-or-later
//! The review and break findings of the OLED mode (`docs/reviews/2026-12-13-oled-mode.md`), one
//! test each: a control's grey against a surface's black, the toggle, the selected fill, the
//! mode card's preview and layout.

use iced::widget::container;
use iced::{Color, Element, Length};

use crate::themes::{self, OLED, SAPPHIRE};
use crate::{button, now_playing, table, testing::shot, theme_preview};

fn render(theme: &'static themes::Theme, view: Element<'static, ()>, w: u32, h: u32) -> Vec<u8> {
    themes::set(theme);
    let px = shot::render(view, w, h);
    themes::set(&SAPPHIRE);
    px
}

fn at(px: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [px[i], px[i + 1], px[i + 2]]
}

/// AC-OLED-5 (review High): an On toggle in OLED shows its knob: black on the white track.
#[test]
fn ac_oled_5_an_on_toggle_has_a_visible_knob() {
    let (w, h) = (60, 30);
    let view = container(button::toggle(true, Some(())))
        .center(Length::Fill)
        .into();
    let px = render(&OLED, view, w, h);
    let row: Vec<[u8; 3]> = (0..w).map(|x| at(&px, w, x, h / 2)).collect();
    let first_white = row
        .iter()
        .position(|p| *p == [255; 3])
        .expect("a white track");
    let knob = row[first_white..].iter().position(|p| *p == [0; 3]);
    let last_white = row.iter().rposition(|p| *p == [255; 3]).unwrap();
    assert!(
        knob.is_some_and(|k| first_white + k < last_white),
        "a black knob inside the white track: {row:?}"
    );
}

/// AC-OLED-4 (review Medium): `track` is a surface and black in OLED (a table header, an art
/// placeholder); `control()` is the grey of a control (an Off toggle's track).
#[test]
fn ac_oled_4_track_is_a_surface_and_control_is_the_grey() {
    assert_eq!(OLED.c.track, Color::BLACK);
    let head = table::table(
        iced::widget::Space::new()
            .width(Length::Fill)
            .height(20)
            .into(),
        vec![],
    );
    let px = render(&OLED, head, 80, 40);
    assert!(
        px.chunks(4).all(|p| p[..3] == [0, 0, 0]),
        "a table header is black"
    );
    let art = now_playing::art::<()>(None, 40.0, 6.0);
    let px = render(&OLED, art, 40, 40);
    assert!(
        px.chunks(4).any(|p| p[..3] == [0x14; 3]) == false,
        "art placeholder is no grey tile"
    );
    themes::set(&OLED);
    assert_eq!(themes::control().into_rgba8()[..3], [0x14; 3]);
    themes::set(&SAPPHIRE);
    assert_eq!(
        themes::control(),
        SAPPHIRE.c.track,
        "other themes: control is track"
    );
}

/// AC-OLED-5 (review Low): a white fill (OLED's primary button) gets a visible hover, and its
/// ink is the one `on_accent` everywhere.
#[test]
fn ac_oled_5_the_white_accent_has_a_hover_and_one_ink() {
    assert_ne!(button::brighter(Color::WHITE), Color::WHITE);
    themes::set(&OLED);
    assert_eq!(themes::on(Color::WHITE), themes::on_accent());
    assert_eq!(themes::on_accent(), Color::BLACK);
    themes::set(&SAPPHIRE);
    assert_eq!(themes::on_accent(), crate::tokens::fixed::ON_ACCENT);
}

/// AC-OLED-5 (break B5): one selected fill in OLED, white 10 %, whichever token a widget reads.
#[test]
fn ac_oled_5_one_selected_fill() {
    themes::set(&OLED);
    let a = themes::selected().a;
    themes::set(&SAPPHIRE);
    assert_eq!(OLED.c.accent_soft.a, a);
    assert_eq!(OLED.c.accent_soft.r, 1.0);
    assert_eq!(OLED.c.card_selected.into_rgba8()[..3], [0x1a; 3]);
}

/// AC-OLED-1 (break B2): the OLED mode card's picture is flat black with white bars: no hue,
/// no slate blue.
#[test]
fn ac_oled_1_the_oled_preview_is_neutral() {
    let view = theme_preview::mini_window(&OLED, &OLED, 140.0);
    let px = render(&OLED, view, 200, 140);
    assert!(
        px.chunks(4).all(|p| p[0] == p[1] && p[1] == p[2]),
        "a coloured pixel in the OLED preview"
    );
    assert!(px.chunks(4).any(|p| p[0] > 200), "the white bars show");
}

/// AC-OLED-1 (review: the chosen card is a fill, not a ring): the chosen OLED mode card's edge
/// pixel is its 10 % fill, not the white ring.
#[test]
fn ac_oled_4_the_chosen_mode_card_is_a_fill_not_a_ring() {
    let card = theme_preview::mode_card::<()>((&OLED, &OLED), "OLED", "Pure black", true, ());
    let (w, h) = (200, 200);
    let px = render(&OLED, container(card).width(Length::Fill).into(), w, h);
    let edge = at(&px, w, 0, 100);
    assert!(edge[0] < 0x40, "no white ring at the card's edge: {edge:?}");
}

/// Review B3: the check badge on a chosen mode card stays a circle at the width of four cards in
/// a row, whether the quiet line is short (it shared the row and squeezed the badge) or long
/// (Arabic-length: it wrapped and fell out of the card), in every theme.
#[test]
fn b3_the_mode_card_badge_is_a_circle_when_narrow() {
    for theme in [&SAPPHIRE, &themes::DAYLIGHT, &OLED] {
        for desc in [
            "Always light",
            "Always light and a long quiet line that wraps",
        ] {
            let card = theme_preview::mode_card::<()>((theme, theme), "Light", desc, true, ());
            let (w, h) = (150u32, 260u32);
            let px = render(
                theme,
                container(card).width(Length::Fixed(150.0)).into(),
                w,
                h,
            );
            // the badge: the accent at the right end of the name's row, under the preview
            let accent = theme.c.accent.into_rgba8();
            let pts: Vec<(u32, u32)> = (156..186)
                .flat_map(|y| (100..w - 4).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = at(&px, w, x, y);
                    (0..3).all(|k| p[k].abs_diff(accent[k]) < 8)
                })
                .collect();
            assert!(!pts.is_empty(), "{}: no badge", theme.id);
            let span = |f: fn(&(u32, u32)) -> u32| {
                pts.iter().map(f).max().unwrap() - pts.iter().map(f).min().unwrap()
            };
            let (bw, bh) = (span(|p| p.0), span(|p| p.1));
            assert!(
                bw.abs_diff(bh) <= 1,
                "{} / {desc}: badge {bw}x{bh}",
                theme.id
            );
        }
    }
}

/// AC-OLED-4 (review Medium): a menu over media (`Face::Glass`: the Viewer's, the Player's) is
/// plain #000000 in OLED, as the app's flat menus are, over a bright picture.
#[test]
fn ac_oled_4_a_menu_over_media_is_plain_black() {
    use iced::widget::{Space, stack};
    for scrolling in [false, true] {
        // (built in OLED: the view is chosen when it is built)
        themes::set(&OLED);
        let menu = match scrolling {
            false => crate::chrome::menu::<()>(100.0, vec![Space::new().height(40).into()]),
            true => crate::chrome::menu_scrolling::<()>(
                100.0,
                80.0,
                vec![Space::new().height(200).into()],
            ),
        };
        let bright = container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style::default().background(Color::from_rgb(1.0, 0.2, 0.2)));
        let view = stack![bright, container(menu).center(Length::Fill)].into();
        let px = render(&OLED, view, 160, 100);
        assert_eq!(at(&px, 160, 80, 50), [0, 0, 0], "scrolling: {scrolling}");
    }
}
