// SPDX-License-Identifier: GPL-3.0-or-later
//! The card's updates section (AC-ACT-4): a download with its figures and Pause, an update that
//! is ready with Restart now (R1), and the one plain line for every other state (D6). Pure
//! function of the activity model.
use iced::widget::{Space, column, container};
use iced::{Center, Element, Fill};
use lucidra_kit::button::{self as kbutton, Kind};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, text};

use super::bars;
use super::indexing::action;
use super::words::{fmt, percent};
use crate::activity::upd::Act;
use crate::activity::{Msg, Update};
use crate::app::{Message, State};
use crate::i18n::Strings;

/// Whole megabytes, as the card writes sizes ("38 of 90 MB").
fn mb(bytes: u64) -> u64 {
    bytes / 1_000_000
}

fn act(a: Act) -> Msg {
    Msg::Update(a)
}

/// "Restart now": the card's one filled button, as wide as its words (the kit's `Kind::Accent`
/// is a full-width call to action; the board's is compact).
fn restart<'a>(s: &'static Strings) -> Element<'a, Message> {
    use lucidra_kit::tokens::radius;
    let fill = c().accent;
    let content = dir::row([
        icon::icon(Icon::Restart, 14.0).into(),
        text::text(Role::CTA, s.act_restart_now).into(),
    ])
    .spacing(7)
    .align_y(Center);
    let b = iced::widget::button(container(content).padding([5.0, 10.0]))
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            iced::widget::button::Style {
                background: Some(
                    match hot {
                        true => lucidra_kit::button::brighter(fill),
                        false => fill,
                    }
                    .into(),
                ),
                text_color: lucidra_kit::themes::on(fill),
                border: iced::Border::default().rounded(radius::CONTROL),
                ..iced::widget::button::Style::default()
            }
        });
    lucidra_kit::focus::press(
        b,
        radius::CONTROL,
        Some(Message::Activity(act(Act::Restart))),
    )
    .into()
}

/// The glyph, the bold title and the line under it.
fn head<'a>(title: String, sub: String) -> Element<'a, Message> {
    dir::row([
        icon::icon(Icon::Download, 16.0)
            .color(c().text_muted)
            .into(),
        column![
            text::own(Role::CARD_HEADING, title).color(c().text),
            text::own(Role::META, sub).color(c().text_sub),
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start())
        .into(),
    ])
    .spacing(12)
    .into()
}

/// The section for a download or a ready update; `None` for every other state.
pub fn section<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    match &state.activity.update {
        Update::Downloading {
            version,
            got,
            total,
            paused,
            eta,
        } => {
            let share = state.activity.update.share();
            let figures = |left: bool| match (left, eta) {
                (true, Some(d)) => fmt(
                    s.act_download_sub,
                    &[
                        &percent(share),
                        &mb(*got),
                        &mb(*total),
                        &crate::activity::eta::minutes(*d),
                    ],
                ),
                _ => fmt(
                    s.act_download_part,
                    &[&percent(share), &mb(*got), &mb(*total)],
                ),
            };
            let pause = match paused {
                true => action(
                    Some(Icon::Play),
                    s.act_resume,
                    Kind::Elevated,
                    act(Act::Resume),
                    true,
                ),
                false => action(
                    Some(Icon::Pause),
                    s.act_pause,
                    Kind::Elevated,
                    act(Act::Pause),
                    true,
                ),
            };
            Some(
                column![
                    head(fmt(s.act_downloading, &[version]), figures(true)),
                    bars::bar(share, Fill, 4.0),
                    dir::row([
                        pause,
                        action(
                            Some(Icon::External),
                            s.act_release_notes,
                            Kind::Quiet,
                            act(Act::Notes),
                            false
                        ),
                    ])
                    .spacing(10)
                    .align_y(Center),
                    text::text(Role::NOTE, s.act_download_note).color(c().text_muted),
                ]
                .spacing(10)
                .width(Fill)
                .align_x(dir::start())
                .into(),
            )
        }
        Update::Ready { version } => Some(
            column![
                head(fmt(s.act_ready, &[version]), s.act_ready_sub.to_string()),
                dir::row([
                    restart(s),
                    action(
                        None,
                        s.upd_whats_new,
                        Kind::Elevated,
                        act(Act::WhatsNew),
                        true
                    ),
                    action(None, s.act_later, Kind::Quiet, act(Act::Later), false),
                ])
                .spacing(10)
                .align_y(Center),
            ]
            .spacing(10)
            .width(Fill)
            .align_x(dir::start())
            .into(),
        ),
        _ => None,
    }
}

/// The one plain line of every other state, with at most one action: its words and its button.
/// `alone`: the card has nothing else to say, so it says "Nyra 0.1.0 · No updates" and offers a
/// check; under other sections an up-to-date copy is one quiet line, and an unknown state none.
pub fn words(
    state: &State,
    s: &'static Strings,
    alone: bool,
) -> Option<(String, Option<(String, Act)>)> {
    let version = env!("CARGO_PKG_VERSION");
    let check = |label: &str| Some((label.to_string(), Act::Check));
    Some(match &state.activity.update {
        Update::Downloading { .. } | Update::Ready { .. } => return None,
        Update::Checking => (s.upd_checking.to_string(), None),
        Update::None | Update::UpToDate { .. } if alone => {
            (fmt(s.act_no_updates, &[&version]), check(s.upd_check_now))
        }
        Update::UpToDate { .. } => (fmt(s.act_updates_line, &[&version]), None),
        Update::None => return None,
        Update::Available { version, mb, .. } => (
            fmt(s.upd_available_t, &[version]),
            Some((fmt(s.upd_download, &[mb]), Act::Download)),
        ),
        Update::Offline => (s.act_update_offline.to_string(), check(s.upd_check_now)),
        Update::Unmanaged { .. } => (s.upd_unmanaged.to_string(), None),
        Update::Failed => (s.act_update_failed.to_string(), check(s.act_retry)),
    })
}

/// A thin rule, then the line and its button at the end.
pub fn line<'a>(
    state: &'a State,
    s: &'static Strings,
    alone: bool,
) -> Option<Element<'a, Message>> {
    let (words, button) = words(state, s, alone)?;
    let mut row: Vec<Element<'a, Message>> = vec![
        text::own(Role::META, words).color(c().text_sub).into(),
        Space::new().width(Fill).into(),
    ];
    if let Some((label, a)) = button {
        row.push(kbutton::button(
            text::own(Role::META_STRONG, label).color(c().accent),
            Kind::Quiet,
            Some(Message::Activity(act(a))),
        ));
    }
    Some(
        column![
            container(Space::new().height(1.0))
                .width(Fill)
                .style(|_| container::Style {
                    background: Some(c().divider.into()),
                    ..container::Style::default()
                }),
            dir::row(row).align_y(Center),
        ]
        .spacing(10)
        .width(Fill)
        .into(),
    )
}
