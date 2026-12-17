// SPDX-License-Identifier: GPL-3.0-or-later
//! Everything the activity model draws: the title bar's pill, the two popover cards, the page
//! banner and the toast (spec ACT). Views read the model only; they decide nothing.
pub mod banner;
pub mod bars;
pub mod card;
pub mod empty;
pub mod history;
pub mod indexing;
pub mod pill;
pub mod words;

use iced::{Element, Rectangle, Size};
use lucidra_kit::popover::{self, Corner};
use lucidra_kit::sidebar::{RAIL, WIDTH};
use lucidra_kit::tokens::settings::{GUTTER, HEADER};

use crate::activity::{Card, Msg};
use crate::app::{Message, State};
use crate::i18n::Strings;

/// The content card's place inside the body (under the title bar, the window's rim off), and the
/// body's size: where the cards hang from (AC-ACT-2a). The sidebar's width follows its motion.
pub fn content_rect(state: &State) -> (Rectangle, Size) {
    let rim = match cfg!(target_os = "macos") {
        true => 0.0,
        false => state.rim.all(state.now)[0].max(0.0),
    };
    let body = Size::new(
        state.window_size.width - 2.0 * rim,
        state.window_size.height - 2.0 * rim - HEADER,
    );
    let side = RAIL + (WIDTH - RAIL) * state.side.at(state.now).clamp(0.0, 1.0);
    // (the sidebar is at the start: left, or right in Arabic, where the card is on the left)
    let x = match state.rtl() {
        false => GUTTER + side + GUTTER,
        true => GUTTER,
    };
    let width = (body.width - GUTTER - side - 2.0 * GUTTER).max(0.0);
    let y = super::BODY_TOP;
    (
        Rectangle::new(
            iced::Point::new(x, y),
            Size::new(width, (body.height - y - GUTTER).max(0.0)),
        ),
        body,
    )
}

/// `body` (the sidebar and the content card) with the open card hung from its corner: Activity at
/// the top end, Storage at the bottom start. A press outside it, or Esc, closes it.
pub fn cards<'a>(
    state: &'a State,
    s: &'static Strings,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(open) = state.card else { return body };
    let (content, window) = content_rect(state);
    let (card, corner) = match open {
        Card::Activity => (card::view(state, s, content), Corner::TopEnd),
        Card::Storage => (
            super::storage::card::view(state, s, content),
            Corner::BottomStart,
        ),
    };
    popover::snapped(
        body,
        card,
        content,
        window,
        corner,
        Message::Activity(Msg::Close),
    )
}
