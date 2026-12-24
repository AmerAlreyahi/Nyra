// SPDX-License-Identifier: GPL-3.0-or-later
//! What the window shows while something is held over it (AC-PF-12, `design/canvas/start-without-film` 9):
//! all of it dimmed, a dashed frame round the page (round the whole window over a photo or a film), what a
//! drop does, and the name of what is held.
use iced::widget::{Space, column, container, stack};
use iced::{Border, Element, Fill, Padding};
use lucidra_core::film;
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::Role;
use lucidra_kit::{context_menu, dir, dotted, floating_card, text};
use lucidra_platform::dropped::{Held, LINKS};

use crate::app::{Message, State};
use crate::i18n::Strings;

const CORNER: f32 = 20.0;
/// The widest name.
const NAME_W: f32 = 320.0;

/// The name of what is held: a file's (and how many more), a link's address without its query or password.
fn name(held: &Held) -> String {
    match held {
        Held::Files(first, n) => {
            let name = first.file_name().unwrap_or(first.as_os_str());
            match n {
                0 | 1 => name.to_string_lossy().into_owned(),
                n => format!("{} +{}", name.to_string_lossy(), n - 1),
            }
        }
        Held::Link(link) => {
            let rest = link.split_once("://").map_or(link.as_str(), |(_, r)| r);
            let rest = rest.split(['?', '#']).next().unwrap_or_default();
            let path = rest.split_once('/').map_or("", |(_, path)| path);
            match path.is_empty() {
                true => film::link_host(link).to_string(),
                false => format!("{}/{path}", film::link_host(link)),
            }
        }
    }
}

pub fn target<'a>(state: &State, held: &Held, s: &'static Strings) -> Element<'a, Message> {
    let link = matches!(held, Held::Link(_));
    let plays = match held {
        Held::Link(_) => true,
        Held::Files(path, _) => lucidra_player::video::is_video(path),
    };
    let glyph = |size: f32| {
        icon(
            match (link, plays) {
                (true, _) => Icon::Globe,
                (false, true) => Icon::Play,
                (false, false) => Icon::Download,
            },
            size,
        )
    };
    let takes = if LINKS { s.drop_d_link } else { s.drop_d };
    let role = Role::ROW_TITLE;
    let called = text::cut_middle(&name(held), text::size(role), text::font(role), NAME_W);
    let chip = container(
        dir::row(vec![
            glyph(16.0).color(c().text_sub).into(),
            text::text(role, called).color(c().text).into(),
        ])
        .spacing(8)
        .align_y(iced::Center),
    )
    .padding([10.0, 14.0])
    .style(|_| floating_card::card_style(12.0));
    let words = column![
        glyph(44.0).color(c().accent),
        text::text(Role::PAGE, if plays { s.drop_t_play } else { s.drop_t }).color(c().text),
        text::sub(Role::EMPTY_BODY, takes),
        Space::new().height(8),
        chip,
    ]
    .spacing(12)
    .align_x(iced::Center);
    // (round the page's own card; a photo or a film has the whole window)
    let around = match state.viewer.shown || state.video.covers() || state.song_expanded() {
        true => Padding::new(12.0),
        false => {
            let (page, body) = super::activity::content_rect(state);
            let rim = (state.window_size.width - body.width) / 2.0;
            Padding {
                top: state.window_size.height - rim - body.height + page.y,
                left: rim + page.x,
                right: rim + (body.width - page.x - page.width).max(0.0),
                bottom: rim + (body.height - page.y - page.height).max(0.0),
            }
        }
    };
    let framed = stack![
        dotted::dashed_frame(CORNER, 2.0),
        container(words).center(Fill)
    ]
    .width(Fill)
    .height(Fill);
    context_menu::inert(
        container(framed)
            .width(Fill)
            .height(Fill)
            .padding(around)
            .style(|_| container::Style {
                // (over photos and films the words must be read: the page all but gone)
                background: Some(
                    iced::Color {
                        a: 0.88,
                        ..themes::window()
                    }
                    .into(),
                ),
                border: Border::default().rounded(super::WINDOW_RADIUS),
                ..container::Style::default()
            })
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ac_pf_12_the_name_of_what_is_held() {
        let file = |n| name(&Held::Files("/p/beach.mp4".into(), n));
        assert_eq!(
            (file(1), file(3)),
            ("beach.mp4".into(), "beach.mp4 +2".into())
        );
        let link = |l: &str| name(&Held::Link(l.into()));
        assert_eq!(
            link("https://me:secret@a.org/live/x.m3u8?key=1"),
            "a.org/live/x.m3u8"
        );
        assert_eq!(link("https://a.org"), "a.org");
    }
}
