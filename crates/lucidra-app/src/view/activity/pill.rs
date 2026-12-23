// SPDX-License-Identifier: GPL-3.0-or-later
//! The status pill at the title bar's end (design H2, idle Q1): a small capsule that says what is
//! happening and opens the Activity card. Pure function of the activity model (`headline`).
use iced::widget::{Space, button, container};
use iced::{Border, Center, Element};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, radius};
use lucidra_kit::{dir, focus, text, tooltip};

use super::words::{fmt, fmt_raw, percent, problems, title};
use crate::activity::notices::What;
use crate::activity::{Card, Headline, Msg, Update, headline};
use crate::app::{Message, State};
use crate::i18n::Strings;

/// The click target's height; idle it is a square of this side.
pub const TARGET: f32 = 34.0;
/// Idle: the Q1 capsule.
const IDLE: (f32, f32) = (14.0, 6.0);
/// Busy: the capsule's height and the mini bar's size.
const BUSY_H: f32 = 26.0;
const MINI: (f32, f32) = (16.0, 3.0);

/// What the pill, its tooltip and its accessible name say (AC-ACT-1a).
pub fn words(state: &State, s: &'static Strings) -> String {
    let a = &state.activity;
    let pct = percent(state.index_share.get(0, state.now));
    match headline(a) {
        Headline::Idle => match a.notices.len() {
            0 => s.act_idle.to_string(),
            1 => s.act_notices_one.to_string(),
            n => fmt(s.act_notices_n, &[&n]),
        },
        Headline::Indexing(_) => {
            let (n, of) = a.indexing.as_ref().map_or((1, 1), |i| i.folders);
            fmt(s.l_indexing, &[&n, &of, &pct])
        }
        Headline::Paused(_) => fmt(s.act_paused_pill, &[&pct]),
        Headline::UpdateReady => match &a.update {
            Update::Ready { version } => fmt(s.act_ready, &[version]),
            _ => s.act_pill_update.to_string(),
        },
        Headline::Downloading(share) => match &a.update {
            Update::Downloading { version, .. } => {
                fmt(s.act_downloading_pill, &[version, &percent(share)])
            }
            _ => s.act_pill_update.to_string(),
        },
        Headline::SaverPaused(_) => s.act_saver_pill.to_string(),
        Headline::Done => s.act_done_pill.to_string(),
        Headline::Error(n) => {
            // (the newest error: indexing's own words with the count, else the notice's title)
            match a
                .notices
                .iter()
                .find(|x| x.severity == crate::activity::Severity::Error)
            {
                Some(x) if !matches!(x.what, What::IndexingStopped { .. }) => title(x, s),
                _ => fmt_raw(s.act_error_pill, &[&problems(n, s)]),
            }
        }
    }
}

/// The capsule with its words for `Headline` (no button around it).
fn face<'a>(state: &State, s: &'static Strings, h: Headline) -> Element<'a, Message> {
    let pct = |share: f32| {
        text::own(
            Role::META_STRONG,
            super::words::ltr(format!("{} %", percent(share))),
        )
        .size(12.0)
        .color(c().text)
    };
    let glided = state.index_share.get(0, state.now);
    let capsule = |content: Element<'a, Message>| -> Element<'a, Message> {
        container(content)
            .height(BUSY_H)
            .padding([0.0, 12.0])
            .center_y(BUSY_H)
            .style(|_| container::Style {
                background: Some(c().hover.into()),
                border: Border::default().rounded(radius::FULL),
                ..container::Style::default()
            })
            .into()
    };
    match h {
        Headline::Idle => idle_capsule(),
        Headline::Indexing(_) => capsule(
            dir::row([
                pct(glided).into(),
                super::bars::bar(glided, MINI.0.into(), MINI.1),
            ])
            .spacing(8)
            .align_y(Center)
            .into(),
        ),
        // (the download's share: it outranks indexing, D8)
        Headline::Downloading(share) => capsule(
            dir::row([
                pct(share).into(),
                super::bars::bar(share, MINI.0.into(), MINI.1),
            ])
            .spacing(8)
            .align_y(Center)
            .into(),
        ),
        Headline::UpdateReady => update_capsule(s),
        Headline::Paused(_) => capsule(
            dir::row([
                icon::icon(Icon::Pause, 12.0).color(c().text_sub).into(),
                pct(glided).into(),
            ])
            .spacing(6)
            .align_y(Center)
            .into(),
        ),
        Headline::SaverPaused(_) => icon::icon(Icon::BatteryLow, 18.0).color(fixed::WARN).into(),
        Headline::Done => icon::icon(Icon::Check, 18.0).color(fixed::SUCCESS).into(),
        Headline::Error(n) => capsule(
            dir::row([
                icon::icon(Icon::Alert, 14.0).color(fixed::DANGER).into(),
                text::own(Role::META_STRONG, n.to_string())
                    .size(12.0)
                    .color(c().text)
                    .into(),
            ])
            .spacing(6)
            .align_y(Center)
            .into(),
        ),
    }
}

