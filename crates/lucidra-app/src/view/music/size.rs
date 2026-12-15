// SPDX-License-Identifier: GPL-3.0-or-later
//! The Size slider of the Covers view (AC-MV-2): the four tile levels of the Timeline's zoom as
//! four steps (Ctrl + wheel steps the same levels, `Music::Wheel`).
use iced::widget::container;
use iced::{Center, Element};
use lucidra_core::music_view::{cover_at, cover_step};
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, slider, text};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{self, Music};

/// The rail's width.
const RAIL: f32 = 120.0;

/// "Size" and its slider.
pub fn control<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let step = cover_step(state.settings.library.cover_size);
    container(
        dir::row([
            text::sub(Role::META, s.mu_size).into(),
            slider::bare(0..=3, step, RAIL, false, |v| {
                Message::Library(library::Msg::MusicPage(Music::Size(cover_at(v))))
            }),
        ])
        .spacing(10)
        .align_y(Center),
    )
    .into()
}
