// SPDX-License-Identifier: GPL-3.0-or-later
//! The People page and a person's page (docs/specs/people.md AC-PEOPLE-4, 5; boards `people-grid`,
//! `people-person`): round pictures in the Artists view's virtual grid (only the rows on screen and a
//! screen around them are built), and a person's photos in the Timeline's own grid. Pure.
use iced::widget::{Space, button, column, container, responsive};
use iced::{Center, Element, Fill, Padding, Size};
use lucidra_kit::anim::{Look, Reactive};
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::Icon;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, focus, text, themes::c};
use lucidra_library::people::view::Person;

use super::category::with_head;
use super::library::{Body, PAD_X, group, head_pad, layout_switch};
use super::music::covers::tiles;
use crate::app::{Message, State};
use crate::covers::Cover;
use crate::i18n::{self, Strings};
use crate::library::music_layout::{ARTIST, Geo};
use crate::library::{self, songs};
use crate::route::Route;

/// The round picture's side in the grid (the boards' 112 px circle).
const CIRCLE: f32 = 112.0;
/// The person page's picture.
const CIRCLE_PAGE: f32 = 72.0;
/// The title's room above the first row.
const HEAD: f32 = 96.0;

/// The People page (`Route::People`, or the hidden people's `Route::PeopleHidden`).
pub fn page<'a>(state: &'a State, s: &'static Strings, hidden: bool) -> Element<'a, Message> {
    let title = match hidden {
        true => s.people_hidden_t,
        false => s.people,
    };
    if !state.settings.smart.faces {
        return off(s, title);
    }
    let lib = &state.library;
    let Some(list) = lib.people.list.as_ref().filter(|l| l.hidden == hidden) else {
        return column![head(title, None)].into();
    };
    if list.people.is_empty() {
        return wait(s, title);
    }
    let hidden_n = (!hidden && list.hidden_n > 0).then_some(list.hidden_n);
    let head = head(
        title,
        hidden_n
            .map(|n| (i18n::fmt(s.people_hidden_n, &[&n]), Route::PeopleHidden))
            .as_ref()
            .map(|(l, r)| (l.as_str(), *r)),
    );
    column![head, responsive(move |size| grid(state, s, size))]
        .width(Fill)
        .height(Fill)
        .into()
}

/// The title with its line, and "Hidden (N)" at the end when some people are hidden.
fn head<'a>(title: &'a str, hidden: Option<(&str, Route)>) -> Element<'a, Message> {
    let s = i18n::s();
    let words = column![
        text::line(Role::PAGE, title, c().text),
        text::sub(Role::META, s.people_sub),
    ]
    .spacing(2)
    .align_x(dir::start())
    .width(Fill);
    let mut row = vec![words.into()];
    if let Some((label, route)) = hidden {
        row.push(
            button(text::line(Role::META, label, c().accent))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press(Message::Go(route))
                .into(),
        );
    }
    dir::row(row)
        .spacing(16)
        .align_y(Center)
        .width(Fill)
        .padding(head_pad())
        .into()
}

/// Face grouping is off: the board's empty-off state.
fn off<'a>(s: &'static Strings, title: &'a str) -> Element<'a, Message> {
    column![
        head(title, None),
        empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Eye,
            headline: s.people_off_t,
            body: s.people_off_d,
            primary: Some((s.people_off_btn, Message::OpenSettings)),
            secondary: None,
            keys: &[],
        })),
        text::sub(Role::META, s.people_off_note),
    ]
    .align_x(Center)
    .into()
}

/// On, and no person yet: the board's empty-wait state.
fn wait<'a>(s: &'static Strings, title: &'a str) -> Element<'a, Message> {
    column![
        head(title, None),
        empty_state::placed(empty_state::empty_state(EmptyState {
            glyph: Icon::Eye,
            headline: s.people_wait,
            body: "",
            primary: None,
            secondary: None,
            keys: &[],
        })),
    ]
    .into()
}

