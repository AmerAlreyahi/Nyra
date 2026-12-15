// SPDX-License-Identifier: GPL-3.0-or-later
//! The Shortcuts page (canvas `SettingsModal-Shortcuts`): the sheet's own rows
//! (`view::shortcuts::SHEET`, the one source of the `?` sheet and of the search), grouped.

use super::*;
use crate::view::shortcuts::{Group, SHEET, row};
use iced::widget::column;

/// Shortcuts (AC-SET-3, AC-SET-4): General, Viewer, Player; each row marked when a search hit
/// opens it.
pub(super) fn shortcuts<'a>(
    state: &'a State,
    mark: Option<(Spot, f32)>,
    s: &'static Strings,
) -> Vec<Element<'a, Message>> {
    [Group::General, Group::Viewer, Group::Player]
        .into_iter()
        .map(|group| {
            let rows = SHEET
                .iter()
                .enumerate()
                .filter(|(_, r)| r.group == group)
                .map(|(i, r)| {
                    markable(
                        row((r.label)(s), r.keys(state.rtl())),
                        marked_by(mark, Spot::Shortcut(i as u8)),
                    )
                });
            column![heading((group.title())(s))]
                .extend(rows)
                .spacing(4)
                .into()
        })
        .collect()
}
