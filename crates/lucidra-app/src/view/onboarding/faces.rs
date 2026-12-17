// SPDX-License-Identifier: GPL-3.0-or-later
//! The face grouping opt-in confirm (`people.md` AC-PEOPLE-1b, the board `smart-faces-confirm`):
//! one card, built here once; Settings › People uses the same function. The switch flips only
//! after "Turn on face grouping".
use iced::widget::{Space, button, column, container, opaque};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::button::Kind;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, focus, text};

use super::{Message, g};
use crate::i18n::Strings;
use crate::onboarding::Msg;

/// The confirm: `faces_ask_t`, the one action with its line, and Cancel (focused, so Enter cancels).
/// Over a dim that takes the press (a press outside is Cancel).
pub fn confirm<'a>(s: &'static Strings) -> Element<'a, Message> {
    let action = focus::press(
        button(
            dir::row([
                icon::icon(Icon::Scan, 20.0).color(c().accent).into(),
                column![
                    container(text::text(Role::CHOICE_TITLE, s.faces_ask_a))
                        .width(Fill)
                        .align_x(dir::start()),
                    container(text::sub(Role::CHOICE_DESC, s.faces_ask_d))
                        .width(Fill)
                        .align_x(dir::start()),
                ]
                .spacing(2)
                .width(Fill)
                .into(),
            ])
            .spacing(12)
            .align_y(Center),
        )
        .width(Fill)
        .padding([12.0, 14.0])
        .style(|_, _| button::Style {
            background: Some(themes::selected().into()),
            border: Border::default().rounded(12),
            ..button::Style::default()
        }),
        12.0,
        Some(g(Msg::FacesConfirmed)),
    );
    let card = container(
        column![
            container(text::sub(Role::CHOICE_DESC, s.faces_ask_t))
                .width(Fill)
                .align_x(dir::start()),
            action,
            dir::row([
                text::muted(Role::CHOICE_DESC, s.faces_ask_slow).into(),
                Space::new().width(Fill).into(),
                kit_button::cancel(
                    kit_button::label(s.m_cancel).font(text::weight(iced::font::Weight::Semibold)),
                    Kind::Quiet,
                    g(Msg::FacesCancelled),
                ),
            ])
            .align_y(Center),
        ]
        .spacing(10),
    )
    .width(420)
    .padding(12)
    .style(|_| lucidra_kit::modal::card_style(16.0));
    // (the dim over the guide: a press on it cancels)
    iced::widget::stack![
        iced::widget::mouse_area(container(Space::new().width(Fill).height(Fill)).style(|_| {
            container::Style {
                background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.35).into()),
                ..container::Style::default()
            }
        }))
        .on_press(g(Msg::FacesCancelled)),
        container(opaque(card))
            .width(Fill)
            .height(Fill)
            .center(Fill),
    ]
    .into()
}