/// One person as a round picture over the name (or "Add a name") and the photo count.
pub fn person<'a>(
    state: &'a State,
    s: &'static Strings,
    p: &'a Person,
    size: f32,
) -> Element<'a, Message> {
    let cover = Cover {
        handle: state.library.people.covers.get(&p.id).cloned(),
        shown: 1.0,
    };
    let open = Message::Go(Route::Person(p.id));
    let art = button(cover.art(CIRCLE, CIRCLE / 2.0))
        .padding(0)
        .style(|_, _| button::Style::default());
    let art = focus::press(art, CIRCLE / 2.0, Some(open.clone()));
    let calm = Reactive::new(art, Look::MEDIA).radius(CIRCLE / 2.0);
    let (name, colour) = match &p.name {
        Some(n) => (n.clone(), c().text),
        None => (s.people_add_name.to_string(), c().accent),
    };
    let count = i18n::fmt(s.people_n_photos, &[&group(p.photos as u64)]);
    let caption = button(
        container(
            column![
                text::line(Role::ROW_TITLE, &name, colour),
                text::line(Role::META, &count, c().text_sub),
            ]
            .spacing(2)
            .align_x(Center),
        )
        .width(size)
        .align_x(Center)
        .padding(Padding::ZERO.top(8)),
    )
    .padding(0)
    .style(|_, _| button::Style::default())
    .on_press(open);
    container(
        column![Element::from(calm), caption]
            .align_x(Center)
            .width(size),
    )
    .width(size)
    .align_x(Center)
    .into()
}

fn grid<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let lib = &state.library;
    let Some(list) = lib.people.list.as_ref() else {
        return Space::new().into();
    };
    let geo = Geo::of((size.width - 2.0 * PAD_X).max(1.0), ARTIST);
    let (n, pitch) = (list.people.len(), geo.pitch());
    let bottom = state.clearance().max(24.0);
    let win = songs::rows(pitch, lib.people.scroll.0 - HEAD, size.height, geo.rows(n));
    let mut col = column![Space::new().height(win.built.start as f32 * pitch)].width(Fill);
    for r in win.built.clone() {
        let row = geo
            .tiles(r..r + 1, n)
            .filter_map(|i| list.people.get(i))
            .map(|p| person(state, s, p, geo.tile))
            .collect();
        col = col.push(tiles(row, pitch));
    }
    col = col.push(
        Space::new().height(geo.rows(n).saturating_sub(win.built.end) as f32 * pitch + bottom),
    );
    lucidra_kit::scroll::scroll(container(col).padding(Padding::ZERO.left(PAD_X).right(PAD_X)))
        .on_scroll(|v| {
            Message::Library(library::Msg::PeopleScrolled(
                v.absolute_offset().y,
                v.bounds().height,
            ))
        })
        .width(Fill)
        .height(Fill)
        .into()
}

/// A person's page: their picture, name and "214 photos · 2016 – 2025" over the Timeline's chips
/// and grid.
pub fn person_page<'a>(state: &'a State, s: &'static Strings, id: i64) -> Element<'a, Message> {
    let lib = &state.library;
    let kind = Body::of_category(lib);
    let mode = state.settings.library.layout;
    let who = lib.people.person.as_ref().filter(|p| p.id == id);
    let cover = Cover {
        handle: lib.people.covers.get(&id).cloned(),
        shown: 1.0,
    };
    let (name, colour) = match who.and_then(|p| p.name.as_ref()) {
        Some(n) => (n.clone(), c().text),
        None => (s.people_add_name.to_string(), c().accent),
    };
    let mut sub = i18n::fmt(
        s.people_n_photos,
        &[&group(lib.category.ord.order.len() as u64)],
    );
    if let Some((a, b)) = who.and_then(|p| p.taken) {
        let (ya, yb) = (year(a), year(b));
        sub = match ya == yb {
            true => format!("{sub} · {ya}"),
            false => format!("{sub} · {ya} – {yb}"),
        };
    }
    let words = column![
        text::line(Role::PAGE, &name, colour),
        text::sub(Role::META, sub),
    ]
    .spacing(2)
    .align_x(dir::start())
    .width(Fill);
    let switch: Element<'a, Message> = match kind == Body::Grid {
        true => layout_switch(state, s, mode),
        false => Space::new().into(),
    };
    let head = dir::row([
        cover.art(CIRCLE_PAGE, CIRCLE_PAGE / 2.0),
        words.into(),
        switch,
    ])
    .spacing(16)
    .align_y(Center)
    .padding(head_pad());
    with_head(state, s, head.into(), kind)
}

/// The year of a `taken_at` (seconds).
fn year(t: i64) -> i64 {
    crate::view::library::civil(t.div_euclid(86_400)).0
}
