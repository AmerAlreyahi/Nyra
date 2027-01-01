// SPDX-License-Identifier: GPL-3.0-or-later
//! Recording a live link, as seen (docs/specs/record-live.md; owner's approved design, 2027-01-01): the button in
//! the bar, how long and how big beside the volume, and the small pill that stays while the controls are away.
use iced::widget::{Space, button as raw, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::scrubber::timecode;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, player as p, radius};
use lucidra_kit::{chrome, dir, focus, media, text, tooltip};

use super::library::bytes;
use super::video::{TOP_ROOM, note_on_screen};
use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::video::{Msg, Rec, Video};

/// The dot before a time, and the signs in the button.
const DOT: f32 = 8.0;
const RING: f32 = 20.0;
const RING_DOT: f32 = 10.0;
const SQUARE: f32 = 14.0;
const CHIP_H: f32 = 30.0;

/// Record, or stop; nothing for a film that is no live link.
pub(super) fn button<'a>(v: &Video, s: &'static Strings) -> Option<Element<'a, Message>> {
    if !v.recordable() {
        return None;
    }
    let on = v.rec.now().is_some();
    let sign: Element<'a, Message> = match on {
        true => blob(SQUARE, 3.0),
        false => container(blob(RING_DOT, RING_DOT / 2.0))
            .center(RING)
            .style(|_| {
                let edge = Border::default().rounded(RING / 2.0);
                container::Style::default().border(edge.width(1.8).color(c().text))
            })
            .into(),
    };
    let corner = match on {
        true => radius::CONTROL,
        false => p::BUTTON / 2.0,
    };
    let face = raw(container(sign).center(Fill))
        .width(p::BUTTON)
        .height(p::BUTTON)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, raw::Status::Hovered | raw::Status::Pressed);
            let ground = match (on, hot) {
                (true, hot) => Some(ground(if hot { 1.5 } else { 1.0 })),
                (false, true) => Some(c().hover),
                _ => None,
            };
            raw::Style {
                background: ground.map(Into::into),
                border: Border::default().rounded(corner),
                ..raw::Style::default()
            }
        });
    let press = focus::press(face, corner, Some(Message::Video(Msg::Rec(Rec::Toggle))));
    let words = match on {
        true => s.rl_stop,
        false => s.rl_record,
    };
    Some(tooltip::hint(
        press,
        words,
        tooltip::Why::Keys("Ctrl+R"),
        iced::widget::tooltip::Position::Top,
    ))
}

/// "● 0:12:40  310 MB" while it records.
pub(super) fn chip<'a>(v: &Video, s: &'static Strings) -> Option<Element<'a, Message>> {
    let t = v.rec.now()?;
    let mut items = vec![time(v)];
    if !v.narrow() && t.bytes > 0 {
        let big = text::own(Role::META, bytes(t.bytes, s)).color(c().text_sub);
        items.push(big.into());
    }
    let row = dir::row(items).spacing(10).align_y(Center);
    let chip = container(row)
        .height(CHIP_H)
        .align_y(Center)
        .padding([0.0, 12.0])
        .style(|_| {
            container::Style::default()
                .background(ground(1.0))
                .border(Border::default().rounded(radius::FULL))
        });
    // (off the volume before it, which is not its own)
    Some(container(chip).padding([0.0, 6.0]).into())
}

/// The dot and the time on a small glass pill: a recording is never forgotten while the controls are away.
pub(super) fn pill<'a>(state: &State, alpha: f32) -> Element<'a, Message> {
    let v = &state.video;
    // (one label at a time up there)
    let taken = note_on_screen(state) || v.saved.is_some() || v.marks.note.is_some();
    if v.rec.now().is_none() || taken || alpha <= 0.0 {
        return Space::new().into();
    }
    crate::fades::faded(alpha, || {
        media::chrome_dark(|| {
            container(chrome::text_bar(time(v)))
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .align_top(Fill)
                .padding(Padding::ZERO.top(TOP_ROOM))
                .into()
        })
    })
}

/// How long it is: "41 min", and "12 s" under a minute.
pub(super) fn lasted(secs: u32, s: &Strings) -> String {
    match super::films::length(secs.saturating_mul(1000), s).filter(|_| secs >= 60) {
        Some(words) => words,
        None => i18n::fmt(s.cv_seconds, &[&secs]),
    }
}

fn time<'a>(v: &Video) -> Element<'a, Message> {
    let secs = v.recorded_secs() as f32;
    let words = text::own(Role::TIMECODE, timecode(secs, secs)).color(c().text);
    let _ltr = dir::scope(false);
    dir::row(vec![blob(DOT, DOT / 2.0), words.into()])
        .spacing(8)
        .align_y(Center)
        .into()
}

fn blob<'a>(edge: f32, corner: f32) -> Element<'a, Message> {
    container(Space::new().width(edge).height(edge))
        .style(move |_| {
            container::Style::default()
                .background(red(1.0))
                .border(Border::default().rounded(corner))
        })
        .into()
}

fn ground(more: f32) -> iced::Color {
    red(p::RECORD_GROUND_A * more)
}

fn red(alpha: f32) -> iced::Color {
    lucidra_kit::fade::apply(p::RECORD).scale_alpha(alpha)
}
