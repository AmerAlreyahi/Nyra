// SPDX-License-Identifier: GPL-3.0-or-later
//! "Links you opened" at the top of the Videos page (docs/specs/links.md, `design/canvas/source-filter` 8): it scrolls
//! with the page's grid, which leaves it [`height`] at its top.
use iced::widget::{Space, button, column, container, stack};
use iced::{Border, Center, ContentFit, Element, Fill, Length};
use lucidra_core::settings_links::Opened;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::tokens::media as m;
use lucidra_kit::{dir, focus, media, text};

use crate::app::links::LinkMsg;
use crate::app::{Message, State};
use crate::context::Place;
use crate::i18n::Strings;

const HEAD: f32 = 44.0;
const GAP: f32 = 14.0;
const WORDS: f32 = 50.0;
/// The room between the links and the videos.
const AFTER: f32 = 10.0;
/// The narrowest a link is.
const LEAST: f32 = 190.0;
const HEART: f32 = 32.0;

fn on(m: LinkMsg) -> Message {
    Message::Link(m)
}

fn columns(width: f32) -> usize {
    (((width + GAP) / (LEAST + GAP)).floor() as usize).clamp(1, 8)
}

fn rows(width: f32, n: usize, all: bool) -> usize {
    match all {
        true => n.div_ceil(columns(width)),
        false => 1,
    }
}

fn tile(width: f32) -> (f32, f32) {
    let n = columns(width) as f32;
    let w = ((width - GAP * (n - 1.0)) / n).floor();
    (w, (w * 9.0 / 16.0).round())
}

/// What the links take of a page `width` wide (0: there are none).
pub fn height(width: f32, n: usize, all: bool) -> f32 {
    match n {
        0 => 0.0,
        _ => HEAD + rows(width, n, all) as f32 * (tile(width).1 + WORDS + GAP) + AFTER,
    }
}

pub fn view<'a>(state: &'a State, s: &'static Strings, width: f32) -> Element<'a, Message> {
    let (links, all) = (&state.settings.video.links, state.links.all);
    let cols = columns(width);
    let quiet = |words: &'a str, m: LinkMsg| {
        lucidra_kit::button::button(
            text::text(Role::CONTROL, words).color(c().accent),
            lucidra_kit::button::Kind::Quiet,
            Some(on(m)),
        )
    };
    let mut head = vec![
        text::text(super::library::SECTION_HEAD, s.lk_title).into(),
        Space::new().width(Fill).into(),
    ];
    if links.len() > cols {
        let words = if all { s.lk_fewer } else { s.lk_all };
        head.push(quiet(words, LinkMsg::All(!all)));
    }
    head.push(quiet(s.m_open_link, LinkMsg::Ask));
    let head = dir::row(head).spacing(18).align_y(Center).height(HEAD);
    let shown = &links[..links.len().min(if all { usize::MAX } else { cols })];
    let mut out = column![head].spacing(0).width(width);
    for row in shown.chunks(cols) {
        let row = row.iter().map(|l| link(state, s, l, tile(width)));
        let row = dir::row(row.collect::<Vec<_>>()).spacing(GAP);
        out = out.push(container(row).height(tile(width).1 + WORDS + GAP));
    }
    out.into()
}

fn link<'a>(
    state: &'a State,
    s: &'static Strings,
    l: &'a Opened,
    (w, h): (f32, f32),
) -> Element<'a, Message> {
    let pic: Element<'a, Message> = match state.links.pictures.get(&l.address) {
        Some(p) => media::clip(
            media::picture(p.clone())
                .width(w)
                .height(h)
                .border_radius(m::TILE_RADIUS)
                .content_fit(ContentFit::Cover),
        ),
        None => {
            let glyph = if l.secs == 0 {
                Icon::AudioLines
            } else {
                Icon::Globe
            };
            super::library::blank(w, h, 1.0, icon::icon(glyph, 26.0).color(c().accent).into())
        }
    };
    let pic = lucidra_kit::anim::Reactive::new(pic, lucidra_kit::anim::Look::MEDIA)
        .radius(m::TILE_RADIUS)
        .play();
    let time = match l.secs {
        0 => s.lk_live.to_string(),
        n => super::library::duration(n.saturating_mul(1000)),
    };
    let time = media::glass_pill(text::own(Role::META_STRONG, time).color(m::ON_GLASS));
    let time = container(time)
        .width(w)
        .height(h)
        .align_x(dir::end())
        .align_y(iced::Alignment::End)
        .padding(6);
    let pic: Element<'a, Message> = stack![pic, time].into();
    let play = button(pic)
        .padding(0)
        .width(w)
        .height(h)
        .style(|_, _| button::Style::default());
    let play = focus::press(
        play,
        m::TILE_RADIUS,
        Some(on(LinkMsg::Play(l.address.clone()))),
    );
    let address = l.address.clone();
    let play = lucidra_kit::context_menu::area(play, false, move |at, key| {
        Message::Ctx(crate::context::Msg::Open(
            Place::Link(address.clone()),
            at,
            key,
        ))
    });
    let site = match lucidra_core::tube::is_youtube(&l.address) {
        true => "YouTube",
        false => lucidra_core::film::link_host(&l.address),
    };
    let day = super::library::section_words(l.day, state.library.today, 1, s).0;
    let words = column![
        text::line(Role::ROW_TITLE, &l.title, c().text),
        text::line(Role::META, &format!("{site} · {day}"), c().text_sub),
    ]
    .spacing(2)
    .width(Length::Fixed(w - HEART));
    let heart = super::music::rows::heart_glyph(l.kept, 16.0, c().text_muted);
    let heart = button(container(heart).center(Fill))
        .width(HEART)
        .height(HEART)
        .padding(0)
        .style(|_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| c().hover.into()),
            border: Border::default().rounded(HEART / 2.0),
            ..button::Style::default()
        });
    let heart = focus::press(
        heart,
        HEART / 2.0,
        Some(on(LinkMsg::Keep(l.address.clone()))),
    );
    let heart = lucidra_kit::tooltip::tip(
        heart,
        if l.kept { s.lk_unkeep } else { s.lk_keep },
        iced::widget::tooltip::Position::Bottom,
    );
    let words = container(dir::row([words.into(), heart]).align_y(Center))
        .height(WORDS)
        .padding(iced::Padding::ZERO.top(6.0));
    column![play, words].width(w).into()
}
