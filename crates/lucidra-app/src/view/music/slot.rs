// SPDX-License-Identifier: GPL-3.0-or-later
//! The slot under the page title for the filter chips (docs/specs/music-filters.md, built in
//! parallel): nothing yet, no height. The chips replace the body of [`chips`]; every view sits
//! under it, so a filter row shows over Covers, Songs and Artists alike.
use iced::widget::Space;
use iced::{Element, Length};

use crate::app::{Message, State};
use crate::i18n::Strings;

/// The filter chip row: empty until spec MF lands.
pub fn chips<'a>(_state: &'a State, _s: &'static Strings) -> Element<'a, Message> {
    Space::new().width(Length::Fill).height(0).into()
}
