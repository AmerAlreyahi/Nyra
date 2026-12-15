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
    vec![
        column![heading(s.sec_basics), start].spacing(4).into(),
        column![heading(s.sec_help), sheet].spacing(4).into(),
    ]
}
