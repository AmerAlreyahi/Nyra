// SPDX-License-Identifier: GPL-3.0-or-later
//! A labelled check box (the delete card's "Don't ask again", `docs/research/2026-12-17-local-
//! delete-card.png`): a 16 px rounded square with a 1.5 px edge, the accent filled with a tick
//! while on; the label after it, in reading order. One press target (the box and its label), one
//! focus stop.
use iced::widget::{Space, button, container};
use iced::{Border, Center, Element};

use super::icon::{Icon, icon};
use super::text::text;
use super::themes::{c, on};
use super::tokens::{Role, radius, space};

const BOX: f32 = 16.0;

/// The check box with `label`; a press sends `on_press` (the host flips the value).
pub fn checkbox<'a, Message: Clone + 'a>(
    label: impl iced::widget::text::IntoFragment<'a>,
    checked: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let accent = c().accent;
    let mark: Element<'a, Message> = match checked {
        true => icon(Icon::Check, 12.0).color(on(accent)).into(),
        false => Space::new().into(),
    };
    let square = container(mark)
        .center(BOX)
        .style(move |_| container::Style {
            background: checked.then(|| accent.into()),
            border: Border {
                color: if checked { accent } else { c().text_muted },
                width: 1.5,
                radius: 4.0.into(),
            },
            ..container::Style::default()
        });
    let row = super::dir::row([
        square.into(),
        text(Role::ROW_DESC, label).color(c().text_sub).into(),
    ])
    .spacing(space::GAP)
    .align_y(Center);
    super::focus::press(
        button(row)
            .padding([2.0, 0.0])
            .style(|_, _| button::Style::default()),
        radius::CONTROL,
        Some(on_press),
    )
    .into()
}
