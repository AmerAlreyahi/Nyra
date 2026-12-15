// SPDX-License-Identifier: GPL-3.0-or-later
//! The About page (canvas `SettingsModal-About`): the app's card (logo, name, version, build,
//! links), the licence and the credits (two rows that open the files on GitHub in the browser,
//! on a click), and who made it.

use super::*;
use iced::widget::column;

/// The version, as Cargo has it.
pub(crate) const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// The licence id (Cargo's).
pub(crate) const LICENCE: &str = env!("CARGO_PKG_LICENSE");
/// The repository (Cargo's) and the author's profile: opened only by a click.
pub(crate) const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const PROFILE: &str = "https://github.com/AmerAlreyahi";
/// The licence and the third-party credits, as the files on `main`: opened only by a click.
pub(crate) const LICENCE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE");
pub(crate) const CREDITS_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/CREDITS.md");

const NAME: Role = role(20.0, Weight::Semibold);
const MONO: Role = Role {
    size: 12.0,
    weight: Weight::Normal,
    mono: true,
};
/// About (AC-SET-7, AC-SET-8).
pub(super) fn about<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let chip =
        |label: &'static str, msg: Message| lucidra_kit::chip::action(label.to_string(), msg);
    let card = dir::row([
        iced::widget::image(lucidra_kit::logo::logo(60))
            .width(60)
            .height(60)
            .into(),
        column![
            dir::row([
                text::own(NAME, "Lucidra").into(),
                lucidra_kit::chip::pill(VERSION, true, None),
            ])
            .spacing(10)
            .align_y(Center),
            lines(sub(DESC, s.about_tagline)),
            text::own(MONO, format!("{} {}", s.about_build, state.build_id)).color(c().text_sub),
            dir::row([
                chip("GitHub", Message::OpenLink(REPO)),
                chip(LICENCE, Message::OpenLink(LICENCE_URL)),
                chip(
                    s.about_privacy,
                    Message::SettingsPage(SettingsPage::Network)
                ),
            ])
            .spacing(8),
        ]
        .spacing(8)
        .width(Fill)
        .align_x(dir::start())
        .into(),
    ])
    .spacing(16)
    .align_y(Center);

    let link = |title, desc, label, url, spot| {
        setting_row(
            title,
            desc,
            container(setting_row::action(
                label,
                Kind::Elevated,
                Some(Message::OpenLink(url)),
            ))
            .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
            .into(),
            spot,
            mark,
        )
    };
    let licence = link(
        LICENCE,
        s.licence_d,
        s.view_licence,
        LICENCE_URL,
        Spot::Licence,
    );
    let credits = link(
        s.made_by_others,
        s.made_by_others_d,
        s.view_credits,
        CREDITS_URL,
        Spot::Credits,
    );

    let author = dir::row([
        container(text::text(H2, "A").color(c().accent))
            .center(52)
            .style(|_| container::Style {
                background: Some(c().accent_soft.into()),
                border: Border::default().rounded(26),
                ..container::Style::default()
            })
            .into(),
        column![
            dir::row([
                text::own(CHOICE, "Amer Alreyahi").into(),
                lucidra_kit::chip::pill("@AmerAlreyahi", true, None),
            ])
            .spacing(8)
            .align_y(Center),
            lines(sub(DESC, s.about_made)),
            dir::row([chip(s.about_profile, Message::OpenLink(PROFILE))]),
        ]
        .spacing(6)
        .width(Fill)
        .align_x(dir::start())
        .into(),
    ])
    .spacing(16)
    .align_y(Center);

    vec![
        container(card).padding(MARK_PAD).into(),
        licence,
        container(author).padding(MARK_PAD).into(),
        credits,
    ]
}
