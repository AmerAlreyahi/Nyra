// SPDX-License-Identifier: GPL-3.0-or-later
//! The "Open a link" dialog (docs/specs/player-features.md AC-PF-9, `design/canvas/player-v04` 11).
use iced::widget::container;
use iced::{Element, Fill};
use lucidra_kit::fade::Shift;
use lucidra_kit::tokens::{Role, fixed};
use lucidra_kit::{button, dir, field, focus, media, modal, text};

use crate::app::links::{FIELD, LinkMsg};
use crate::app::{Message, State};
use crate::i18n::Strings;

const WIDTH: f32 = 520.0;

fn on(m: LinkMsg) -> Message {
    Message::Link(m)
}

fn card<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let line = |words: &'a str, bad: bool| -> Element<'a, Message> {
        let words = match bad {
            true => text::text(Role::ROW_DESC, words).color(fixed::DANGER),
            false => text::sub(Role::ROW_DESC, words),
        };
        container(words).width(Fill).align_x(dir::start()).into()
    };
    let form = &state.link;
    let address = field::input("https://", &form.text, false, form.bad)
        .id(FIELD)
        .on_input(|t| on(LinkMsg::Typed(t)))
        .on_submit(on(LinkMsg::Open))
        .width(Fill);
    let note = match form.bad {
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
