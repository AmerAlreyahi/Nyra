// SPDX-License-Identifier: GPL-3.0-or-later
//! Audio CDs (docs/specs/audio-cds.md; owner's approved design, 2027-01-01): their cards on the Music page, a disc's own
//! page, the question before its names are looked up, and the card that says a disc can't be read.
use std::sync::Arc;

use iced::widget::{Space, button as raw, column, container, image, opaque};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_core::cd;
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, fixed, player as p, radius, size};
use lucidra_kit::{button, chrome, dir, focus, glass, modal, scale, scroll, text};
use lucidra_sources::cd_names::Fault;

use super::drive::{Card, facts, height, play};
use super::library::{PAD_X, duration};
use super::music::{detail, rows};
use crate::app::cd::{CdMsg, Trouble};
use crate::app::{Message, State};
use crate::cds::CdIn;
use crate::i18n::{Strings, fmt};
use crate::player::Msg;

/// The cover on a disc's page.
const COVER: f32 = 116.0;
/// A row's number, or the sign that it plays.
const NUMBER_W: f32 = 28.0;
/// The failure card.
const TROUBLE: iced::Size = iced::Size::new(380.0, 176.0);
const PAD: f32 = 20.0;

fn msg(m: CdMsg) -> Message {
    Message::Cd(m)
}

/// "7 songs", "27 min".
fn sizes(d: &CdIn, s: &'static Strings) -> Vec<String> {
    let n = d.toc.songs().count();
    let count = if n == 1 { s.cd_song } else { s.sp_songs };
    let mut out = vec![fmt(count, &[&n])];
    out.extend(super::films::length((d.toc.secs() * 1000.0) as u32, s));
    out
}

/// The cards of the audio CDs that are in.
pub fn cards<'a>(state: &'a State, s: &'static Strings, width: f32) -> Element<'a, Message> {
    if state.cds.discs.is_empty() {
        return Space::new().into();
    }
    let card = |d: &Arc<CdIn>| {
        let named = !d.names.disc.title.is_empty();
        let mut facts: Vec<_> = named.then(|| s.cd_kind.to_string()).into_iter().collect();
        facts.extend(d.artist().map(String::from));
        facts.extend(sizes(d, s));
        Card {
            name: d.title(s).to_string(),
            facts,
            play: msg(CdMsg::Play(d.id.clone(), 0)),
            open: Some(msg(CdMsg::Open(d.id.clone()))),
        }
    };
    super::drive::cards(state.cds.discs.iter().map(card), s, width)
}

/// The cards over a list that scrolls on its own.
pub fn fixed<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let high = height(state.library.cds);
    container(cards(state, s, state.content_width() - 2.0 * PAD_X))
        .height(high)
        .padding([0.0, PAD_X])
        .into()
}

/// A disc's songs.
pub fn page<'a>(state: &'a State, d: &'a Arc<CdIn>, s: &'static Strings) -> Element<'a, Message> {
    let now = (state.player.shown()).and_then(|t| cd::parse(&t.path));
    let now = now.filter(|(id, _)| *id == d.id).map(|(_, n)| n);
    let songs = d.toc.songs().map(|x| {
        let secs = (x.secs() * 1000.0) as u32;
        row(d, x.number, secs, now == Some(x.number), s)
    });
    let list = column(songs).spacing(lucidra_kit::now_playing::ROW_GAP);
    let bottom = state.clearance().max(24.0);
    let inside = column![
        container(head(state, d, s)).padding(Padding::from([0.0, 12.0]).bottom(18.0)),
        list,
        Space::new().height(bottom),
    ];
    column![
        detail::back(s, msg(CdMsg::Back)),
        scroll::scroll(container(inside).padding([0.0, PAD_X - 12.0]))
            .width(Fill)
            .height(Fill)
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// A button beside the accent one, as tall as it.
fn quiet<'a>(label: &'static str, m: Option<Message>) -> Element<'a, Message> {
    container(button::control(button::label(label), size::CTA_H, m))
        .width(button::labelled_width(label))
        .into()
}

/// The disc's cover, what it is, and what can be done with it.
fn head<'a>(state: &'a State, d: &'a Arc<CdIn>, s: &'static Strings) -> Element<'a, Message> {
    // (one handle for good: a new one each time would be a new picture to unpack)
    static ART: std::sync::LazyLock<image::Handle> =
        std::sync::LazyLock::new(|| image::Handle::from_bytes(crate::cds::COVER));
    let cover = lucidra_kit::fade::picture(ART.clone())
        .width(COVER)
        .height(COVER)
        .border_radius(radius::CARD);
    let mut about: Vec<_> = d.artist().map(String::from).into_iter().collect();
    about.extend(sizes(d, s));
    let finding = state.cds.finding.is_some();
    let mut acts = vec![play(msg(CdMsg::Play(d.id.clone(), 0)), s)];
    if d.names.is_empty() {
        let label = if finding { s.cd_finding } else { s.cd_find };
        acts.push(quiet(label, (!finding).then_some(msg(CdMsg::AskNames))));
    }
    let free = !state.cds.ejecting;
    acts.push(quiet(
        s.cd_eject,
        free.then(|| msg(CdMsg::Eject(d.id.clone()))),
    ));
    let mut words = column![
        text::text(Role::META_STRONG, s.cd_kind).color(c().accent),
        text::line(Role::PAGE_HEAD, d.title(s), c().text),
        facts(Role::ROW_DESC, about),
        Space::new().height(6),
        dir::row(acts).spacing(8).align_y(Center),
    ]
    .spacing(4)
    .align_x(dir::start())
    .width(Fill);
    if let Some(f) = state.cds.fault {
        let why = match f {
            Fault::Unknown => s.cd_unknown,
            Fault::Busy | Fault::Unreachable => s.cd_away,
        };
        words = words.push(container(text::sub(Role::META, why)).padding(Padding::ZERO.top(6.0)));
    }
    dir::row([cover.into(), words.into()])
        .spacing(20)
        .align_y(Center)
        .into()
}

