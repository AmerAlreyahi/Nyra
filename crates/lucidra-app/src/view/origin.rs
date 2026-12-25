// SPDX-License-Identifier: GPL-3.0-or-later
//! The button of a page's "where it comes from" filter (docs/specs/source-filter.md, `design/canvas/source-filter`
//! 1 to 3): "Everywhere ▾", or what is picked, filled, with a ✕. Its list is the app's menu (`context::Place::Origin`).
use iced::widget::{button, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::{c, edge};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{dir, focus, scale, text};

use crate::app::{Message, State};
use crate::context::Place;
use crate::i18n::Strings;
use crate::library::Msg;
use crate::origin::{Origin, Shelf};

use super::library::PAD_X;

pub const CHIP_H: f32 = 32.0;

fn pick(shelf: Shelf, o: Origin) -> Message {
    Message::Library(Msg::Origin(shelf, o))
}

/// What an origin is called.
pub fn name(o: Origin, state: &State, s: &'static Strings) -> String {
    match o {
        Origin::All => s.sf_everywhere.into(),
        Origin::Here => s.sp_album_pc.into(),
        Origin::Server(id) => state
            .server(&id)
            .map_or_else(String::new, crate::servers::short_name),
    }
}

pub fn glyph(o: Origin) -> Icon {
    match o {
        Origin::All => Icon::LayoutGrid,
        Origin::Here => Icon::Monitor,
        Origin::Server(_) => Icon::Server,
    }
}

/// The button; `None` while no server is connected (AC-SF-1).
pub fn chip<'a>(
    state: &'a State,
    s: &'static Strings,
    shelf: Shelf,
) -> Option<Element<'a, Message>> {
    state.origins(shelf).next()?;
    let now = state.library.origin(shelf);
    let on = now != Origin::All;
    let open = (state.ctx.as_ref()).is_some_and(|m| m.place == Place::Origin(shelf));
    let ink = if on { c().accent } else { c().text_sub };
    let mut words = vec![
        icon::icon(glyph(now), 14.0).color(ink).into(),
        text::own(Role::CONTROL, name(now, state, s)).into(),
    ];
    if !on {
        words.push(
            icon::icon(Icon::ChevronDown, 14.0)
                .color(c().text_sub)
                .into(),
        );
    }
    let words = dir::row(words).spacing(6).align_y(Center);
    let corner = scale::half(radius::FULL);
    let b = button(container(words).center_y(Fill).padding([0.0, 12.0]))
        .height(CHIP_H)
        .padding(0)
        .style(move |_, status| style(on, open, status));
    let b = focus::press(b, corner, Some(Message::OriginMenu(shelf)));
    let b = container(b).id(Shelf::CHIP).into();
    if !on {
        return Some(b);
    }
    let x = button(
        container(icon::icon(Icon::Close, 12.0).color(c().accent))
            .center(CHIP_H)
            .width(CHIP_H - 6.0),
    )
    .height(CHIP_H)
    .padding(0)
    .style(move |_, status| style(true, false, status));
    let x = focus::press(x, corner, Some(pick(shelf, Origin::All)));
    Some(dir::row([b, x.into()]).spacing(2).into())
}

/// A filter chip's look: filled with the accent's soft tone when it holds a pick; the fill moves one step on hover or
/// while its list is open; nothing else changes.
pub fn style(active: bool, open: bool, status: button::Status) -> button::Style {
    let hot = matches!(status, button::Status::Hovered | button::Status::Pressed) || open;
    let (fill, ink) = match (active, hot) {
        (true, _) => (Some(c().accent_soft), c().accent),
        (false, true) => (Some(c().hover), c().text),
        (false, false) => (None, c().text_sub),
    };
    button::Style {
        background: fill.map(Into::into),
        text_color: ink,
        border: Border::default()
            .rounded(scale::half(radius::FULL))
            .width(if active { 0.0 } else { 1.0 })
            .color(edge()),
        ..button::Style::default()
    }
}

/// The line between the page's own chips and the button.
pub fn rule<'a>() -> Element<'a, Message> {
    container(iced::widget::Space::new().width(1).height(20))
        .style(|_| container::Style {
            background: Some(c().text_muted.scale_alpha(0.35).into()),
            ..container::Style::default()
        })
        .into()
}

/// The button alone in a row, under the title of a page without other chips.
pub fn bar<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let chip = chip(state, s, Shelf::Media)?;
    let row = container(chip).width(Fill).align_x(dir::start());
    Some(
        row.padding(Padding::ZERO.left(PAD_X).right(PAD_X).bottom(8.0))
            .into(),
    )
}

/// The filter leaves the page with nothing: say so, with the way back (AC-SF-5).
pub fn nothing<'a>(state: &'a State, s: &'static Strings, shelf: Shelf) -> Element<'a, Message> {
    empty_state::placed(empty_state::empty_state(EmptyState {
        glyph: glyph(state.library.origin(shelf)),
        headline: s.sf_nothing,
        body: s.sf_nothing_d,
        primary: Some((s.sf_show_all, pick(shelf, Origin::All))),
        secondary: None,
        keys: &[],
    }))
}
