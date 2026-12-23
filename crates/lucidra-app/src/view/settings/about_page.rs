// SPDX-License-Identifier: GPL-3.0-or-later
//! The About page (canvas `SettingsAbout-Approved-B1-2`, owner 2026-12-15): everything centred, top
//! to bottom: the logo on a glow of the accent, the name, the tagline, three pills (version,
//! build, licence), three links (Source code, Licence, Credits) and the creator's chip. All three
//! open in the browser, on a click: the repository, `LICENSE` and `CREDITS.md` on GitHub (owner,
//! 2026-12-15: no text in the page).

use super::*;
use iced::widget::column;

/// The version, as Cargo has it.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The licence id (Cargo's).
pub(crate) const LICENCE: &str = env!("CARGO_PKG_LICENSE");
/// The repository (Cargo's) and the author's profile: opened only by a click.
pub(crate) const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub(crate) const PROFILE: &str = "https://github.com/AmerAlreyahi";
/// The licence and the third-party credits, as the files on `main`: opened only by a click.
pub(crate) const LICENCE_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/LICENSE");
pub(crate) const CREDITS_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/blob/main/CREDITS.md");

/// The board's type: the name 36 / 700 (its -0.02em tracking is not available: iced has no letter
/// spacing), the tagline 15, a pill 12, a link 14, the creator's name 14 / 600, its line 12, GitHub 13.
const NAME: Role = role(36.0, Weight::Bold);
const TAGLINE: Role = role(15.0, Weight::Normal);
const LINK: Role = role(14.0, Weight::Normal);
const CREATOR: Role = role(14.0, Weight::Semibold);
const GITHUB: Role = role(13.0, Weight::Normal);
/// The logo and its glow: the logo 120 px in a 200 px box; the glow is the accent at 6.5 % in its
/// middle fading on a smooth curve to nothing at 190 px, past the box (owner 2026-12-16: softer,
/// spread more, no edge); the name sits 8 px up into the box's bottom (`margin-top: -8px`), so
/// the box is laid out 192 px tall.
const LOGO: u32 = 120;
const HALO_W: f32 = 200.0;
const HALO_H: f32 = 192.0;
const HALO_MIDDLE: f32 = 100.0;
const HALO_RADIUS: f32 = 190.0;
const HALO_PEAK: f32 = 0.065;
/// The creator's photo, in logical px (the ring and its gap add 4 px a side).
const PHOTO: f32 = 36.0;
/// The line the chip was sized for before the role replaced it (owner 2026-12-16: same width).
const WAS: &str = "Creator · @AmerAlreyahi";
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

/// The creator's chip: the photo in its accent ring, the name over the role (owner
/// 2026-12-16: "Solution Architect", no handle; the chip keeps its old width), a thin
/// divider and the GitHub link; a pill with the pills' fill and edge.
fn creator<'a>(state: &State, s: &'static Strings) -> Element<'a, Message> {
    let who = column![
        text::own(CREATOR, "Amer Alreyahi"),
        text::text(SMALL, s.about_creator).color(c().text_sub),
    ]
    .align_x(dir::start());
    // the chip keeps the width it had with "Creator · @handle"; a longer role (a translation)
    // widens it
    let line = |x: &str| text::width(x, text::size(SMALL), text::font(SMALL));
    let room = line(WAS).max(line(s.about_creator)).ceil();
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
            container(who).width(room).into(),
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
        lucidra_kit::fade::picture(lucidra_kit::logo::logo(LOGO))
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
            Message::OpenLink(LICENCE_URL),
        ),
        link(Icon::Heart, s.about_credits, Message::OpenLink(CREDITS_URL)),
        link(
            Icon::Sparkles,
            s.about_whats_new,
            Message::ShowWhatsNew(None),
        ),
    ])
    // (24 between the links, 8 + 8 of it inside each)
    .spacing(8);
    column![
        logo,
        text::own(NAME, s.app_name),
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

/// About (AC-SET-7, AC-SET-8, AC-ABOUT-1..6). `mark` is unused: the licence and credits rows
/// of the search open this page, and the page is one card.
pub(super) fn about<'a>(
    state: &'a State,
    _mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Element<'a, Message> {
    container(hero(state, s)).padding([BOX_TOP, PAGE_X]).into()
}
