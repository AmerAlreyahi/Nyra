// SPDX-License-Identifier: GPL-3.0-or-later
//! The Search page (docs/specs/search.md, `design/canvas/LibrarySearch.dc.html`): the matches in
//! the Timeline's grid by day (its zoom levels, layout switch, year rail), the count and how long
//! it took in the head, and "no results" with a way back. Pure.
use iced::widget::{Space, column, responsive};
use iced::{Center, Element, Fill};
use lucidra_kit::dir;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::text;
use lucidra_kit::tokens::Role;

use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::library::Which;
use crate::library::search::Hits;
use crate::settings_search::results;

use super::library::{dated_grid, layout_switch, page as titled};

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let hits = &state.library.hits;
    let mode = state.settings.library.layout;
    let grid = state.results_grid().is_some();
    let body: Element<'a, Message> = match (grid, hits.complete) {
        (true, _) => {
            let grid: Element<'a, Message> =
                responsive(move |size| dated_grid(state, s, size, mode, Which::Search)).into();
            // (a library still being scanned: the results are what is indexed so far, and say so)
            match state.library.progress.is_some() {
                true => column![note(s.sr_indexing), grid].into(),
                false => grid,
            }
        }
        (false, true) if hits.failed => quiet(s.sr_failed),
        (false, true) => zero(state, s),
        // (the first answer is on its way: nothing to say yet, and no spinner)
        (false, false) => Space::new().width(Fill).height(Fill).into(),
    };
    let end = grid.then(|| {
        dir::row([
            text::sub(Role::META, count(hits, s)).into(),
            crate::select::view::head_end(state, s, Which::Search, || {
                layout_switch(state, s, mode)
            }),
        ])
        .spacing(16)
        .align_y(Center)
        .into()
    });
    titled(s.search_label, end, body)
}

/// "186 results · 12 ms", or "300+ results" while the rest is being counted.
pub fn count(hits: &Hits, s: &'static Strings) -> String {
    let n = hits.ord.order.len();
    match hits.complete {
        true => format!(
            "{} · {}",
            results(n, s),
            i18n::fmt(s.sr_ms, &[&hits.millis])
        ),
        false => i18n::fmt(s.sr_more, &[&n]),
    }
}

fn note<'a>(words: &'a str) -> Element<'a, Message> {
    iced::widget::container(text::sub(Role::META, words))
        .padding(iced::Padding::ZERO.left(super::library::PAD_X).bottom(8))
        .into()
}

/// The question could not be answered: one quiet line, not the empty state.
// ponytail: no "try again" button; typing again asks again. Add one with a reason when users ask.
fn quiet<'a>(words: &'a str) -> Element<'a, Message> {
    iced::widget::container(text::sub(Role::META, words))
        .center_x(Fill)
        .padding(iced::Padding::ZERO.top(48))
        .into()
}

/// Nothing matched: what was searched, a hint, and "Clear search".
fn zero<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: Icon::Search,
        headline: &state.library.hits.headline,
        body: match state.library.progress.is_some() {
            true => s.sr_indexing,
            false => s.sr_zero_hint,
        },
        primary: Some((s.search_clear, Message::Search(String::new()))),
        secondary: None,
        keys: &[],
    }))
}
