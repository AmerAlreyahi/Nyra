// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's filter row and its panels (docs/specs/music-filters.md, boards FilterA and
//! FilterD): a chip per field under the title (a press opens its checklist with a search and the
//! counts; an active chip is filled, shows its pick and has a ✕), "Clear all", and the page's
//! search box with its suggestions. [`bar`] is the row (a view puts it under its title);
//! [`with_panels`] wraps the page so the checklist and the suggestions hang from where the chips and
//! the box are drawn. Colour-only hover (owner 2026-12-15: nothing moves). Pure: no IO.
use iced::widget::{Space, button, column, container, pin};
use iced::{Border, Center, Element, Fill, Length, Padding, Point, Rectangle};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::popover::{Behind, glass_card, glass_card_dropping, layers, track};
use lucidra_kit::themes::{c, edge};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{dir, field, focus, scale, text};

use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::library;
use crate::music_filter::{Field, Msg, PANEL_ID, Suggest};
use crate::view::found::tick_box;
use crate::view::library::PAD_X;

const CHIP_H: f32 = 32.0;
const GAP: f32 = 8.0;
const PANEL_W: f32 = 300.0;
const ROW_H: f32 = 32.0;
const PANEL_MAX: f32 = 260.0;
/// The most rows a checklist builds (the rest is reached by its search).
const ROWS: usize = 200;
/// The longest pick a chip shows whole.
const SHOWN: usize = 22;

fn msg(m: Msg) -> Message {
    Message::Library(library::Msg::Music(m))
}

pub fn name(s: &'static Strings, f: Field) -> &'static str {
    match f {
        Field::Folder => s.mf_folder,
        Field::Artist => s.mf_artist,
        Field::Album => s.mf_album,
        Field::Genre => s.mf_genre,
        Field::Year => s.mf_year,
        Field::Format => s.mf_format,
        Field::Playlist => s.mf_playlist,
    }
}

/// The filter row: the chips, "Clear all" and the search box, 8 px apart, at the page's sides.
pub fn bar<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let m = &state.library.music;
    let lists = (state.library.catalog.as_ref()).is_some_and(|c| !c.playlists.is_empty());
    let mut row = vec![hearts(m.filter.hearts, s)];
    row.extend(
        Field::ALL
            .into_iter()
            .filter(|f| *f != Field::Playlist || lists || m.filter.of(*f).next().is_some())
            .map(|f| track(chip(state, s, f), &m.chips[f.index()])),
    );
    if !m.filter.picks.is_empty() || m.filter.hearts {
        row.push(clear_all(s));
    }
    // ponytail: the page's own search box ("Search or type artist:") is gone (owner, 2026-12-15:
    // the title bar's search covers it). The typed-token logic (`artist:` ..., `Msg::Draft` /
    // `Enter`, `Suggest`, the suggestions panel below) stays and moves to the global search with
    // Search A2; until then nothing sets a draft, so those parts are idle.
    let row = dir::row(row).spacing(GAP).width(Fill).align_y(Center);
    container(row.wrapped(GAP))
        .padding(Padding::ZERO.left(PAD_X).right(PAD_X).bottom(12.0))
        .width(Fill)
        .into()
}

/// The Favorites chip (AC-SH-3): on or off, no checklist.
fn hearts<'a>(on: bool, s: &'static Strings) -> Element<'a, Message> {
    let label = dir::row([
        super::rows::heart_glyph(on, 14.0, c().text_sub),
        text::text(Role::CONTROL, s.favorites).into(),
    ])
    .spacing(6)
    .align_y(Center);
    let b = button(container(label).center_y(Fill).padding([0.0, 12.0]))
        .height(CHIP_H)
        .padding(0)
        .style(move |_, status| chip_style(on, false, status));
    focus::press(b, scale::half(radius::FULL), Some(msg(Msg::Hearts))).into()
}

