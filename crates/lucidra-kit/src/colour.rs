// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/colour.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The one colour control (owner rule: a colour button opening a picker, not
//! a row of swatches; the design has none): `swatch`, a 34x34 `.oc-btn` with
//! the colour as an 18 px dot (`accent` edge while its picker is open), and
//! the picker itself is `colour_picker`. `recent`: the screen colour
//! picker's last colours, the picker's dots in one row.
use iced::widget::{Space, button, container, row};
use iced::{Border, Color, Element, Fill};

use super::themes::c;
use super::tokens::{radius, size, space};

/// Linear blend from a toward b by t (0..=1).
pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}

const DOT: f32 = 18.0;
const DOT_E: f32 = 20.0;
const CHIP: f32 = 22.0;
/// The colour picker's width (`colour_picker::WIDTH`): the popovers that hold it are this wide.
pub const PICKER_W: f32 = super::colour_picker::WIDTH;

/// A round dot of `colour` with a `rim` edge (white reads on a light page).
fn dot<'a, Message: 'a>(colour: Color, d: f32) -> Element<'a, Message> {
    container(Space::new().width(d).height(d))
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: Border::default()
                .rounded(radius::FULL)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        })
        .into()
}

/// The swatch's mark: the colour as a filled rounded square (a round dot read as a record
fn mark<'a, Message: 'a>(colour: Color, side: f32) -> Element<'a, Message> {
    container(Space::new().width(side).height(side))
        .style(move |_| container::Style {
            background: Some(colour.into()),
            border: Border::default()
                .rounded(radius::MENU_ITEM)
                .width(1)
                .color(c().rim),
            ..container::Style::default()
        })
        .into()
}

pub fn swatch<'a, Message: Clone + 'a>(
    colour: Color,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    swatch_face(false, colour, open, on_press)
}

/// Style E toolbar colour button (`.ib.cl2` + `.sw2`): the swatch with a 20 px
/// mark, 10 px corners, no fill at rest and a `rim` edge (`accent` when open).
pub fn swatch_e<'a, Message: Clone + 'a>(
    colour: Color,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    swatch_face(true, colour, open, on_press)
}

/// The swatch button; `floating` = style E (Snip's toolbar), else Settings' and the Studio's.
fn swatch_face<'a, Message: Clone + 'a>(
    floating: bool,
    colour: Color,
    open: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    // dimmed (no press) as the icon buttons are
    let colour = match on_press {
        Some(_) => colour,
        None => colour.scale_alpha(0.4),
    };
    let corner = if floating {
        radius::TRACK
    } else {
        radius::CONTROL
    };
    super::focus::press(
        button(container(mark(colour, if floating { DOT_E } else { DOT })).center(Fill))
            .width(size::ICON_BUTTON)
            .height(size::ICON_BUTTON)
            .padding(0)
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                let (fill, rest, edge) = if floating {
                    (c().hover, None, c().rim)
                } else {
                    (c().elevated_hover, Some(c().elevated), c().elevated_border)
                };
                let edge = if open { c().accent } else { edge };
                button::Style {
                    background: if hot { Some(fill) } else { rest }.map(Into::into),
                    border: Border::default().rounded(corner).width(1).color(edge),
                    ..button::Style::default()
                }
            }),
        if floating {
            radius::TRACK
        } else {
            radius::FULL
        },
        on_press,
    )
    .into()
}

/// One colour to pick: a 22 px dot, ringed in `text` when `chosen`.
fn chip<'a, Message: Clone + 'a>(colour: Color, chosen: bool, on: Message) -> Element<'a, Message> {
    super::focus::press(
        button(dot(colour, CHIP))
            .padding(2)
            .style(move |_, status| button::Style {
                background: matches!(status, button::Status::Hovered).then(|| c().hover.into()),
                border: Border::default()
                    .rounded(radius::FULL)
                    .width(if chosen { 2 } else { 0 })
                    .color(c().text),
                ..button::Style::default()
            }),
        radius::FULL,
        Some(on),
    )
    .into()
}

/// The colour picker's last colours, newest first, in one row: a click
/// sends `on` with its place in `colours`.
pub fn recent<'a, Message: Clone + 'a>(
    colours: &[[u8; 3]],
    on: impl Fn(usize) -> Message,
) -> Element<'a, Message> {
    let chip = |(i, &[r, g, b]): (usize, &[u8; 3])| chip(Color::from_rgb8(r, g, b), false, on(i));
    row(colours.iter().enumerate().map(chip))
        .spacing(space::TRACK_GAP)
        .into()
}

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;
