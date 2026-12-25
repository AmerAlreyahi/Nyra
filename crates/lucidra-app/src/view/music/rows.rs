// SPDX-License-Identifier: GPL-3.0-or-later
//! The list rows the Music page shares (the queue's look: 52 px rows, 40 px art, kept minimal,
//! docs/specs/music-recent.md and media-folders.md list the differences from the board): one
//! song of a list, and one entry of Recently played; and the one-line text both and the tiles'
//! captions use.
use iced::widget::text::IntoFragment;
use iced::widget::{button, column, container};
use iced::{Border, Center, Color, Element, Fill};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, player as p, radius};
use lucidra_kit::{dir, focus, text};

use crate::app::Message;
use crate::covers::Cover;

/// The album column's width in a song list.
pub const ALBUM_W: f32 = 220.0;
/// The length column's width.
pub const TIME_W: f32 = 48.0;
/// The heart's column (its press area).
pub const HEART_W: f32 = 32.0;

/// One line of `t` in `role`, cut at the edge, starting at the reading side.
pub fn line<'a>(role: Role, t: impl IntoFragment<'a>, colour: Color) -> Element<'a, Message> {
    container(
        text::own(role, t)
            .color(colour)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Fill)
    .align_x(dir::start())
    .clip(true)
    .into()
}

/// A row's button: a fill on hover, the keyboard's focus ring, `msg` on a press.
fn press<'a>(content: Element<'a, Message>, msg: Message) -> Element<'a, Message> {
    let corner = lucidra_kit::scale::half(radius::TRACK);
    let b = button(container(content).center_y(Fill))
        .width(Fill)
        .height(p::QUEUE_ROW)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hot.then(|| c().hover.into()),
                text_color: c().text,
                border: Border::default().rounded(corner),
                ..button::Style::default()
            }
        });
    focus::press(b, corner, Some(msg)).into()
}

/// The cover, then `words`, then `tail` cells, in a row's padding.
fn content<'a>(
    cover: Cover,
    words: Element<'a, Message>,
    tail: Vec<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut cells = vec![cover.tile(), words];
    cells.extend(tail);
    dir::row(cells)
        .spacing(12)
        .align_y(Center)
        .padding([0.0, 12.0])
        .into()
}

fn two_lines<'a>(
    title: impl IntoFragment<'a>,
    artist: impl IntoFragment<'a>,
) -> Element<'a, Message> {
    column![
        line(Role::ROW_TITLE, title, c().text),
        line(Role::META, artist, c().text_sub),
    ]
    .spacing(2)
    .width(Fill)
    .into()
}

/// The heart, filled in the accent while on, else its outline in `ink`.
pub fn heart_glyph<'a>(on: bool, px: f32, ink: Color) -> Element<'a, Message> {
    match on {
        true => lucidra_kit::floating_toolbar::glyph_filled(Icon::Heart, px),
        false => icon::icon(Icon::Heart, px).color(ink).into(),
    }
}

/// A row's heart (AC-SH-2): its own press inside the row's, which does not play the song.
fn heart<'a>(on: bool, msg: Message) -> Element<'a, Message> {
    let corner = lucidra_kit::scale::half(radius::TRACK);
    let b = button(container(heart_glyph(on, 16.0, c().text_muted)).center(Fill))
        .width(HEART_W)
        .height(HEART_W)
        .padding(0)
        .style(move |_, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| c().hover.into()),
            border: Border::default().rounded(corner),
            ..button::Style::default()
        });
    focus::press(b, corner, Some(msg)).into()
}

/// One song of a list: its cover (the plain tile until it is made), its title over its artist,
/// its album, its heart (`on`, and what a press of it does), its length.
#[allow(clippy::too_many_arguments)] // (a row's cells, each once)
pub fn song<'a>(
    cover: Cover,
    title: String,
    artist: &'a str,
    album: &'a str,
    len: String,
    (on, mark): (bool, Message),
    msg: Message,
) -> Element<'a, Message> {
    let album = container(line(Role::META, album, c().text_sub)).width(ALBUM_W);
    let len = container(text::sub(Role::META, len))
        .width(TIME_W)
        .align_x(dir::end());
    press(
        content(
            cover,
            two_lines(title, artist),
            vec![album.into(), heart(on, mark), len.into()],
        ),
        msg,
    )
}

/// One entry of Recently played: when it played at the end.
pub fn played<'a>(
    cover: Cover,
    title: &'a str,
    artist: &'a str,
    when: String,
    msg: Message,
) -> Element<'a, Message> {
    press(
        content(
            cover,
            two_lines(title, artist),
            vec![
                text::sub(Role::META, when).into(),
                iced::widget::Space::new().width(0).into(),
            ],
        ),
        msg,
    )
}