/// An update waits for a restart (`pill-final-update`): an accent-tinted capsule with a 6 px dot
/// and "Update".
fn update_capsule<'a>(s: &'static Strings) -> Element<'a, Message> {
    let accent = c().accent;
    let dot = container(Space::new().width(6.0).height(6.0)).style(move |_| container::Style {
        background: Some(accent.into()),
        border: Border::default().rounded(radius::FULL),
        ..container::Style::default()
    });
    container(
        dir::row([
            dot.into(),
            text::text(Role::META_STRONG, s.act_pill_update)
                .size(11.0)
                .color(accent)
                .into(),
        ])
        .spacing(6)
        .align_y(Center),
    )
    .height(BUSY_H - 2.0)
    .padding([0.0, 11.0])
    .center_y(BUSY_H - 2.0)
    .style(move |_| container::Style {
        background: Some(iced::Color { a: 0.16, ..accent }.into()),
        border: Border::default().rounded(radius::FULL),
        ..container::Style::default()
    })
    .into()
}

/// Q1: a 14 x 6 capsule, the accent at 42 %, a faint static glow round it.
fn idle_capsule<'a>() -> Element<'a, Message> {
    let accent = c().accent;
    let dot =
        container(Space::new().width(IDLE.0).height(IDLE.1)).style(move |_| container::Style {
            background: Some(iced::Color { a: 0.42, ..accent }.into()),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        });
    container(dot)
        .padding([3.0, 3.0])
        .style(move |_| container::Style {
            background: Some(iced::Color { a: 0.10, ..accent }.into()),
            border: Border::default().rounded(radius::FULL),
            ..container::Style::default()
        })
        .into()
}

/// The pill in the title bar: a 34 px target (it keeps its pressed tone while its card is open),
/// the tooltip below it, a keyboard stop with the id `act-pill`.
pub fn pill<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let h = headline(&state.activity);
    let open = state.card == Some(Card::Activity);
    let body = container(face(state, s, h)).center_y(TARGET);
    let b = button(body)
        .height(TARGET)
        .padding([0.0, 4.0])
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: match (open, hot) {
                    (true, _) => Some(c().hover.into()),
                    (false, true) => Some(
                        iced::Color {
                            a: c().hover.a * 0.6,
                            ..c().hover
                        }
                        .into(),
                    ),
                    _ => None,
                },
                border: Border::default().rounded(radius::CONTROL + 1.0),
                ..button::Style::default()
            }
        });
    let msg = Message::Activity(Msg::Toggle(Card::Activity));
    let stop = focus::press(b, radius::CONTROL, Some(msg)).id(Card::Activity.opener());
    // (its card is open: the card says it, a tooltip would lie over it, owner 2026-12-23)
    tooltip::shown_if(
        !open,
        stop,
        words(state, s),
        iced::widget::tooltip::Position::Bottom,
    )
}