/// A chip: its field and a ▾, or (picked) the field and the pick, with a ✕.
fn chip<'a>(state: &'a State, s: &'static Strings, f: Field) -> Element<'a, Message> {
    let m = &state.library.music;
    let picks: Vec<&str> = m.filter.of(f).collect();
    let open = m.open == Some(f);
    let corner = scale::half(radius::FULL);
    let label: Element<'a, Message> = match picks.first() {
        None => dir::row([
            text::text(Role::CONTROL, name(s, f)).into(),
            icon::icon(Icon::ChevronDown, 14.0)
                .color(c().text_sub)
                .into(),
        ])
        .spacing(6)
        .align_y(Center)
        .into(),
        Some(first) => {
            let extra = picks.len() - 1;
            let mut words = format!("{} · {}", name(s, f), cut(first));
            if extra > 0 {
                words = format!("{words} {}", i18n::fmt(s.mf_more_n, &[&extra]));
            }
            text::own(Role::CONTROL, words)
                .wrapping(iced::widget::text::Wrapping::None)
                .into()
        }
    };
    let active = !picks.is_empty();
    let b = button(container(label).center_y(Fill).padding([0.0, 12.0]))
        .height(CHIP_H)
        .padding(0)
        .style(move |_, status| chip_style(active, open, status));
    let b: Element<'a, Message> = focus::press(b, corner, Some(msg(Msg::Open(f)))).into();
    if !active {
        return b;
    }
    // (the ✕ is a part of the chip: its own press, the chip's fill behind it)
    let x = button(
        container(icon::icon(Icon::Close, 12.0).color(c().accent))
            .center(CHIP_H)
            .width(CHIP_H - 6.0),
    )
    .height(CHIP_H)
    .padding(0)
    .style(move |_, status| chip_style(true, false, status));
    let x = focus::press(x, corner, Some(msg(Msg::Remove(f))));
    dir::row([b, x.into()]).spacing(2).into()
}

/// Filled with the accent's soft tone when it holds a pick; the fill moves one step on hover or
/// while its checklist is open; nothing else changes.
fn chip_style(active: bool, open: bool, status: button::Status) -> button::Style {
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

fn clear_all<'a>(s: &'static Strings) -> Element<'a, Message> {
    let b = button(
        container(text::sub(Role::CONTROL, s.mf_clear_all))
            .center_y(Fill)
            .padding([0.0, 8.0]),
    )
    .height(CHIP_H)
    .padding(0)
    .style(|_, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then(|| c().hover.into()),
        text_color: c().text_sub,
        border: Border::default().rounded(scale::half(radius::FULL)),
        ..button::Style::default()
    });
    focus::press(b, scale::half(radius::FULL), Some(msg(Msg::Clear))).into()
}

/// A pick as a chip shows it: at most [`SHOWN`] characters.
fn cut(v: &str) -> String {
    match v.chars().count() > SHOWN {
        true => v.chars().take(SHOWN).chain(['…']).collect(),
        false => v.to_string(),
    }
}

/// `page` with the open checklist or the box's suggestions hung under their chip or box. A press
/// outside closes the checklist; the page under it is drawn as it is.
pub fn with_panels<'a>(
    state: &'a State,
    s: &'static Strings,
    page: Element<'a, Message>,
) -> Element<'a, Message> {
    let m = &state.library.music;
    let page = track(page, &m.page);
    // (closed, or not drawn yet: the same shape with empty layers, so a press that closes a list
    // does not rebuild the tree under its own release: `popover::layers`)
    let shown = match (m.open, m.suggest()) {
        (Some(f), _) => Some((dropped(state, s, f), m.chips[f.index()].get())),
        (None, Suggest::None) => None,
        (None, sg) => suggestions(sg).map(|p| (p, m.input.get())),
    };
    let base = m.page.get();
    let Some((panel, from)) = shown.filter(|(_, from)| from.width > 0.0 && base.width > 0.0) else {
        return layers(page, None, None, None);
    };
    let at = place(from, base);
    // (a press on another chip closes this list and goes on to open that chip's: one click)
    let others: Vec<_> = (Field::ALL.into_iter())
        .filter(|&f| Some(f) != m.open)
        .map(|f| m.chips[f.index()].clone())
        .collect();
    let catch = m
        .open
        .is_some()
        .then(|| lucidra_kit::popover::catch(msg(Msg::Close), &others));
    // (the card is on the menus' glass over a snapshot of the window, retaken when the page
    // under it moves: the open list is part of the stamp)
    let behind = Behind {
        window: state.window_size,
        region: Rectangle::with_size(state.window_size),
        stamp: super::super::current::page_stamp(state),
    };
    layers(
        page,
        catch,
        Some(pin(panel).position(at).into()),
        Some(behind),
    )
}

/// `f`'s checklist on the menus' glass, dropping from its chip (AC-FD-5): the glass at full
/// strength from the first frame, the card a few px up and its rows faded in inside it.
fn dropped<'a>(state: &'a State, s: &'static Strings, f: Field) -> Element<'a, Message> {
    let m = &state.library.music;
    let k = match m.drop().value() {
        Some(_) => m.drop().alpha(state.now),
        None => 1.0,
    };
    glass_card_dropping(k, || checklist(state, s, f), PANEL_W, 6.0)
}

