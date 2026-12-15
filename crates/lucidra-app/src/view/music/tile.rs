// SPDX-License-Identifier: GPL-3.0-or-later
//! A picture tile of the Music page (AC-MV-2, AC-MV-4, AC-MV-5): the cover (square, or round for
//! an artist) over a two-line caption. The calm hover (`lucidra_kit::calm`): the frame stays
//! still, the picture inside zooms 3 % over 200 ms, a soft outline and a play badge appear. A
//! click opens, the badge plays.
use iced::Element;
use iced::widget::{button, column, container};
use lucidra_kit::anim::calm::Calm;
use lucidra_kit::focus;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use super::rows::line;
use crate::app::Message;
use crate::covers::Cover;
use crate::library::music_layout::CAPTION;

/// The play badge's diameter.
const BADGE: f32 = 44.0;
/// A square cover's corners.
pub const CORNER: f32 = 10.0;

/// What one tile shows and does.
pub struct Tile {
    pub cover: Cover,
    /// The tile's side, px.
    pub size: f32,
    /// A round picture (an artist).
    pub round: bool,
    pub name: String,
    pub sub: String,
    /// A click on the picture or the caption.
    pub open: Message,
    /// A click on the play badge.
    pub play: Message,
}

/// `Calm` at rest (`posed`): the goldens' and the tests' tile; `hover` is how far the calm hover
/// has come (0..1).
pub fn tile<'a>(t: Tile, hover: Option<f32>) -> Element<'a, Message> {
    let corner = match t.round {
        true => t.size / 2.0,
        false => CORNER,
    };
    let art = button(t.cover.art(t.size, corner))
        .padding(0)
        .style(|_, _| button::Style::default());
    let art = focus::press(art, corner, Some(t.open.clone()));
    let mut calm = Calm::new(art, corner).badge(BADGE, t.play);
    if let Some(h) = hover {
        calm = calm.posed(h);
    }
    let caption = button(
        container(
            column![
                line(Role::ROW_TITLE, t.name, c().text),
                line(Role::META, t.sub, c().text_sub),
            ]
            .spacing(2),
        )
        .width(t.size)
        .height(CAPTION)
        .padding(iced::Padding::ZERO.top(8)),
    )
    .padding(0)
    .style(|_, _| button::Style::default())
    .on_press(t.open);
    column![Element::from(calm), caption].width(t.size).into()
}
