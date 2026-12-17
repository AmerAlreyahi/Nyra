// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 5: Updates and privacy (the update switch, the one-time model download, the link).
use iced::widget::{Space, column};
use iced::{Center, Element, Fill};
use lucidra_kit::dir;
use lucidra_kit::icon::Icon;

use super::{Message, g, heading, note, row_card};
use crate::i18n::Strings;
use crate::onboarding::Msg;
use crate::onboarding::model::Guide;

pub(super) fn view<'a>(guide: &'a Guide, s: &'static Strings) -> Element<'a, Message> {
    let on = guide.draft.update_check;
    let mut rows = column![row_card(
        Icon::Refresh,
        s.ob_u_auto,
        s.ob_u_auto_d,
        lucidra_kit::button::toggle(on, Some(g(Msg::UpdateCheck(!on)))),
    )]
    .spacing(8);
    // (D2: only while Smart categories is on in the draft: its one download, with no switch)
    if guide.draft.categories {
        rows = rows.push(row_card(
            Icon::Download,
            s.ob_u_model,
            s.ob_u_model_d,
            Space::new().into(),
        ));
    }
    rows = rows.push(row_card(
        Icon::Lock,
        s.ob_u_off,
        s.ob_u_off_d,
        Space::new().into(),
    ));
    column![
        heading(s.ob_u_title, s.ob_u_body),
        rows,
        dir::row([
            note(Icon::Info, s.ob_u_note),
            Space::new().width(Fill).into(),
            super::link(
                format!("{} › {}", s.settings, s.settings_network),
                g(Msg::NetworkLink)
            ),
        ])
        .align_y(Center),
    ]
    .spacing(14)
    .into()
}
