// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 6: Ready (what Start will apply, the tour, the way back to the guide).
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::button::Kind;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, text};

use super::{Message, TITLE, g, note};
use crate::app::State;
use crate::i18n::{self, Strings};
use crate::onboarding::Msg;
use crate::onboarding::model::Guide;

/// One summary row: its name at the start, its value at the end (muted when off).
fn line<'a>(name: &'a str, value: String, dim: bool) -> Element<'a, Message> {
    container(
        dir::row([
            text::sub(Role::CHOICE_DESC, name).size(13).into(),
            Space::new().width(Fill).into(),
            match dim {
                true => text::muted(Role::CHOICE_TITLE, value).into(),
                false => text::text(Role::CHOICE_TITLE, value).into(),
            },
        ])
        .align_y(Center),
    )
    .padding([9.0, 14.0])
    .width(Fill)
    .style(|_| container::Style {
        background: Some(lucidra_kit::themes::raised().into()),
        border: Border::default().rounded(10),
        ..container::Style::default()
    })
    .into()
}

fn on_off(on: bool, s: &'static Strings) -> (String, bool) {
    (if on { s.ob_on } else { s.ob_off }.to_string(), !on)
}

pub(super) fn view<'a>(
    state: &'a State,
    guide: &'a Guide,
    s: &'static Strings,
) -> Element<'a, Message> {
    let d = guide.draft;
    let theme = match state.theme().id {
        "sapphire" => s.th_sapphire,
        "titanium" => s.th_titanium,
        "amethyst" => s.th_amethyst,
        "emerald" => s.th_emerald,
        "rose" => s.th_rose,
        "graphite" => s.th_graphite,
        "daylight" => s.th_daylight,
        _ => s.th_sandstone,
    };
    let glass = match state.glass_style() {
        lucidra_core::settings::GlassStyle::Tinted => s.glass_tinted,
        lucidra_core::settings::GlassStyle::Liquid => s.glass_liquid,
        lucidra_core::settings::GlassStyle::Smoked => s.glass_smoked,
    };
    let rows = [
        (
            s.ob_r_folders,
            i18n::fmt(s.ob_n_folders, &[&guide.ticked()]),
            false,
        ),
        (s.ob_m_cat, on_off(d.categories, s).0, !d.categories),
        (s.ob_r_bg, on_off(d.background, s).0, !d.background),
        (s.ob_r_faces, on_off(d.faces, s).0, !d.faces),
        (
            s.ob_r_look,
            i18n::fmt(s.ob_look_value, &[&theme, &glass]),
            false,
        ),
        (s.ob_r_updates, on_off(d.update_check, s).0, !d.update_check),
    ];
    let head = dir::row([
        icon::icon(Icon::Check, 30.0).color(c().accent).into(),
        column![
            container(text::text(TITLE, s.ob_r_title))
                .width(Fill)
                .align_x(dir::start()),
            container(text::sub(Role::EMPTY_BODY, s.ob_r_body))
                .width(Fill)
                .align_x(dir::start()),
        ]
        .spacing(4)
        .width(Fill)
        .into(),
    ])
    .spacing(14)
    .align_y(Center);
    let tour = dir::row([
        text::sub(Role::EMPTY_BODY, s.ob_r_tour_q)
            .width(Fill)
            .into(),
        kit_button::labelled(
            Icon::Sparkles.glyph(),
            s.ob_r_tour,
            kit_button::labelled_width(s.ob_r_tour),
            Kind::Elevated,
            false,
            Some(g(Msg::TakeTour)),
        ),
    ])
    .spacing(12)
    .align_y(Center);
    column![
        head,
        column(rows.into_iter().map(|(n, v, dim)| line(n, v, dim))).spacing(6),
        tour,
        note(Icon::Info, s.ob_r_reopen),
    ]
    .spacing(14)
    .into()
}
