// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 4: Look (the eight real theme previews as in Settings › Appearance, and the glass styles).
//! A click applies live; Left / Right walk the previews (`app/guide.rs`).
use iced::widget::{button, column, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_core::settings::GlassStyle;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::theme_preview::mini_window;
use lucidra_kit::themes::{self, DAYLIGHT, SAPPHIRE, THEMES, Theme, c};
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, focus, text};

use super::{Message, g, heading};
use crate::app::State;
use crate::i18n::{self, Strings};
use crate::onboarding::Msg;

/// A preview's size: the boards' 86 x 54.
const PREVIEW_W: f32 = 86.0;
const PREVIEW_H: f32 = 54.0;

/// The themes of one mode, the mode's own default first (the order Settings › Appearance draws).
pub(super) fn group(light: bool) -> Vec<&'static Theme> {
    let mut items: Vec<&'static Theme> = THEMES.into_iter().filter(|t| t.light == light).collect();
    items.sort_by_key(|t| t.id != DAYLIGHT.id && t.id != SAPPHIRE.id);
    items
}

/// All eight, the light group first: the order Left / Right walk.
pub fn theme_order() -> Vec<&'static Theme> {
    let mut all = group(true);
    all.extend(group(false));
    all
}

/// A theme's name in the app's language.
fn name(id: &str, s: &'static Strings) -> &'static str {
    match id {
        "sapphire" => s.th_sapphire,
        "titanium" => s.th_titanium,
        "amethyst" => s.th_amethyst,
        "emerald" => s.th_emerald,
        "rose" => s.th_rose,
        "graphite" => s.th_graphite,
        "daylight" => s.th_daylight,
        _ => s.th_sandstone,
    }
}

/// The accent check by the chosen name (the app's own selection style).
fn check<'a>() -> Element<'a, Message> {
    container(icon::icon(Icon::Check, 11.0).color(themes::on(c().accent)))
        .center(16)
        .style(|_| container::Style {
            background: Some(c().accent.into()),
            border: Border::default().rounded(8),
            ..container::Style::default()
        })
        .into()
}

fn preview<'a>(t: &'static Theme, chosen: bool, s: &'static Strings) -> Element<'a, Message> {
    let mini = container(mini_window(t, t, PREVIEW_H))
        .width(PREVIEW_W)
        .padding(2)
        .style(move |_| container::Style {
            border: Border::default().rounded(12).width(2).color(match chosen {
                true => c().accent,
                false => iced::Color::TRANSPARENT,
            }),
            ..container::Style::default()
        });
    let mut label: Vec<Element<'a, Message>> = Vec::new();
    if chosen {
        label.push(check());
    }
    label.push(match chosen {
        true => text::text(Role::CHOICE_DESC, name(t.id, s))
            .font(text::weight(iced::font::Weight::Semibold))
            .into(),
        false => text::sub(Role::CHOICE_DESC, name(t.id, s)).into(),
    });
    focus::press(
        button(column![mini, dir::row(label).spacing(6).align_y(Center)].spacing(6))
            .padding(0)
            .style(|_, _| button::Style::default()),
        12.0,
        Some(g(Msg::Theme(t.id))),
    )
    .into()
}

/// "When it is light · 2 themes" and its previews.
fn group_view<'a>(light: bool, shown: &str, s: &'static Strings) -> Element<'a, Message> {
    let items = group(light);
    let heading_line = dir::row([
        text::text(
            Role::CHOICE_DESC,
            if light { s.when_light } else { s.when_dark },
        )
        .font(text::weight(iced::font::Weight::Semibold))
        .into(),
        text::sub(Role::CHOICE_DESC, i18n::fmt(s.themes_n, &[&items.len()])).into(),
    ])
    .spacing(6);
    let previews = items.into_iter().map(|t| preview(t, t.id == shown, s));
    column![heading_line, dir::row(previews).spacing(12)]
        .spacing(8)
        .into()
}

fn glass_card<'a>(style: GlassStyle, now: GlassStyle, s: &'static Strings) -> Element<'a, Message> {
    let (title, line) = match style {
        GlassStyle::Tinted => (s.glass_tinted, s.ob_g_tinted),
        GlassStyle::Liquid => (s.glass_liquid, s.ob_g_liquid),
        GlassStyle::Smoked => (s.glass_smoked, s.ob_g_smoked),
    };
    let chosen = style == now;
    let words = column![
        container(if chosen {
            text::accent(Role::CHOICE_TITLE, title)
        } else {
            text::text(Role::CHOICE_TITLE, title)
        })
        .width(Fill)
        .align_x(dir::start()),
        container(text::sub(Role::CHOICE_DESC, line))
            .width(Fill)
            .align_x(dir::start()),
    ]
    .spacing(2);
    focus::press(
        button(words)
            .width(Fill)
            .padding(Padding::from([10.0, 12.0]))
            .style(move |_, status| {
                let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: Some(match (chosen, hot) {
                        (true, _) => themes::selected().into(),
                        (false, true) => c().hover.into(),
                        _ => themes::raised().into(),
                    }),
                    border: Border::default().rounded(12),
                    ..button::Style::default()
                }
            }),
        12.0,
        Some(g(Msg::Glass(style))),
    )
    .into()
}

pub(super) fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let shown = state.theme().id;
    let now = state.glass_style();
    column![
        heading(s.ob_l_title, s.ob_l_body),
        group_view(true, shown, s),
        group_view(false, shown, s),
        dir::row([
            glass_card(GlassStyle::Tinted, now, s),
            glass_card(GlassStyle::Liquid, now, s),
            glass_card(GlassStyle::Smoked, now, s),
        ])
        .spacing(10),
    ]
    .spacing(12)
    .into()
}
