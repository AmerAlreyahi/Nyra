// SPDX-License-Identifier: GPL-3.0-or-later
//! `brand/options`: the three accent proposals on Daylight and Sapphire surfaces and the three
//! logo proposals at 16–128 px (`design/brand/README.md`), for the owner's pick.
use iced::widget::{Space, column, container, svg};
use iced::{Border, Color, Element, Fill};
use lucidra_kit::icon::Icon;
use lucidra_kit::testing::ThemeId;
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{button, dir, media, text};

use crate::brand::{Accent, Logo};
use crate::mock::t;
use crate::{REVIEW, Screen};

pub fn screens() -> Vec<Screen> {
    vec![Screen::new("brand", "options", REVIEW, options)]
}

fn hex(c: Color) -> String {
    let [r, g, b, _] = c.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn swatch(fill: Color, side: f32) -> Element<'static, ()> {
    container(Space::new())
        .width(side)
        .height(side)
        .style(move |_| {
            container::Style::default()
                .background(fill)
                .border(Border::default().rounded(side / 2.0))
        })
        .into()
}

/// One accent on one theme's card surface.
fn panel(accent: Accent, theme: ThemeId) -> Element<'static, ()> {
    media::themed(accent.theme(theme), move || {
        let name = match theme {
            ThemeId::Daylight => "Daylight",
            ThemeId::Sapphire => "Sapphire",
        };
        let colours = c();
        container(
            column![
                text::sub(Role::CARD_TITLE, name),
                dir::row(vec![
                    swatch(colours.accent, 22.0),
                    text::own(Role::ROW_TITLE, hex(colours.accent))
                        .font(text::mono(iced::font::Weight::Medium))
                        .into(),
                ])
                .spacing(8)
                .align_y(iced::Center),
                dir::row(vec![
                    button::regular(t("Open", "فتح"), true, Some(())),
                    media::primary_button(Icon::Play, Some(())),
                ])
                .spacing(10)
                .align_y(iced::Center),
                container(text::accent(Role::CONTROL, t("Selected", "محدد")))
                    .padding([4, 10])
                    .style(|_| container::Style::default()
                        .background(c().accent_soft)
                        .border(Border::default().rounded(radius::CONTROL))),
            ]
            .spacing(12)
            .width(Fill)
            .align_x(dir::start()),
        )
        .padding(14)
        .width(Fill)
        .style(|_| container::Style {
            background: Some(c().widget.into()),
            border: Border {
                color: c().rim,
                width: 1.0,
                radius: radius::CARD.into(),
            },
            ..container::Style::default()
        })
        .into()
    })
}

fn accent_column(accent: Accent) -> Element<'static, ()> {
    column![
        text::own(Role::CARD_HEADING, accent.label()).color(c().text),
        dir::row(vec![
            panel(accent, ThemeId::Daylight),
            panel(accent, ThemeId::Sapphire),
        ])
        .spacing(10),
    ]
    .spacing(10)
    .width(Fill)
    .align_x(dir::start())
    .into()
}

fn logo_column(logo: Logo) -> Element<'static, ()> {
    let sizes = [16.0, 32.0, 64.0, 128.0];
    let marks = sizes.map(|px| -> Element<'static, ()> {
        column![
            container(svg(logo.handle()).width(px).height(px)).center_y(128),
            text::sub(Role::META, format!("{}", px as u32)),
        ]
        .spacing(6)
        .align_x(iced::Center)
        .into()
    });
    // the mark on both themes' cards (taskbar-like sizes)
    let on = |theme: ThemeId| -> Element<'static, ()> {
        media::themed(Accent::Iris.theme(theme), move || {
            container(
                dir::row([16.0, 24.0, 32.0, 48.0].map(|px| -> Element<'static, ()> {
                    svg(logo.handle()).width(px).height(px).into()
                }))
                .spacing(14)
                .align_y(iced::Center),
            )
            .padding(14)
            .width(Fill)
            .align_x(dir::start())
            .style(|_| container::Style {
                background: Some(c().widget.into()),
                border: Border {
                    color: c().rim,
                    width: 1.0,
                    radius: radius::CARD.into(),
                },
                ..container::Style::default()
            })
            .into()
        })
    };
    column![
        text::own(Role::CARD_HEADING, logo.label()).color(c().text),
        dir::row(marks).spacing(18).align_y(iced::Bottom),
        on(ThemeId::Daylight),
        on(ThemeId::Sapphire),
    ]
    .spacing(12)
    .width(Fill)
    .align_x(dir::start())
    .into()
}

fn section(title: &'static str, body: Element<'static, ()>) -> Element<'static, ()> {
    column![text::sub(Role::SECTION, title), body]
        .spacing(12)
        .align_x(dir::start())
        .into()
}

fn options() -> Element<'static, ()> {
    let note = t(
        "Proposals for the owner (design/brand/README.md). Screens use accent A and logo A until one is chosen.",
        "مقترحات للمالك (design/brand/README.md). تستخدم الشاشات اللون A والشعار A حتى يتم الاختيار.",
    );
    let page = column![
        text::text(Role::PAGE_HEAD, t("Brand options", "خيارات الهوية")).color(c().text),
        text::sub(Role::PAGE_SUB, note),
        Space::new().height(12),
        section(
            t("ACCENT", "اللون المميز"),
            dir::row(Accent::ALL.map(accent_column)).spacing(24).into(),
        ),
        Space::new().height(20),
        section(
            t("LOGO", "الشعار"),
            dir::row(Logo::ALL.map(logo_column)).spacing(24).into(),
        ),
    ]
    .spacing(6)
    .align_x(dir::start())
    .padding([28, 32]);
    container(page)
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style::default().background(themes::c().bg))
        .into()
}
