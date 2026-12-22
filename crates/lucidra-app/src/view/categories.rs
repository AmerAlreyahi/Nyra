// SPDX-License-Identifier: GPL-3.0-or-later
//! The Categories page (`Route::Categories`; owner 2026-12-22, design A): one rounded cover per
//! category that holds something, in groups, on the People page's tile grid. Pure.
use iced::widget::{Space, button, column, container, responsive};
use iced::{Center, Element, Fill, Padding, Size};
use lucidra_kit::anim::{Look, Reactive};
use lucidra_kit::icon::Icon;
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{dir, focus, text, themes::c};
use lucidra_library::categories::summary::Tile;
use lucidra_library::categories::{self, Source};

use super::library::{PAD_X, group, head_pad};
use super::music::covers::tiles;
use crate::app::{Message, SettingsPage, State};
use crate::i18n::{self, Strings};
use crate::library::music_layout::{CAPTION, GAP, Geo};
use crate::route::Route;
use crate::settings_search::{Spot, Words};
use lucidra_core::zoom::Zoom;

/// The rule categories' groups, as shown, under "From the picture" (the model's).
pub(crate) const GROUPS: [(Words, &[&str]); 4] = [
    (|s| s.cats_g_res, &["res_8k", "res_4k", "res_2k", "res_fhd"]),
    (
        |s| s.cats_g_shape,
        &["vertical", "horizontal", "square", "ultrawide", "panorama"],
    ),
    (|s| s.cats_g_wall, &["wallpaper_desktop", "wallpaper_phone"]),
    (|s| s.cats_g_camera, &["screenshot", "selfie", "burst"]),
];
/// A group heading's line with its room below.
const HEADING: f32 = 36.0;

pub fn page<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let head = column![
        text::line(Role::PAGE, s.cats_title, c().text),
        text::sub(Role::META, s.cats_sub),
    ]
    .spacing(2)
    .align_x(dir::start())
    .width(Fill);
    let head = container(head).padding(head_pad()).width(Fill);
    let view = &state.library.categories;
    if view.tiles.is_empty() {
        // (the first read still running: the title alone)
        return match view.loaded {
            true => column![head, empty(s)].width(Fill).height(Fill).into(),
            false => column![head].into(),
        };
    }
    column![head, responsive(move |size| grid(state, s, size))]
        .width(Fill)
        .height(Fill)
        .into()
}

/// Nothing to show: one line and a quiet link to the setting.
fn empty<'a>(s: &'static Strings) -> Element<'a, Message> {
    let line = text::sub(Role::EMPTY_BODY, s.cats_empty);
    let link = button(text::text(Role::EMPTY_BODY, s.cats_empty_link).color(c().accent))
        .padding(0)
        .style(|_, _| button::Style::default());
    let go = Message::SettingsAt(SettingsPage::Library, Spot::Smart);
    let link = focus::press(link, radius::MENU_ITEM, Some(go));
    column![
        Space::new().height(iced::Length::FillPortion(2)),
        column![line, link].spacing(8).align_x(Center),
        Space::new().height(iced::Length::FillPortion(3)),
    ]
    .width(Fill)
    .height(Fill)
    .align_x(Center)
    .into()
}

/// The groups with their tiles: the model's by count (most first), then the rules' in their
/// fixed order. A group with no tile is left out.
pub(crate) fn groups<'a>(
    s: &'static Strings,
    all: &'a [Tile],
) -> Vec<(&'static str, Vec<&'a Tile>)> {
    let model = |id: &str| categories::by_id(id).is_some_and(|c| c.source == Source::Model);
    let mut picture: Vec<&Tile> = all.iter().filter(|t| model(t.id)).collect();
    picture.sort_by_key(|t| std::cmp::Reverse(t.count));
    let mut out = vec![(s.cats_g_picture, picture)];
    out.extend(GROUPS.iter().map(|(name, ids)| {
        let list = ids
            .iter()
            .filter_map(|id| all.iter().find(|t| t.id == *id))
            .collect();
        (name(s), list)
    }));
    out.retain(|g| !g.1.is_empty());
    out
}

fn grid<'a>(state: &'a State, s: &'static Strings, size: Size) -> Element<'a, Message> {
    let geo = Geo::of((size.width - 2.0 * PAD_X).max(1.0), Zoom::Medium);
    let pitch = geo.tile + CAPTION + GAP;
    let view = &state.library.categories;
    // ponytail: no virtual grid; one tile per category, 92 at most.
    let mut col = column![].width(Fill);
    for (name, list) in groups(s, &view.tiles) {
        col = col.push(
            container(text::line(Role::PAGE_TITLE, name, c().text))
                .width(Fill)
                .height(HEADING),
        );
        for row in list.chunks(geo.cols) {
            let row = row
                .iter()
                .map(|t| tile(s, t, view.covers.get(&t.cover).cloned(), geo.tile))
                .collect();
            col = col.push(tiles(row, pitch));
        }
        col = col.push(Space::new().height(8));
    }
    col = col.push(Space::new().height(state.clearance().max(24.0)));
    lucidra_kit::scroll::scroll(container(col).padding(Padding::ZERO.left(PAD_X).right(PAD_X)))
        .width(Fill)
        .height(Fill)
        .into()
}

fn tile<'a>(
    s: &'static Strings,
    t: &Tile,
    handle: Option<iced::widget::image::Handle>,
    size: f32,
) -> Element<'a, Message> {
    let open = Message::Go(Route::Category(t.id));
    let art = button(lucidra_kit::now_playing::art_or(
        handle,
        Icon::Sparkles,
        size,
        radius::CARD,
    ))
    .padding(0)
    .style(|_, _| button::Style::default());
    let art = focus::press(art, radius::CARD, Some(open.clone()));
    let art = Reactive::new(art, Look::MEDIA).radius(radius::CARD);
    let name = categories::by_id(t.id).map_or("", |x| x.name(s.app_name == "نيرا"));
    let count = i18n::fmt(s.people_n_photos, &[&group(u64::from(t.count))]);
    let caption = button(
        container(
            column![
                text::line(Role::ROW_TITLE, name, c().text),
                text::line(Role::META, &count, c().text_sub),
            ]
            .spacing(2)
            .align_x(dir::start()),
        )
        .width(size)
        .padding(Padding::ZERO.top(8)),
    )
    .padding(0)
    .style(|_, _| button::Style::default())
    .on_press(open);
    container(column![art, caption].width(size))
        .width(size)
        .into()
}
