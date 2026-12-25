// SPDX-License-Identifier: GPL-3.0-or-later
//! The Search page (docs/specs/search.md, `design/canvas/LibrarySearch.dc.html`): the matches in
//! the Timeline's grid by day (its zoom levels, layout switch, year rail), the count and how long
//! it took in the head, and "no results" with a way back. Pure.
use iced::widget::{Space, column, responsive};
use iced::{Center, Element, Fill, Padding};
use lucidra_kit::button::{self, Kind as BtnKind};
use lucidra_kit::dir;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::text;
use lucidra_kit::tokens::Role;

use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::library::Which;
use crate::library::search::Hits;
use crate::route::Route;
use crate::settings_search::results;

use super::library::{dated_grid, layout_switch, page as titled};

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    if let Some(link) = state.search_link() {
        let row = iced::widget::container(super::link::play_row(&link, s))
            .width(Fill)
            .height(Fill)
            .padding(
                Padding::ZERO
                    .left(super::library::PAD_X)
                    .right(super::library::PAD_X),
            );
        return titled(s.search_label, None, row.into());
    }
    let hits = &state.library.hits;
    let mode = state.settings.library.layout;
    let grid = state.results_grid().is_some();
    let body: Element<'a, Message> = match (grid, hits.complete) {
        (true, _) => {
            let mut view: Element<'a, Message> =
                responsive(move |size| dated_grid(state, s, size, mode, Which::Search)).into();
            if let Some(cat) = lucidra_library::categories::from_search(&hits.query) {
                let label = i18n::fmt(s.cat_show_all, &[&cat.name(s.app_name == "نيرا")]);
                let link = button::button(
                    dir::row([
                        icon::icon(Icon::Sparkles, 14.0).into(),
                        text::text(Role::EMPTY_BODY, label).into(),
                    ])
                    .spacing(6)
                    .align_y(Center),
                    BtnKind::Quiet,
                    Some(Message::Go(Route::Category(cat.id))),
                );
                let bar = iced::widget::container(link)
                    .width(Fill)
                    .align_x(dir::start())
                    .padding(dir::pad(Padding {
                        top: 8.0,
                        right: super::library::PAD_X,
                        bottom: 12.0,
                        left: super::library::PAD_X,
                    }));
                view = column![view, bar].width(Fill).height(Fill).into();
            }
            // (a library still being scanned: the results are what is indexed so far, and say so)
            match state.indexing_now() {
                true => column![note(s.sr_indexing), view].into(),
                false => view,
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
        body: match state.indexing_now() {
            true => s.sr_indexing,
            false => s.sr_zero_hint,
        },
        primary: Some((s.search_clear, Message::Search(String::new()))),
        secondary: None,
        keys: &[],
    }))
}
