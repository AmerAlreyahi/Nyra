// SPDX-License-Identifier: GPL-3.0-or-later
//! The notice banner (N3) over the top of the content card (AC-ACT-5a), in the user's Glass style
//! (`chrome::card`; flat on the CPU renderer, with Reduce transparency and in OLED). The info
//! toast is the kit's, drawn by `view::context::copied` from the same model.
use iced::widget::{Space, container};
use iced::{Center, Element, Fill, Padding};
use lucidra_kit::button::{self as kbutton, Kind};
use lucidra_kit::icon;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{chrome, dir, icon_button, text};

use super::history::{action_label, mark};
use super::words::{detail, title};
use crate::activity::notices::Notice;
use crate::activity::{Action, Msg};
use crate::app::{Message, State};
use crate::i18n::Strings;

/// The banner's corner, and how far it is in from the card's sides and down from its top.
const RADIUS: f32 = 16.0;
const SIDE: f32 = 23.0;
const TOP: f32 = 11.0;

/// The banner for `n`: glyph, bold title, " · " detail, its action, ✕.
fn banner<'a>(n: &'a Notice, s: &'static Strings) -> Element<'a, Message> {
    let (glyph, ink) = mark(n);
    let mut words: Vec<Element<'a, Message>> =
        vec![text::own(Role::CTA, title(n, s)).color(c().text).into()];
    if let Some(d) = detail(n, s) {
        words.push(
            text::own(Role::NOTE, format!(" · {d}"))
                .color(c().text_sub)
                .into(),
        );
    }
    let mut parts: Vec<Element<'a, Message>> = vec![
        icon::icon(glyph, 15.0).color(ink).into(),
        dir::row(words).width(Fill).into(),
    ];
    if let Some(a) = n.action {
        parts.push(kbutton::button(
            container(text::text(Role::CONTROL, action_label(a, s)).color(c().text))
                .padding([1.0, 8.0]),
            Kind::Elevated,
            Some(Message::Activity(match a {
                Action::Show(_) | Action::Details | Action::TryAgain | Action::RetryUpdate => {
                    Msg::Act(n.id)
                }
            })),
        ));
    }
    parts.push(icon_button::quiet_close(
        false,
        Some(Message::Activity(Msg::HideBanner(n.id))),
    ));
    chrome::card(
        container(dir::row(parts).spacing(12).align_y(Center)).padding([9.0, 14.0]),
        RADIUS,
    )
}

/// The banner layer over the content card (nothing when there is none to show).
pub fn layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    match state.activity.notices.banner() {
        Some(n) => container(banner(n, s))
            .width(Fill)
            .height(Fill)
            .align_y(iced::alignment::Vertical::Top)
            .padding(Padding {
                top: TOP,
                left: SIDE,
                right: SIDE,
                bottom: 0.0,
            })
            .into(),
        None => Space::new().into(),
    }
}