/// Where a panel hangs, in the page's own space: under `from`, its start edge on it (its end edge
/// in right-to-left), kept inside the page.
fn place(from: Rectangle, base: Rectangle) -> Point {
    let x = match dir::rtl() {
        true => from.x + from.width - PANEL_W,
        false => from.x,
    };
    let x = x.min(base.x + base.width - PANEL_W - GAP).max(base.x + GAP);
    Point::new(x - base.x, from.y + from.height + 4.0 - base.y)
}

/// One checklist: a search, then a row per value (a tick, the value, its songs).
fn checklist<'a>(state: &'a State, s: &'static Strings, f: Field) -> Element<'a, Message> {
    let m = &state.library.music;
    let find = field::search(s.mf_values, &m.panel_search)
        .id(PANEL_ID)
        .on_input(|t| msg(Msg::PanelSearch(t)))
        .width(Fill);
    let rows: Vec<(&str, u32)> = match m.facet.as_ref().filter(|x| x.field == f) {
        Some(x) => {
            let q = m.panel_search.trim().to_lowercase();
            x.rows
                .iter()
                .filter(|(v, _)| q.is_empty() || v.to_lowercase().contains(&q))
                .map(|(v, n)| (&**v, *n))
                .collect()
        }
        None => Vec::new(),
    };
    let (more, none) = (rows.len() > ROWS, rows.is_empty());
    let mut list = column![].width(Fill);
    for (v, n) in rows.into_iter().take(ROWS) {
        list = list.push(value_row(f, v, n, m.filter.has(f, v)));
    }
    let loading = m.facet.as_ref().is_none_or(|x| x.field != f);
    let body: Element<'a, Message> = match (none, loading) {
        (true, true) => Space::new().height(ROW_H).into(),
        (true, false) => note(s.mf_none),
        _ => column![
            container(lucidra_kit::scroll::scroll(list).height(Length::Shrink))
                .max_height(PANEL_MAX),
            match more {
                true => note(s.mf_narrow),
                false => Space::new().into(),
            }
        ]
        .into(),
    };
    column![find, Space::new().height(6), body].into()
}

/// One value: its tick, its words (cut at the row's end) and its count.
fn value_row<'a>(f: Field, v: &str, n: u32, on: bool) -> Element<'a, Message> {
    let words = container(
        text::own(Role::CONTROL, v.to_string()).wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Fill)
    .align_x(dir::start())
    .clip(true);
    let content = dir::row([
        tick_box(on),
        words.into(),
        text::sub(Role::META, n.to_string()).into(),
    ])
    .spacing(10)
    .align_y(Center)
    .padding([0.0, 10.0]);
    row_button(content.into(), msg(Msg::Toggle(f, v.into())))
}

/// A list row's button: hover is a fill, nothing moves.
fn row_button<'a>(content: Element<'a, Message>, on_press: Message) -> Element<'a, Message> {
    let corner = scale::half(radius::TRACK);
    let b = button(container(content).center_y(Fill))
        .width(Fill)
        .height(ROW_H)
        .padding(0)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| c().hover.into()),
            text_color: c().text,
            border: Border::default().rounded(corner),
            ..button::Style::default()
        });
    focus::press(b, corner, Some(on_press)).into()
}

fn note<'a>(words: &'a str) -> Element<'a, Message> {
    container(text::sub(Role::META, words))
        .padding([8.0, 10.0])
        .into()
}

/// The box's suggestions: keys to begin (`artist:`), or the field's values with their counts.
fn suggestions<'a>(sg: Suggest) -> Option<Element<'a, Message>> {
    let rows: Vec<Element<'a, Message>> = match sg {
        Suggest::None => return None,
        Suggest::Keys(keys) => keys
            .into_iter()
            .map(|f| {
                let key = text::own(Role::CONTROL, format!("{}:", f.key()))
                    .font(lucidra_kit::text::mono(iced::font::Weight::Normal));
                row_button(
                    container(key).padding([0.0, 10.0]).into(),
                    msg(Msg::Complete(f)),
                )
            })
            .collect(),
        Suggest::Values(f, rows) => rows
            .into_iter()
            .map(|(v, n)| {
                let words = container(
                    text::own(Role::CONTROL, v.to_string())
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Fill)
                .align_x(dir::start())
                .clip(true);
                let line = dir::row([words.into(), text::sub(Role::META, n.to_string()).into()])
                    .spacing(10)
                    .align_y(Center)
                    .padding([0.0, 10.0]);
                row_button(line.into(), msg(Msg::Pick(f, v)))
            })
            .collect(),
    };
    (!rows.is_empty()).then(|| card(column(rows).into()))
}

/// The panel's card: the kit's dropdown card (the menus' glass), [`PANEL_W`] wide, 6 px in.
fn card<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    glass_card(content, PANEL_W, 6.0)
}
