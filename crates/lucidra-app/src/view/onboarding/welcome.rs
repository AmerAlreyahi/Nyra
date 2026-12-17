// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 1: Welcome (the hero strip, the promise, the three kinds of media).
use iced::widget::{Space, container};
use iced::{Border, Center, Color, Element, Fill, Gradient, Radians};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, text};

use super::{Message, heading, note};
use crate::i18n::Strings;

/// The hero strip's four pictures: their width and the two colours of their wash, top to bottom
/// (a mountain sky, a portrait's warmth, a sunset, a green field: the boards' four).
// ponytail: the board shows four sample photos; the app ships none, so the strip is four soft
// washes in the same colours (a listed difference). Real thumbnails need the scan, which has not
// run at step 1.
const PICTURES: [(f32, [f32; 3], [f32; 3]); 4] = [
    (190.0, [0.45, 0.62, 0.86], [0.30, 0.44, 0.26]),
    (120.0, [0.78, 0.56, 0.44], [0.20, 0.25, 0.38]),
    (180.0, [0.42, 0.27, 0.75], [0.92, 0.54, 0.44]),
    (66.0, [0.46, 0.56, 0.40], [0.74, 0.82, 0.58]),
];

fn picture<'a>(width: f32, top: [f32; 3], bottom: [f32; 3]) -> Element<'a, Message> {
    let rgb = |c: [f32; 3]| Color::from_rgb(c[0], c[1], c[2]);
    container(Space::new().width(width).height(120))
        .style(move |_| container::Style {
            background: Some(
                Gradient::Linear(
                    iced::gradient::Linear::new(Radians(std::f32::consts::PI))
                        .add_stop(0.0, rgb(top))
                        .add_stop(1.0, rgb(bottom)),
                )
                .into(),
            ),
            border: Border::default().rounded(14),
            ..container::Style::default()
        })
        .into()
}

/// A kind of media as a chip: the accent on its soft tint.
fn chip<'a>(glyph: Icon, label: &'a str) -> Element<'a, Message> {
    container(
        dir::row([
            icon::icon(glyph, 16.0).color(c().accent).into(),
            text::accent(Role::CONTROL, label).into(),
        ])
        .spacing(8)
        .align_y(Center),
    )
    .padding([9.0, 16.0])
    .style(|_| container::Style {
        background: Some(c().accent_soft.into()),
        border: Border::default().rounded(999),
        ..container::Style::default()
    })
    .into()
}

pub(super) fn view<'a>(s: &'static Strings) -> Element<'a, Message> {
    let strip = dir::row(PICTURES.iter().map(|(w, t, b)| picture(*w, *t, *b)))
        .spacing(8)
        .width(Fill);
    iced::widget::column![
        container(strip).clip(true),
        heading(s.ob_w_title, s.ob_w_body),
        dir::row([
            chip(Icon::Picture, s.ob_photos),
            chip(Icon::Film, s.videos),
            chip(Icon::Music, s.music),
        ])
        .spacing(8),
        note(Icon::Lock, s.ob_w_note),
    ]
    .spacing(16)
    .into()
}
