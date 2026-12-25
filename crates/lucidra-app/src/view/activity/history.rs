// SPDX-License-Identifier: GPL-3.0-or-later
//! The notices history (N2) in the Activity card: newest first, this session only (ADR 0027 §8):
//! a bare glyph in the severity's colour, the title, how long ago, the notice's own button and ✕.
//! An unreadable-files notice can open its list of paths (AC-ACT-5b).
use iced::widget::{Space, column, container};
use iced::{Center, Element, Fill};
use lucidra_kit::button::{self as kbutton, Kind};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed};
use lucidra_kit::{dir, icon_button, text};

use super::words::{ago, ltr, title};
use crate::activity::Msg;
use crate::activity::notices::{Action, Notice, Severity, What};
use crate::app::{Message, State};
use crate::i18n::Strings;

/// The glyph and its colour: amber warning, red error, accent info (Saver's battery is amber).
pub fn mark(n: &Notice) -> (Icon, iced::Color) {
    match (n.severity, &n.what) {
        (Severity::Error, _) => (Icon::Alert, fixed::DANGER),
        (Severity::Warning, _) => (Icon::TriangleAlert, fixed::WARN),
        (_, What::SaverOn) => (Icon::BatteryLow, fixed::WARN),
        (_, What::UpdateReady { .. }) => (Icon::Download, c().accent),
        (_, What::Updated { .. }) => (Icon::Check, fixed::SUCCESS),
        _ => (Icon::Copy, c().accent),
    }
}

/// A notice's button words.
pub fn action_label(a: Action, s: &'static Strings) -> &'static str {
    match a {
        Action::Show(_) => s.act_show,
        Action::Details => s.act_details,
        Action::TryAgain => s.act_try_again,
        Action::RetryUpdate => s.act_retry,
    }
}

fn row<'a>(n: &'a Notice, state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let (glyph, ink) = mark(n);
    let mut parts: Vec<Element<'a, Message>> = vec![
        icon::icon(glyph, 16.0).color(ink).into(),
        column![
            text::own(Role::ROW_TITLE, title(n, s)).color(c().text),
            text::own(Role::META, ago(n.at, state.now, s)).color(c().text_muted),
        ]
        .spacing(1)
        .width(Fill)
        .align_x(dir::start())
        .into(),
    ];
    if let Some(a) = n.action {
        parts.push(kbutton::button(
            iced::widget::container(text::text(Role::CONTROL, action_label(a, s)).color(c().text))
                .padding([2.0, 8.0]),
            Kind::Elevated,
            Some(Message::Activity(Msg::Act(n.id))),
        ));
    }
    parts.push(icon_button::quiet_close(
        false,
        Some(Message::Activity(Msg::Dismiss(n.id))),
    ));
    dir::row(parts).spacing(12).align_y(Center).into()
}

/// The list of files an unreadable notice opened: LTR-isolated paths, each with "Show in folder".
fn paths<'a>(n: &'a Notice, s: &'static Strings) -> Element<'a, Message> {
    let mut col = column![].spacing(6).width(Fill).align_x(dir::start());
    for p in &n.paths {
        col = col.push(
            dir::row([
                text::own(Role::META, ltr(p.display()))
                    .color(c().text_sub)
                    .width(Fill)
                    .into(),
                kbutton::button(
                    text::text(Role::META_STRONG, s.act_show_in_folder).color(c().accent),
                    Kind::Quiet,
                    Some(Message::Activity(Msg::Reveal(p.clone()))),
                ),
            ])
            .spacing(10)
            .align_y(Center),
        );
    }
    container(col).padding([0.0, 28.0]).into()
}

pub fn view<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let notices = &state.activity.notices;
    let head = dir::row([
        text::text(Role::CARD_HEADING, s.act_notices)
            .color(c().text)
            .into(),
        Space::new().width(Fill).into(),
        kbutton::button(
            text::text(Role::META_STRONG, s.act_clear_all).color(c().accent),
            Kind::Quiet,
            Some(Message::Activity(Msg::ClearAll)),
        ),
    ])
    .align_y(Center);
    let mut col = column![head].spacing(12).width(Fill).align_x(dir::start());
    for n in notices.iter() {
        col = col.push(row(n, state, s));
        if notices.expanded == Some(n.id) && !n.paths.is_empty() {
            col = col.push(paths(n, s));
        }
    }
    col.into()
}
