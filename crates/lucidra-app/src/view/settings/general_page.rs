// SPDX-License-Identifier: GPL-3.0-or-later
//! The General page (canvas `SettingsModal-General`): Basics (the start page) and Help (the
//! shortcut sheet). Rows of the board whose feature does not exist are not drawn
//! (docs/specs/settings-pages.md, differences).

use super::*;
use iced::widget::column;

/// General (AC-SET-1, AC-SET-2).
pub(super) fn general<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    let start = setting_row(
        s.start_page,
        s.start_page_d,
        crate::lively::spread(
            state,
            crate::lively::Pick::StartPage,
            &[(false, s.timeline), (true, s.start_last)],
            state.settings.general.start_last,
            Message::StartLast,
        ),
        Spot::StartPage,
        mark,
    );
    // (Ask before moving to Trash: a plain switch until SET-GEN redraws this page, AC-SEL-5)
    let ask = setting_row(
        s.ask_trash,
        s.ask_trash_d,
        container(lucidra_kit::segmented::boolean(
            s.ask_trash,
            [s.off, s.on],
            state.settings.general.ask_trash,
            Message::AskTrash,
        ))
        .width(56)
        .into(),
        Spot::AskTrash,
        mark,
    );
    let sheet = setting_row(
        s.shortcuts_title,
        s.open_shortcuts_d,
        container(setting_row::action(
            s.open_shortcuts,
            Kind::Elevated,
            Some(Message::ToggleShortcuts),
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into(),
        Spot::OpenShortcuts,
        mark,
    );
    // The language is a dropdown of the kit's (owner 2026-12-16): each name in itself, the current
    // one marked, the list scrolls and mirrors in a right-to-left view.
    let language = setting_row(
        s.app_language,
        s.app_language_d,
        container(lucidra_kit::dropdown::dropdown(
            &i18n::CHOICES,
            Some(state.lang()),
            "",
            Message::Language,
        ))
        .width(lucidra_kit::tokens::size::CONTROL_COLUMN)
        .into(),
        Spot::Language,
        mark,
    );
    vec![
        column![heading(s.sec_basics), start, ask].spacing(4).into(),
        column![heading(s.sec_language), language].spacing(4).into(),
        column![heading(s.sec_help), sheet].spacing(4).into(),
    ]
}