fn row<'a>(d: &CdIn, n: u8, ms: u32, on: bool, s: &'static Strings) -> Element<'a, Message> {
    let number: Element<'a, Message> = match on {
        true => icon(Icon::AudioLines, 16.0).color(c().accent).into(),
        false => text::own(Role::META, n.to_string())
            .color(c().text_muted)
            .into(),
    };
    let ink = if on { c().accent } else { c().text };
    let title = d.song_title(n, s);
    // (a song of somebody else's than the disc's says whose)
    let own = d.names.songs.get(&n).map(|x| x.artist.as_str());
    let own = own.filter(|a| !a.is_empty() && Some(*a) != d.artist());
    let mut words = column![rows::line(Role::ROW_TITLE, title, ink)]
        .spacing(2)
        .width(Fill);
    if let Some(artist) = own {
        words = words.push(rows::line(Role::META, artist.to_string(), c().text_sub));
    }
    let inside = dir::row([
        container(number).width(NUMBER_W).center_x(NUMBER_W).into(),
        words.into(),
        container(text::sub(Role::META, duration(ms)))
            .width(rows::TIME_W)
            .align_x(dir::end())
            .into(),
    ]);
    let corner = scale::half(radius::TRACK);
    let b = raw(container(inside.spacing(12).align_y(Center).padding([0.0, 12.0])).center_y(Fill))
        .width(Fill)
        .height(p::QUEUE_ROW)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            let back = match (on, hot) {
                (true, _) => Some(c().accent_soft),
                (_, hot) => hot.then(|| c().hover),
            };
            raw::Style {
                background: back.map(Into::into),
                text_color: c().text,
                border: Border::default().rounded(corner),
                ..raw::Style::default()
            }
        });
    focus::press(b, corner, Some(msg(CdMsg::Play(d.id.clone(), n)))).into()
}

/// "Find song names online?": what goes where, before anything does.
pub fn find_names<'a>(s: &'static Strings) -> Element<'a, Message> {
    modal::pad(vec![
        modal::header(s.cd_ask_title, None, Message::CloseModal),
        container(text::sub(Role::ROW_DESC, s.cd_ask_body))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        modal::buttons(vec![
            button::cancel(
                button::label(s.cd_not_now),
                button::Kind::Elevated,
                Message::CloseModal,
            ),
            button::button(
                button::label(s.cd_ask_go),
                button::Kind::Accent,
                Some(msg(CdMsg::FindNames)),
            ),
        ]),
    ])
}

/// The card that says a disc can't be read, over the page, on the same glass as the floating player.
pub fn trouble<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let layer = state.cds.card.view(state.now, None, |t| {
        container(opaque(card(t, s))).center(Fill).into()
    })?;
    // (Saver has no glass: the flat face)
    if state.activity.saver {
        return Some(layer);
    }
    let window = state.window_size;
    // (the blur reaches past the card's edge)
    let at = iced::Size::new(TROUBLE.width + 96.0, TROUBLE.height + 96.0);
    let corner = iced::Point::new(
        ((window.width - at.width) / 2.0).max(0.0),
        ((window.height - at.height) / 2.0).max(0.0),
    );
    let region = iced::Rectangle::new(corner, at);
    let stamp = super::current::backdrop_stamp(state);
    Some(glass::live(window, region, stamp, layer))
}

fn card<'a>(t: &Trouble, s: &'static Strings) -> Element<'a, Message> {
    let (title, body) = match t.gone {
        true => (s.cd_gone, s.cd_gone_d),
        false => (s.cd_bad, s.cd_bad_d),
    };
    let other = match t.gone {
        true => (s.close, CdMsg::Dismiss),
        false => (s.cd_eject, CdMsg::Eject(t.disc.clone())),
    };
    // (each line centred on its own: see the kit's `empty_state`)
    let lines = text::broken(Role::ROW_DESC, body, TROUBLE.width - 2.0 * PAD).into_iter();
    let lines = lines.map(|l| text::sub(Role::ROW_DESC, l).into());
    let inside = column![
        icon(Icon::Disc, 28.0).color(fixed::DANGER),
        text::text(Role::CARD_TITLE, title).color(c().text),
        column(lines).align_x(Center),
        Space::new().height(4),
        dir::row([
            container(button::button(
                button::label(s.try_again),
                button::Kind::Accent,
                Some(Message::Player(Msg::Retry)),
            ))
            .width(button::labelled_width(s.try_again))
            .into(),
            quiet(other.0, Some(msg(other.1))),
        ])
        .spacing(8),
    ]
    .spacing(8)
    .width(Fill)
    .align_x(Center);
    let body = container(inside).width(TROUBLE.width).padding(PAD);
    chrome::card(body, radius::CARD)
}
