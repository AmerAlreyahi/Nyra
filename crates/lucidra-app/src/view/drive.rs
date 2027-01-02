// SPDX-License-Identifier: GPL-3.0-or-later
//! "In the drive" at the top of the Videos page (docs/specs/discs.md; owner's approved design, 2027-01-01): a card for
//! each disc, in the room the page's grid leaves it.
use iced::widget::{Space, column, container};
use iced::{Border, Center, Element, Fill};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::{Role, radius};
use lucidra_kit::{button, dir, focus, text};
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

/// What a disc's card says and does.
pub struct Card {
    pub name: String,
    pub facts: Vec<String>,
    pub play: Message,
    /// A press beside Play.
    pub open: Option<Message>,
}

/// "In the drive" over its cards.
pub fn cards<'a>(
    list: impl Iterator<Item = Card>,
    s: &'static Strings,
    width: f32,
) -> Element<'a, Message> {
    let head = text::text(super::library::SECTION_HEAD, s.d_drive);
    let mut out = column![
        container(head)
            .height(HEAD)
            .width(Fill)
            .align_x(dir::start())
            .align_y(Center)
    ]
    .width(width);
    for one in list {
        out = out.push(container(card(one, s)).height(CARD + GAP));
    }
    out.into()
}

/// Facts about a disc, a dot between them, each on its own: a name in Latin letters beside Arabic ones keeps its place.
pub fn facts<'a>(role: Role, facts: Vec<String>) -> Element<'a, Message> {
    dir::row(facts.into_iter().enumerate().flat_map(|(i, fact)| {
        let dot = (i > 0).then(|| text::sub(role, "·").into());
        dot.into_iter()
            .chain([text::own(role, fact).color(c().text_sub).into()])
    }))
    .spacing(7)
    .into()
}

pub fn view<'a>(state: &'a State, s: &'static Strings, width: f32) -> Element<'a, Message> {
    let discs = state.drives.discs.iter().enumerate();
    cards(discs.map(|(at, d)| film(at, d, s)), s, width)
}

fn film(at: usize, d: &Disc, s: &'static Strings) -> Card {
    let mut facts = vec![d.kind.name().to_string()];
    if let Some(film) = d.film().and_then(|at| d.titles.get(at)) {
        facts.extend(super::films::length((film.secs * 1000.0) as u32, s));
    }
    if d.titles.len() > 1 {
        facts.push(s.d_n_titles.replacen("{}", &d.titles.len().to_string(), 1));
    }
    Card {
        name: called(d),
        facts,
        play: Message::Drive(DriveMsg::Play(at)),
        open: None,
    }
}

/// "Play" with its glyph, and how wide it is.
pub fn play<'a>(msg: Message, s: &'static Strings) -> Element<'a, Message> {
    let face = dir::row([
        icon(Icon::Play, 14.0).color(themes::on(c().accent)).into(),
        button::label(s.m_play).into(),
    ]);
    let play = button::button(
        face.spacing(8).align_y(Center),
        button::Kind::Accent,
        Some(msg),
    );
    container(play)
        .width(button::labelled_width(s.m_play) + 22.0)
        .into()
}

fn card<'a>(d: Card, s: &'static Strings) -> Element<'a, Message> {
    let words = column![
        text::line(Role::ROW_TITLE, &d.name, c().text),
        facts(Role::META, d.facts),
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
    let inside = container(
        dir::row([
            tile.into(),
            words.into(),
            Space::new().width(8).into(),
            play(d.play, s),
        ])
        .spacing(14)
        .align_y(Center),
    )
    .height(CARD)
    .width(Fill)
    .padding([0.0, (CARD - TILE) / 2.0 + 2.0])
    .align_y(Center);
    let Some(open) = d.open else {
        return inside
            .style(|_| {
                container::Style::default()
                    .background(c().card_idle)
                    .border(Border::default().rounded(radius::CARD))
            })
            .into();
    };
    let whole = iced::widget::button(inside).padding(0).style(|_, status| {
        use iced::widget::button::{Status, Style};
        let hot = matches!(status, Status::Hovered | Status::Pressed);
        Style {
            background: Some(
                if hot {
                    c().elevated_hover
                } else {
                    c().card_idle
                }
                .into(),
            ),
            text_color: c().text,
            border: Border::default().rounded(radius::CARD),
            ..Style::default()
        }
    });
    focus::press(whole, radius::CARD, Some(open)).into()
}
