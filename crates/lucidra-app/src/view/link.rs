// SPDX-License-Identifier: GPL-3.0-or-later
//! The "Open a link" dialog (docs/specs/player-features.md AC-PF-9, `design/canvas/player-v04` 11).
use iced::widget::{column, container};
use iced::{Element, Fill};
use lucidra_core::film;
use lucidra_kit::fade::Shift;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, space};
use lucidra_kit::{button, dir, field, focus, keycap, media, modal, scale, segmented, text};

use crate::app::links::{FIELD, LinkMsg, OPEN_BUTTON};
use crate::app::{Message, State};
use crate::i18n::{self, Strings};

const WIDTH: f32 = 520.0;

fn on(m: LinkMsg) -> Message {
    Message::Link(m)
}

fn card<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let line = |words: &'a str, bad: bool| -> Element<'a, Message> {
        let room = WIDTH - 2.0 * space::PAGE[1];
        let lines = text::broken(Role::ROW_DESC, words, room).into_iter();
        column(lines.map(|l| match bad {
            true => text::error(Role::ROW_DESC, l).into(),
            false => text::sub(Role::ROW_DESC, l).into(),
        }))
        .width(Fill)
        .align_x(dir::start())
        .into()
    };
    let form = &state.link;
    let address = field::input("https://", &form.text, false, form.bad)
        .id(FIELD)
        .on_input(|t| on(LinkMsg::Typed(t)))
        .on_submit(on(LinkMsg::Open))
        .width(Fill);
    let note = match form.bad {
        true if film::link(&form.text).is_some_and(|l| film::is_web_page(&l)) => {
            line(s.p_cant_link_hint, true)
        }
        true => line(s.p_link_bad, true),
        false => line(s.p_link_note, false),
    };
    modal::pad(vec![
        modal::header(s.p_link, None, Message::CloseModal),
        line(s.p_link_d, false),
        address.into(),
        note,
        modal::buttons(vec![
            button::button(
                button::label(s.m_cancel),
                button::Kind::Elevated,
                Some(Message::CloseModal),
            ),
            button::regular(s.m_open, true, Some(on(LinkMsg::Open))),
        ]),
    ])
}

/// The dialog over `base`.
pub fn over<'a>(
    base: Element<'a, Message>,
    state: &'a State,
    s: &'static Strings,
    (alpha, shift): (f32, Shift),
    inert: bool,
) -> Element<'a, Message> {
    let draw = move || {
        modal::over_fading(
            base,
            || focus::scope(modal::card(card(state, s), WIDTH)),
            Message::CloseModal,
            alpha,
            shift,
            inert,
        )
    };
    match state.video.covers() {
        true => media::chrome_dark(draw),
        false => draw(),
    }
}

/// The Open button of the Videos and Music pages (AC-PF-14): its menu holds a file, a link, a playlist.
/// As tall as the switch it stands beside, its words the same size.
pub fn open_button<'a>(s: &'static Strings) -> Element<'a, Message> {
    let face = dir::row(vec![
        text::text(Role::CONTROL, s.m_open).into(),
        icon::icon(Icon::ChevronDown, 14.0)
            .color(c().text_sub)
            .into(),
    ])
    .spacing(6)
    .align_y(iced::Center);
    // (the button's own room above and below its face is 4 each)
    let tall = segmented::track_height() - 8.0;
    let face = container(face).padding([0.0, 6.0]).center_y(tall);
    let b = button::button(face, button::Kind::Beside, Some(Message::OpenMenu));
    container(b).id(OPEN_BUTTON).into()
}

/// How wide [`open_button`] is.
fn open_width(s: &'static Strings) -> f32 {
    text::width(
        s.m_open,
        text::size(Role::CONTROL),
        text::font(Role::CONTROL),
    ) + scale::len(50.0)
        + 2.0
}

/// The room [`beside`] takes from the head's end for the button.
pub fn beside_width(s: &'static Strings) -> f32 {
    open_width(s) + 12.0
}

/// The link card's width, and what is left of it for its words' lines when it only says why not.
pub const CARD_W: f32 = 600.0;
pub const ROW_CORNER: f32 = 10.0;
const WHY_ROOM: f32 = CARD_W - 100.0;

/// The search found a link: play it, by its button or Enter (AC-PF-15), or say why not (AC-PF-16).
pub fn play_row<'a>(link: &str, s: &'static Strings) -> Element<'a, Message> {
    let page = film::is_web_page(link);
    let (glyph, ink, title, lines) = match page {
        true => (
            Icon::Info,
            c().text_sub,
            s.p_cant_play,
            text::broken(Role::ROW_DESC, s.p_cant_link_hint, WHY_ROOM),
        ),
        false => (
            Icon::Play,
            c().accent,
            s.sr_play_link,
            vec![i18n::fmt(s.sr_play_link_d, &[&film::link_host(link)])],
        ),
    };
    let lines = lines
        .into_iter()
        .map(|l| text::sub(Role::ROW_DESC, l).into());
    let words = column![
        text::text(Role::ROW_TITLE, title).color(c().text),
        column(lines).align_x(dir::start()),
    ]
    .spacing(2)
    .width(Fill)
    .align_x(dir::start());
    let mut row = vec![icon::icon(glyph, 20.0).color(ink).into(), words.into()];
    if !page {
        let play = on(LinkMsg::Play(link.to_string()));
        row.push(
            container(keycap::keycap::<Message>("Enter"))
                .width(56)
                .into(),
        );
        row.push(button::regular(s.m_play, true, Some(play)));
    }
    container(dir::row(row).spacing(14).align_y(iced::Center))
        .width(Fill)
        .padding([12.0, 16.0])
        .style(move |_| container::Style {
            background: (!page).then(|| c().accent_soft.into()),
            border: iced::Border::default().rounded(ROW_CORNER),
            ..container::Style::default()
        })
        .into()
}

/// The Open button before a page's own switch.
pub fn beside<'a>(switch: Element<'a, Message>, s: &'static Strings) -> Element<'a, Message> {
    dir::row(vec![open_button(s), switch])
        .spacing(12)
        .align_y(iced::Center)
        .into()
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
