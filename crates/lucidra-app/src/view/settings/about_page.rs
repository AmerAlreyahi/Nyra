// SPDX-License-Identifier: GPL-3.0-or-later
//! The About page (canvas `SettingsModal-About`): the app's card (logo, name, version, build,
//! links), the licence (its text bundled, shown in the page), who made it, and what it is built
//! on (the bundled assets, then every Rust library Lucidra's crates use directly).

use super::*;
use iced::widget::column;

/// The version, as Cargo has it.
pub(crate) const VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
/// The licence id (Cargo's), and its bundled text.
pub(crate) const LICENCE: &str = env!("CARGO_PKG_LICENSE");
pub(crate) const LICENCE_TEXT: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../LICENSE"));
/// The repository (Cargo's) and the author's profile: opened only by a click.
pub(crate) const REPO: &str = env!("CARGO_PKG_REPOSITORY");
const PROFILE: &str = "https://github.com/AmerAlreyahi";
/// Every Rust library the crates use directly, `name<TAB>licence` a line
/// (`scripts/third-party.py` writes it; a test keeps it current).
pub(crate) const LIBRARIES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/third-party.txt"
));

const NAME: Role = role(20.0, Weight::Semibold);
const MONO: Role = Role {
    size: 12.0,
    weight: Weight::Normal,
    mono: true,
};
/// The licence pills' width, the lists' height.
const PILL_W: f32 = 170.0;
const LIST_H: f32 = 220.0;
const LICENCE_H: f32 = 300.0;

/// The bundled assets and libraries: (name, what it is for, licence); the licence texts are in
/// `LICENSES/`.
fn bundled(s: &'static Strings) -> [(&'static str, &'static str, &'static str); 6] {
    [
        ("mpv", s.cr_mpv, "GPL-2.0-or-later"),
        ("FFmpeg", s.cr_ffmpeg, "LGPL-2.1-or-later"),
        ("OpenCircle kit", s.cr_kit, "MIT"),
        ("Lucide icons", s.cr_lucide, "ISC"),
        (
            "Inter, JetBrains Mono, Noto Sans Arabic",
            s.cr_fonts,
            "OFL-1.1",
        ),
        ("libjpeg-turbo", s.cr_jpeg, "BSD-3-Clause, IJG, Zlib"),
    ]
}

/// The libraries as (name, licence).
pub(crate) fn libraries() -> impl Iterator<Item = (&'static str, &'static str)> {
    LIBRARIES.lines().filter_map(|l| l.split_once('\t'))
}

/// The pill a licence's id sits in.
fn id_pill<'a>(id: &'a str) -> Element<'a, Message> {
    container(lucidra_kit::chip::pill(id, true, None))
        .width(PILL_W)
        .align_x(dir::end())
        .into()
}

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
                chip(LICENCE, Message::AboutLicence(!state.about_licence)),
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

    let toggle = [s.view_licence, s.hide_licence][usize::from(state.about_licence)];
    let mut licence = column![setting_row(
        LICENCE,
        s.licence_d,
        container(setting_row::action(
            toggle,
            Kind::Elevated,
            Some(Message::AboutLicence(!state.about_licence)),
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into(),
        Spot::Licence,
        mark,
    )]
    .spacing(4);
    // (the whole text shapes only while it is open)
    if state.about_licence {
        licence = licence.push(
            container(
                container(
                    lucidra_kit::scroll::scroll(
                        container(text::own(MONO, LICENCE_TEXT)).padding([12, 14]),
                    )
                    .height(LICENCE_H),
                )
                .width(Fill)
                .style(|_| container::Style {
                    background: Some(c().hover.into()),
                    border: Border::default().rounded(12),
                    ..container::Style::default()
                }),
            )
            .padding(MARK_PAD),
        );
    }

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

    let mut credits = column![
        heading(s.made_by_others),
        container(lines(sub(DESC, s.made_by_others_d))).padding([0.0, MARK_PAD]),
    ]
    .spacing(4);
    for (name, what, id) in bundled(s) {
        credits = credits.push(
            container(
                dir::row([
                    column![text::own(CHOICE, name), lines(sub(DESC, what))]
                        .spacing(2)
                        .width(Fill)
                        .align_x(dir::start())
                        .into(),
                    id_pill(id),
                ])
                .spacing(12)
                .align_y(Center),
            )
            .padding([4.0, MARK_PAD]),
        );
    }
    let libs = libraries().map(|(name, id)| {
        dir::row([
            container(text::own(DESC, name))
                .width(Fill)
                .align_x(dir::start())
                .into(),
            text::own(MONO, id).color(c().text_sub).into(),
        ])
        .spacing(12)
        .align_y(Center)
        .into()
    });
    let count = libraries().count();
    credits = credits
        .push(hairline())
        .push(container(text::text(CHOICE, i18n::fmt(s.credits_libs, &[&count]))).padding(MARK_PAD))
        .push(
            container(
                lucidra_kit::scroll::scroll(column(libs).spacing(8).padding([0.0, 4.0]))
                    .height(LIST_H),
            )
            .padding([0.0, MARK_PAD]),
        );

    vec![
        container(card).padding(MARK_PAD).into(),
        licence.into(),
        container(author).padding(MARK_PAD).into(),
        markable(credits, marked_by(mark, Spot::Credits)),
    ]
}
