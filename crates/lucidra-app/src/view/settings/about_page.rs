// SPDX-License-Identifier: GPL-3.0-or-later
//! The About page (canvas `SettingsAbout-Approved-B1-2`, owner 2026-12-15): everything centred, top
//! to bottom: the logo on a glow of the accent, the name, the tagline, three pills (version,
//! build, licence), three links (Source code, Licence, Credits) and the creator's chip. Licence
//! and Credits open their text under the card (the bundled licence; the bundled assets, then
//! every Rust library Lucidra's crates use directly).

use super::*;
use iced::widget::column;

/// The version, as Cargo has it.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The licence id (Cargo's), and its bundled text.
pub(crate) const LICENCE: &str = env!("CARGO_PKG_LICENSE");
pub(crate) const LICENCE_TEXT: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../LICENSE"));
/// The repository (Cargo's) and the author's profile: opened only by a click.
pub(crate) const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub(crate) const PROFILE: &str = "https://github.com/AmerAlreyahi";
/// Every Rust library the crates use directly, `name<TAB>licence` a line
/// (`scripts/third-party.py` writes it; a test keeps it current).
pub(crate) const LIBRARIES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/assets/third-party.txt"
));

/// The board's type: the name 36 / 700 (its -0.02em tracking is not available: iced has no letter
/// spacing), the tagline 15, a pill 12, a link 14, the creator's name 14 / 600, its line 12, GitHub 13.
const NAME: Role = role(36.0, Weight::Bold);
const TAGLINE: Role = role(15.0, Weight::Normal);
const LINK: Role = role(14.0, Weight::Normal);
const CREATOR: Role = role(14.0, Weight::Semibold);
const GITHUB: Role = role(13.0, Weight::Normal);
/// The logo and its glow: the logo 120 px in a 200 px box (the glow's disc: the accent at 18 % in
/// its middle, gone at 92 px = 65 % of the box's half diagonal); the name sits 8 px up into the
/// box's bottom (`margin-top: -8px`), so the box is laid out 192 px tall.
const LOGO: u32 = 120;
const HALO_W: f32 = 200.0;
const HALO_H: f32 = 192.0;
const HALO_MIDDLE: f32 = 100.0;
const HALO_RADIUS: f32 = 92.0;
const HALO_PEAK: f32 = 0.18;
/// The creator's photo, in logical px (the ring and its gap add 4 px a side).
const PHOTO: f32 = 36.0;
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

/// The owner's photo, round, at 96 and 192 px (`assets/avatar-*.png`): the bigger one when the
/// screen would show the smaller below one pixel per pixel. Decoded once per size.
pub(crate) fn avatar(device_scale: f32) -> iced::widget::image::Handle {
    thread_local! {
        static HANDLES: [iced::widget::image::Handle; 2] = [
            lucidra_kit::logo::png_handle(include_bytes!("../../../assets/avatar-96.png")),
            lucidra_kit::logo::png_handle(include_bytes!("../../../assets/avatar-192.png")),
        ];
    }
    let big = PHOTO * device_scale > 96.0;
    HANDLES.with(|h| h[usize::from(big)].clone())
}

/// A pill of the board: 12 px `text_sub` on `hover` with the divider edge, 4 x 12 px, round.
fn pill<'a>(label: String) -> Element<'a, Message> {
    container(text::text(SMALL, label).color(c().text_sub))
        .padding([4, 12])
        .style(|_| container::Style {
            background: Some(c().hover.into()),
            border: Border::default()
                .rounded(lucidra_kit::tokens::radius::FULL)
                .width(1)
                .color(themes::edge()),
            ..container::Style::default()
        })
        .into()
}

/// A press that looks like accent text (hover and keyboard focus tint it softly), `pad` round it.
fn text_button<'a>(
    content: impl Into<Element<'a, Message>>,
    pad: [f32; 2],
    msg: Message,
) -> Element<'a, Message> {
    let b = button(content).padding(pad).style(|_, status| {
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hot.then(|| c().accent_soft.into()),
            text_color: c().accent,
            border: Border::default().rounded(8),
            ..button::Style::default()
        }
    });
    lucidra_kit::focus::press(b, 8.0, Some(msg)).into()
}

/// A link of the row: its stroke icon (16 px) and its label in the accent, 6 px apart.
fn link<'a>(icon: Icon, label: &'a str, msg: Message) -> Element<'a, Message> {
    text_button(
        dir::row([
            icon::icon(icon, 16.0).color(c().accent).into(),
            text::text(LINK, label).color(c().accent).into(),
        ])
        .spacing(6)
        .align_y(Center),
        [4.0, 8.0],
        msg,
    )
}

