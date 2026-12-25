// SPDX-License-Identifier: GPL-3.0-or-later
//! The search window (docs/specs/search-a2.md, `design/canvas/Search-Approved-A2.dc.html`): the
//! page behind frosted and dimmed as Settings' is (`modal::layered_blurred`), the title bar's own
//! field above it, sharp and lit, and a big card centred under the bar. The card shows quick
//! filters, recent searches, the typed-filter help and actions while the field is empty, and the
//! results (the Search page's grid) once it holds text; the two turn into each other by
//! `fade::first_half` / `second_half` (`State::search_find`). The field is the ONLY place to
//! type: the window has none.
use iced::widget::{container, stack};
use iced::{Element, Fill, Padding, Point, Size};
use lucidra_kit::fade::Shift;
use lucidra_kit::{floating_card, focus, modal};

use crate::app::{Message, State};
use crate::i18n::Strings;

mod rows;
mod sections;

/// The card's width at a 1280 px window, and what is kept free at each side of it.
pub const WIDTH: f32 = 900.0;
const MARGIN: f32 = 24.0;
/// The card's top, from the window's top (the board's 110 px, under the 48 px bar).
const TOP: f32 = 110.0;
const RADIUS: f32 = 20.0;
/// A link's card: its top (close under the field it answers), padding and corners.
const LINK_TOP: f32 = 58.0;
const LINK_PAD: f32 = 8.0;
const LINK_RADIUS: f32 = super::link::ROW_CORNER + LINK_PAD;
/// The card's height: the board's, with five recent searches (its content is 536 px with our line heights) (the results take the same room).
const HEIGHT: f32 = 540.0;
/// Side padding of every section.
const PAD_X: f32 = 28.0;

/// `base` under the window: frosted and dimmed, the card over it, the window buttons and the
/// title bar's field (sharp, over the dim). `alpha`: the fade; `ghost`: it is closed already and
/// only fading out (it takes no click, key or focus).
pub fn over<'a>(
    state: &'a State,
    s: &'static Strings,
    base: Element<'a, Message>,
    alpha: f32,
    shift: Shift,
    ghost: bool,
) -> Element<'a, Message> {
    let blurred = modal::layered_blurred(
        base,
        || focus::scope(card_layer(state, s)),
        Message::CloseModal,
        alpha,
        shift,
        ghost,
    );
    let bar = focus::scope(super::bar_layer(state, s));
    let bar = match ghost {
        true => lucidra_kit::context_menu::inert(bar),
        false => bar,
    };
    stack![blurred, super::caption_layer(state, s), bar]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The card's height in a window of `size` (the board's, shrunk to fit).
fn card_height(size: Size) -> f32 {
    HEIGHT.min(size.height - TOP - MARGIN).max(240.0)
}

/// The card's centre: what its open and close grow about (as Settings' about the window's).
pub fn centre(size: Size) -> Point {
    Point::new(size.width / 2.0, TOP + card_height(size) / 2.0)
}

/// The card, centred across the window, `TOP` px from its top (only the card takes presses: one
/// on the dim round it closes the window).
fn card_layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    if let Some(link) = state.search_link() {
        let card = container(super::link::play_row(&link, s))
            .max_width(super::link::CARD_W)
            .padding(LINK_PAD)
            .style(|_| floating_card::card_style(LINK_RADIUS));
        return placed(card.into(), LINK_TOP);
    }
    let height = card_height(state.window_size);
    let results = state.searching();
    let build = |results: &bool| -> Element<'a, Message> {
        match results {
            true => sections::results(state, s),
            false => sections::empty(state, s),
        }
    };
    let body: Element<'a, Message> = match *state.search_find.key() == results {
        true => state.search_find.view(state.now, build),
        false => build(&results),
    };
    let card = container(body)
        .width(WIDTH)
        .max_width(WIDTH)
        .height(height)
        .clip(true)
        .style(|_| floating_card::card_style(RADIUS));
    placed(card.into(), TOP)
}

/// `card` centred across the window, `top` px from its top.
fn placed(card: Element<'_, Message>, top: f32) -> Element<'_, Message> {
    container(iced::widget::opaque(card))
        .width(Fill)
        .height(Fill)
        .padding(Padding::ZERO.top(top).left(MARGIN).right(MARGIN))
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}
