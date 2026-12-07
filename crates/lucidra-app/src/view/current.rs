// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player's layer over the content card (docs/specs/floating-player.md AC-FP-2..6):
//! the pill (a song) or the picture card (a film) at the remembered bottom corner, 16 px in;
//! while it is dragged, a transparent layer follows the pointer; the 4 s Resume toast after ×.
//! Pure: a function of `State`.
use iced::widget::{Space, container, mouse_area, shader, stack};
use iced::{Element, Fill, Padding};
use lucidra_core::settings::Corner;
use lucidra_kit::float_player::{self as fp, FloatPlayer, Press, Words};
use lucidra_kit::{glass, media, toast};

use super::surface::Surface;
use crate::app::{Message, State};
use crate::current::{Item, Msg};
use crate::i18n::Strings;

fn on(press: Press) -> Message {
    Message::Current(Msg::Press(press))
}

fn words(s: &'static Strings) -> Words {
    Words {
        previous: s.w_previous,
        play: s.w_play,
        pause: s.w_pause,
        next: s.w_next,
        expand: s.fp_expand,
        stop: s.fp_stop,
    }
}

/// The film's live picture for the card: the engine's surface (no second engine), the newest
/// frame as an image on the CPU renderer, or the goldens' still.
fn picture<'a>(state: &'a State) -> Element<'a, Message> {
    let v = &state.video;
    match (&v.still, &v.frames) {
        (Some(h), _) => glass::contained(h.clone(), iced::Color::BLACK),
        (None, Some(_)) if super::surface::cpu_renderer() => match &v.cpu_frame {
            Some(h) => media::contain(h.clone()),
            None => Space::new().into(),
        },
        (None, Some(frames)) => shader(Surface {
            frames: frames.clone(),
        })
        .width(Fill)
        .height(Fill)
        .into(),
        _ => Space::new().into(),
    }
}

/// The floating player itself, for the item shown.
fn widget<'a>(state: &'a State, item: Item, s: &'static Strings) -> Element<'a, Message> {
    let fraction = |pos: f64, dur: Option<f64>| match dur {
        Some(d) if d > 0.0 => (pos / d) as f32,
        _ => 0.0,
    };
    let p = match item {
        Item::Song => {
            let pl = &state.player;
            let t = pl.current().or_else(|| pl.queue.get(0));
            FloatPlayer {
                size: fp::Size::Pill,
                art: t
                    .and_then(|t| t.art_key())
                    .and_then(|k| pl.row_art(k))
                    .map(|a| a.row.clone()),
                picture: None,
                title: t.map_or("", |t| t.title.as_str()),
                byline: t.and_then(|t| t.artist()).unwrap_or(s.unknown_artist),
                playing: pl.playing(),
                siblings: (pl.has_previous(), true),
                progress: fraction(pl.position, pl.duration),
                words: words(s),
            }
        }
        Item::Video => {
            let v = &state.video;
            FloatPlayer {
                size: fp::Size::Card,
                art: None,
                picture: Some(picture(state)),
                title: v
                    .path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|n| n.to_str())
                    .unwrap_or(""),
                byline: s.g_media,
                playing: v.playing(),
                siblings: (false, false),
                progress: fraction(v.position, v.duration),
                words: words(s),
            }
        }
    };
    fp::float_player(p, on)
}

/// The layer over the content card: the floating player at its corner (or following a drag),
/// the Resume toast. `None` when there is nothing to show.
pub fn layer<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let mut layers: Vec<Element<'a, Message>> = Vec::new();
    if let Some(item) = state.float_shown() {
        let end = state.settings.player.corner == Corner::End;
        let x = fp::corner_x(end);
        let right = x == iced::alignment::Horizontal::Right;
        // a drag moves it with the pointer, within the card (it snaps on release)
        let dx = state.current.drag.map_or(0.0, |d| d.dx());
        let room = (state.content_width() - fp::WIDTH - 2.0 * fp::INSET).max(0.0);
        let (left_pad, right_pad) = match right {
            true => {
                let shift = (-dx).clamp(0.0, room);
                (0.0, fp::INSET + shift)
            }
            false => {
                let shift = dx.clamp(0.0, room);
                (fp::INSET + shift, 0.0)
            }
        };
        layers.push(
            container(widget(state, item, s))
                .width(Fill)
                .height(Fill)
                .align_x(x)
                .align_bottom(Fill)
                .padding(Padding {
                    top: 0.0,
                    bottom: fp::INSET,
                    left: left_pad,
                    right: right_pad,
                })
                .into(),
        );
        if state.current.drag.is_some() {
            layers.push(
                mouse_area(Space::new().width(Fill).height(Fill))
                    .on_move(|p| Message::Current(Msg::Dragged(p)))
                    .on_release(Message::Current(Msg::Dropped))
                    .into(),
            );
        }
    }
    if let Some(t) = &state.current.toast {
        layers.push(
            container(toast::with_action(
                &t.label,
                toast::Tone::Neutral,
                lucidra_kit::tokens::radius::WINDOW,
                s.fp_resume,
                Message::Current(Msg::Resume),
            ))
            .width(Fill)
            .height(Fill)
            .center_x(Fill)
            .align_bottom(Fill)
            .padding(Padding::ZERO.bottom(fp::INSET))
            .into(),
        );
    }
    (!layers.is_empty()).then(|| stack(layers).width(Fill).height(Fill).into())
}
