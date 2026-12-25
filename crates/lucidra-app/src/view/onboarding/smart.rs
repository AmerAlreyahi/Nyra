// SPDX-License-Identifier: GPL-3.0-or-later
//! Step 3: Smart organising (three switches; face grouping goes through the opt-in confirm).
use iced::Element;
use iced::widget::column;
use lucidra_kit::icon::Icon;

use super::{Message, g, heading, note, row_card};
use crate::i18n::Strings;
use crate::onboarding::Msg;
use crate::onboarding::model::Guide;

pub(super) fn view<'a>(guide: &'a Guide, s: &'static Strings) -> Element<'a, Message> {
    let d = guide.draft;
    let switch = |on: bool, to: fn(bool) -> Msg| lucidra_kit::button::toggle(on, Some(g(to(!on))));
    column![
        heading(s.ob_m_title, s.ob_m_body),
        column![
            row_card(
                Icon::Tag,
                s.ob_m_cat,
                s.ob_m_cat_d,
                switch(d.categories, Msg::Categories)
            ),
            row_card(
                Icon::Cpu,
                s.ob_m_bg,
                s.ob_m_bg_d,
                switch(d.background, Msg::Background)
            ),
            row_card(
                Icon::Scan,
                s.ob_m_faces,
                s.ob_m_faces_d,
                switch(d.faces, Msg::Faces)
            ),
        ]
        .spacing(8),
        note(Icon::Lock, s.ob_m_note),
    ]
    .spacing(14)
    .into()
}
