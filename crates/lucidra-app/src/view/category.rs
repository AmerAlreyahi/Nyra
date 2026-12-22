// SPDX-License-Identifier: GPL-3.0-or-later
//! Smart category page (`docs/specs/tagging.md`, AC-TAG-3): title, `"{} photos"` (or items) subtitle,
//! Timeline's chips (All / Photos / Videos) and justified dated grid, or the empty state. Pure.
use iced::widget::{Space, column, responsive};
use iced::{Center, Element, Fill};
use lucidra_kit::dir;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::{Filter, Msg, Which};
use crate::route::Route;

use super::library::{Body, counted, dated_grid, head_pad, layout_switch, media_chips};

pub fn page<'a>(state: &'a State, s: &'static Strings, id: &'static str) -> Element<'a, Message> {
    let title = Route::Category(id).title(s);
    let kind = Body::of_category(&state.library);
    let mode = state.settings.library.layout;
    let switch = (kind == Body::Grid).then(|| layout_switch(state, s, mode));
    let heading: Element<'a, Message> = match kind == Body::Waiting {
        true => text::line(Role::PAGE, title, c().text),
        false => {
            // ("items" while the category holds a video and the Photos chip is not on)
            let videos = state.library.category.filter != Filter::Photos
                && (state.library.categories.tiles.iter()).any(|t| t.id == id && t.videos);
            let sub = counted(state.library.category.ord.order.len(), videos, s);
            column![
                text::line(Role::PAGE, title, c().text),
                text::sub(Role::META, sub),
            ]
            .spacing(2)
            .align_x(dir::start())
            .width(Fill)
            .into()
        }
    };
    let head = dir::row([heading, switch.unwrap_or_else(|| Space::new().into())])
        .spacing(16)
        .align_y(Center)
        .padding(head_pad());
    with_head(state, s, head.into(), kind)
}

/// A page of the category grid under `head`: the Timeline's chips and justified dated grid, or the
/// empty state (a person's page uses it with its own head).
pub fn with_head<'a>(
    state: &'a State,
    s: &'static Strings,
    head: Element<'a, Message>,
    kind: Body,
) -> Element<'a, Message> {
    let mode = state.settings.library.layout;
    let content = move |k: &Body| -> Element<'a, Message> {
        match k {
            Body::Waiting => Space::new().width(Fill).height(Fill).into(),
            Body::Empty => empty_state::placed(empty_state::empty_state(EmptyState {
                glyph: Icon::Sparkles,
                headline: s.cat_empty,
                body: "",
                primary: None,
                secondary: None,
                keys: &[],
            })),
            Body::Grid => {
                let chips =
                    media_chips(state, s, state.library.category.filter, Msg::CategoryFilter);
                let grid =
                    responsive(move |size| dated_grid(state, s, size, mode, Which::Category));
                column![chips, Space::new().height(8), grid]
                    .width(Fill)
                    .height(Fill)
                    .into()
            }
        }
    };
    let fade = &state.category_body;
    let body = match fade.value() == &kind {
        true => fade.view(state.now, content),
        false => content(&kind),
    };
    column![head, body].width(Fill).height(Fill).into()
}