/// The creator's chip: the photo in its accent ring, the name over "Creator · @handle", a thin
/// divider and the GitHub link; a pill with the pills' fill and edge.
fn creator<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    let who = column![
        text::own(CREATOR, "Amer Alreyahi"),
        // (the handle isolated: a right-to-left line would move its "@" to the end)
        text::text(
            SMALL,
            format!("{} · \u{2066}@AmerAlreyahi\u{2069}", s.about_creator)
        )
        .color(c().text_sub),
    ]
    .align_x(dir::start());
    let divider = container(Space::new().width(1).height(24))
        .style(|_| container::Style::default().background(c().divider));
    let github = text_button(
        text::own(GITHUB, "GitHub").color(c().accent),
        [2.0, 6.0],
        Message::OpenLink(PROFILE),
    );
    container(
        dir::row([
            lucidra_kit::chip::avatar_ring(avatar(state.device_scale()), PHOTO),
            who.into(),
            container(divider).padding([0.0, 4.0]).into(),
            github,
        ])
        .spacing(12)
        .align_y(Center),
    )
    .padding(Padding {
        top: 4.0,
        right: 12.0,
        bottom: 4.0,
        left: 4.0,
    })
    .style(|_| container::Style {
        background: Some(c().hover.into()),
        border: Border::default()
            .rounded(lucidra_kit::tokens::radius::FULL)
            .width(1)
            .color(themes::edge()),
        ..container::Style::default()
    })
    .into()
}

/// The card, centred: logo on its glow, name, tagline, pills, links, creator.
fn hero<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let logo = container(
        iced::widget::image(lucidra_kit::logo::logo(LOGO))
            .width(LOGO as f32)
            .height(LOGO as f32),
    )
    .width(HALO_W)
    .height(HALO_H)
    .padding(Padding::ZERO.top(HALO_MIDDLE - LOGO as f32 / 2.0))
    .align_x(Center);
    let logo = lucidra_kit::glow::glow(logo, HALO_PEAK, HALO_RADIUS, HALO_MIDDLE);
    let pills = dir::row([
        pill(i18n::fmt(s.about_version, &[&VERSION])),
        pill(format!("{} {}", s.about_build, state.build_id)),
        pill(licence_id().to_string()),
    ])
    .spacing(8);
    let links = dir::row([
        link(Icon::Code, s.about_source, Message::OpenLink(REPO)),
        link(
            Icon::FileText,
            s.about_licence_link,
            Message::AboutLicence(!state.about_licence),
        ),
        link(
            Icon::Heart,
            s.about_credits,
            Message::AboutCredits(!state.about_credits),
        ),
    ])
    // (24 between the links, 8 + 8 of it inside each)
    .spacing(8);
    column![
        logo,
        text::own(NAME, "Lucidra"),
        container(text::text(TAGLINE, s.about_tagline).color(c().text_sub))
            .padding(Padding::ZERO.top(8)),
        container(pills).padding(Padding::ZERO.top(16)),
        container(links).padding(Padding::ZERO.top(20)),
        container(creator(state, s)).padding(Padding::ZERO.top(20)),
    ]
    .width(Fill)
    .align_x(Center)
    .into()
}

/// The licence's id as the board writes it ("GPL-3.0": Cargo's id less its "-or-later").
pub(crate) fn licence_id() -> &'static str {
    LICENCE.strip_suffix("-or-later").unwrap_or(LICENCE)
}

/// About (AC-SET-7, AC-SET-8, AC-ABOUT-1..6).
pub(super) fn about<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Element<'a, Message> {
    let mut panels = Vec::new();
    // (the whole text shapes only while it is open)
    if state.about_licence {
        panels.push(markable(
            column![
                text::text(H2, s.about_licence_link),
                lines(sub(DESC, s.licence_d)),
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
            ]
            .spacing(8)
            .align_x(dir::start()),
            marked_by(mark, Spot::Licence),
        ));
    }
    if state.about_credits {
        panels.push(credits(s, marked_by(mark, Spot::Credits)));
    }
    let hero = container(hero(state, s)).padding([BOX_TOP, PAGE_X]);
    match panels.is_empty() {
        true => hero.into(),
        false => column![hero, parted(panels)].into(),
    }
}

/// The third-party list: the bundled assets, then every Rust library.
fn credits<'a>(s: &'static Strings, marked: f32) -> Element<'a, Message> {
    let mut list = column![
        heading(s.made_by_others),
        container(lines(sub(DESC, s.made_by_others_d))).padding([0.0, MARK_PAD]),
    ]
    .spacing(4);
    for (name, what, id) in bundled(s) {
        list = list.push(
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
    list = list
        .push(hairline())
        .push(container(text::text(CHOICE, i18n::fmt(s.credits_libs, &[&count]))).padding(MARK_PAD))
        .push(
            container(
                lucidra_kit::scroll::scroll(column(libs).spacing(8).padding([0.0, 4.0]))
                    .height(LIST_H),
            )
            .padding([0.0, MARK_PAD]),
        );
    markable(list, marked)
}
