// SPDX-License-Identifier: GPL-3.0-or-later
//! What's new (AC-ONBOARD-10): the same card, the release's five rows, Full changelog and Continue.
use iced::widget::{Space, column, container};
use iced::{Center, Element, Fill};
use lucidra_kit::button::Kind;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, text};

use super::{Message, TITLE, footer, frame, g, hint, row_card};
use crate::app::State;
use crate::app::VERSION;
use crate::i18n::{self, Strings};
use crate::onboarding::Msg;
use crate::onboarding::whats_new::{major_minor, rows};

pub(super) fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    // (from an update: "Updated" and the arrow; from About or Activity: the version alone, D8)
    let from = state.news.as_ref().and_then(|n| n.from.as_deref());
    let (left, right) = match from {
        Some(from) => (
            text::accent(Role::META_STRONG, s.wn_updated),
            text::muted(Role::META, format!("{from} → {VERSION}")),
        ),
        None => (
            text::accent(Role::META_STRONG, s.wn_updated).color(iced::Color::TRANSPARENT),
            text::muted(Role::META, i18n::fmt(s.wn_version, &[&VERSION])),
        ),
    };
    let header = dir::row([
        // (no "Updated" when opened by hand: the version alone, at the end as ever)
        match from {
            Some(_) => left.into(),
            None => Space::new().into(),
        },
        Space::new().width(Fill).into(),
        right.into(),
    ])
    .align_y(Center)
    .into();
    let head = dir::row([
        icon::icon(Icon::Sparkles, 40.0).color(c().accent).into(),
        column![
            container(text::text(
                TITLE,
                i18n::fmt(s.wn_title, &[&major_minor(VERSION)])
            ))
            .width(Fill)
            .align_x(dir::start()),
            container(text::sub(Role::EMPTY_BODY, s.wn_sub))
                .width(Fill)
                .align_x(dir::start()),
        ]
        .spacing(4)
        .width(Fill)
        .into(),
    ])
    .spacing(14)
    .align_y(Center);
    let list = column(
        rows(s)
            .into_iter()
            .map(|r| row_card(r.icon, r.title, r.line, Space::new().into())),
    )
    .spacing(8);
    let body = column![head, list].spacing(14).into();
    let foot = footer(
        kit_button::button(
            kit_button::label(s.wn_changelog).font(text::weight(iced::font::Weight::Semibold)),
            Kind::Quiet,
            Some(g(Msg::Changelog)),
        ),
        None,
        kit_button::dialog(s.wn_continue, 115.0, Kind::Accent, g(Msg::Continue)),
        hint(&[("Enter", Some(s.wn_continue)), ("Esc", Some(s.close))]),
    );
    frame(state, header, body, foot)
}
