// SPDX-License-Identifier: GPL-3.0-or-later
//! "In the drive" at the top of the Videos page (docs/specs/discs.md; owner's approved design, 2027-01-01): a card for
//! each disc, in the room the page's grid leaves it.
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{button, dir, text};
use lucidra_player::disc::Disc;

use crate::app::drive::{DriveMsg, called};
use crate::app::{Message, State};
use crate::i18n::Strings;

const HEAD: f32 = 44.0;
const CARD: f32 = 68.0;
const TILE: f32 = 46.0;
const GAP: f32 = 8.0;
/// The room between the cards and what follows.
const AFTER: f32 = 10.0;

/// What `n` discs take of the page's top (0: there are none).
pub fn height(n: usize) -> f32 {
    match n {
        0 => 0.0,
        n => HEAD + n as f32 * (CARD + GAP) + AFTER,
    }
}

pub fn view<'a>(state: &'a State, s: &'static Strings, width: f32) -> Element<'a, Message> {
    let head = text::text(super::library::SECTION_HEAD, s.d_drive);
    let mut out = column![
        container(head)
            .height(HEAD)
            .width(Fill)
            .align_x(dir::start())
            .align_y(Center)
    ]
    .width(width);
    for (at, d) in state.drives.discs.iter().enumerate() {
        out = out.push(container(card(at, d, s)).height(CARD + GAP));
    }
    out.into()
}

fn card<'a>(at: usize, d: &Disc, s: &'static Strings) -> Element<'a, Message> {
    let mut facts = vec![d.kind.name().to_string()];
    if let Some(film) = d.film().and_then(|at| d.titles.get(at)) {
        facts.extend(super::films::length((film.secs * 1000.0) as u32, s));
    }
    if d.titles.len() > 1 {
        facts.push(s.d_n_titles.replacen("{}", &d.titles.len().to_string(), 1));
    }
    let words = column![
        text::line(Role::ROW_TITLE, &called(d), c().text),
        // (each on its own: a name in Latin letters beside Arabic ones keeps its place)
        dir::row(facts.into_iter().enumerate().flat_map(|(i, fact)| {
            let dot = (i > 0).then(|| text::sub(Role::META, "·").into());
            dot.into_iter()
                .chain([text::own(Role::META, fact).color(c().text_sub).into()])
        }))
        .spacing(7),
    ]
    .spacing(4)
    .align_x(dir::start())
    .width(Fill);
    let tile = container(icon(Icon::Disc, 22.0).color(c().accent))
        .center(TILE)
        .style(|_| {
            container::Style::default()
                .background(c().accent_soft)
                .border(Border::default().rounded(radius::CONTROL))
        });
    let wide = button::labelled_width(s.m_play) + 22.0;
    let play = button::button(
        dir::row([
            icon(Icon::Play, 14.0).color(themes::on(c().accent)).into(),
            button::label(s.m_play).into(),
        ])
        .spacing(8)
        .align_y(Center),
        button::Kind::Accent,
        Some(Message::Drive(DriveMsg::Play(at))),
    );
    container(
        dir::row([
            tile.into(),
            words.into(),
            Space::new().width(8).into(),
            container(play).width(wide).into(),
        ])
        .spacing(14)
        .align_y(Center),
    )
    .height(CARD)
    .width(Fill)
    .padding([0.0, (CARD - TILE) / 2.0 + 2.0])
    .align_y(Center)
    .style(|_| {
        container::Style::default()
            .background(c().card_idle)
            .border(Border::default().rounded(radius::CARD))
    })
    .into()
}
