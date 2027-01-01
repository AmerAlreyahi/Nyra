// SPDX-License-Identifier: GPL-3.0-or-later
//! The Undo toast (`docs/research/2026-12-17-undo-stack-mock-v3.png`, stack variant 1 of
//! `…-undo-stack-behind.png`): one stacked glass toast at the action bar's place, two lighter
//! plates peeking above it; ˄ opens the newest five as separate floating toasts, each with its
//! thumbnail, its name and its own Undo. Glass, no outer border (owner 2026-12-17).
use iced::widget::{Space, column, container, mouse_area, opaque};
use iced::{Center, Element, Fill, Padding, Vector};
use lucidra_kit::fade::Shift;
use lucidra_kit::glass_words::{self as gw, Tone};
use lucidra_kit::icon::{Icon, icon};
use lucidra_kit::text::text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::{Role, chrome, space};
use lucidra_kit::{chrome as glass, dir, media, toast};

use super::{Entry, LIST, Msg};
use crate::app::{Message, State};
use crate::fades::{self, Fades};
use crate::i18n::{self, Strings};
use crate::library::Thumb;

/// How far the toast stands from the window's bottom edge (the action bar's 20 px), and above the
/// Viewer's toolbar when the Viewer is shown.
const BOTTOM: f32 = 20.0;
const OVER_VIEWER: f32 = chrome::HEIGHT + 16.0;
/// The thumbnail in a toast.
const THUMB: f32 = 24.0;
/// Between two toasts of the open list.
const GAP: f32 = 8.0;
/// How far one toast of the list stands from the next: the way it slides out of the stack.
const STEP: f32 = chrome::HEIGHT + GAP;
/// The toasts of the list are solid after this share of the way out (1 / 5).
const FADE: f32 = 5.0;

fn um(m: Msg) -> Message {
    Message::Undo(m)
}

/// The layer over the window: the Undo toast and a failure's line, empty at rest.
pub fn layer<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let failed = state.trash_failed.as_ref().map(|(_, line)| {
        toast::toast(
            line.as_str(),
            toast::Tone::Error,
            lucidra_kit::tokens::radius::CARD,
        )
    });
    let stack = state.undo.live().then(|| stack(state, s));
    if failed.is_none() && stack.is_none() {
        return Space::new().into();
    }
    let lift = BOTTOM + if state.viewer.shown { OVER_VIEWER } else { 0.0 };
    let mut col = column![].spacing(8).align_x(Center);
    if let Some(f) = failed {
        col = col.push(f);
    }
    if let Some(st) = stack {
        col = col.push(st);
    }
    container(col)
        .width(Fill)
        .height(Fill)
        .center_x(Fill)
        .align_bottom(Fill)
        .padding(Padding::ZERO.bottom(lift))
        .into()
}

/// The toast: the open list (when open) above the stacked pill. Folding and unfolding, each
/// toast of the list slides between its place and the back of the pill, the nearer ones over the
/// farther, like a hand of cards; the two plates behind the pill stand for them and go as they come
/// (owner 2027-01-01: "unfold and fold the stack have no motions").
fn stack<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let undo = &state.undo;
    let n = undo.len();
    let unfolded = Fades::alpha(&state.fades.undo, undo.open);
    let content: Element<'a, Message> = match n {
        1 => item(state, &undo.newest(1)[0], s),
        _ if unfolded <= 0.0 => stacked(n, undo.open, 0.0, s),
        _ => {
            let list = undo.newest(LIST);
            // (a toast may be wider than the pill that hides it: it comes in during the first
            // part of the way, solid from there on, so no name shows through another)
            let shown = (unfolded * FADE).min(1.0);
            let mut col = column![].spacing(GAP).align_x(Center);
            for (i, e) in list.iter().enumerate() {
                let way = (list.len() - i) as f32 * STEP * (1.0 - unfolded);
                let toast = fades::layer(shown, Shift::by(Vector::new(0.0, way)), || {
                    glass::above(item(state, e, s))
                });
                col = col.push(toast.unwrap_or_else(|| Space::new().into()));
            }
            col.push(glass::above(stacked(n, undo.open, shown, s)))
                .into()
        }
    };
    // (the pointer over the toast stops its clock; the toast takes the pointer, not the page)
    opaque(
        mouse_area(content)
            .on_enter(um(Msg::Hover(true)))
            .on_exit(um(Msg::Hover(false))),
    )
}

/// "N moved to Trash ˄ Undo all ✕" with two lighter plates above it, which go as the list comes
/// (`listed`, 0 to 1).
fn stacked<'a>(n: usize, open: bool, listed: f32, s: &'static Strings) -> Element<'a, Message> {
    let words = i18n::fmt(s.un_moved, &[&crate::view::library::group(n as u64)]);
    let width = toast::size_with_actions(&words, &[s.un_all]).width + 96.0;
    let chevron = lucidra_kit::focus::press(
        iced::widget::button(
            container(
                icon(
                    if open {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronUp
                    },
                    13.0,
                )
                .color(c().text_sub),
            )
            .center(28.0),
        )
        .padding(0.0)
        .style(|_, _| iced::widget::button::Style::default()),
        14.0,
        Some(um(Msg::Toggle)),
    );
    let row = dir::row([
        dot(),
        text(Role::CONTROL, words).color(c().text).into(),
        chevron.into(),
        gw::word(s.un_all, Tone::Strong, um(Msg::All)),
        glass::divider(),
        gw::close_bare(um(Msg::Close)),
    ])
    .spacing(space::GAP)
    .align_y(Center);
    // (over the library's own pictures: solid where there is no glass, or they show through)
    let pill = glass::card(container(row).padding([4.0, 14.0]), f32::INFINITY);
    let plates = |k: f32| {
        column![
            behind(width - 48.0, 0.5 * k),
            behind(width - 24.0, 0.75 * k)
        ]
        .align_x(Center)
    };
    match listed {
        // (the list is open: the plates would only crowd it)
        u if u >= 1.0 => pill,
        u if u <= 0.0 => plates(1.0).push(pill).into(),
        // (on the way, over the gap above the pill: the list keeps its places)
        u => iced::widget::stack![
            pill,
            lucidra_kit::fade::drawn(
                1.0,
                Shift::by(Vector::new(0.0, -2.0 * PLATE)),
                container(plates(1.0 - u)).center_x(Fill).into(),
            ),
        ]
        .into(),
    }
}

/// How much of a plate shows above the one in front of it.
const PLATE: f32 = 6.0;

/// A toast of the stack behind the front one: its top edge, fainter the further back.
fn behind<'a>(w: f32, alpha: f32) -> Element<'a, Message> {
    lucidra_kit::fade::drawn(alpha, Shift::NONE, glass::peek(w, PLATE))
}

/// One file's toast: thumbnail, "name moved to Trash", its Undo (and ✕ when it is the only one).
fn item<'a>(state: &'a State, e: &'a Entry, s: &'static Strings) -> Element<'a, Message> {
    let words = i18n::fmt(s.un_moved, &[&e.name]);
    let mut parts: Vec<Element<'a, Message>> = vec![
        thumb(state, e),
        text(Role::CONTROL, words)
            .color(c().text)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
        gw::word(s.v_undo, Tone::Strong, um(Msg::One(e.path.clone()))),
    ];
    if state.undo.len() == 1 {
        parts.push(glass::divider());
        parts.push(gw::close_bare(um(Msg::Close)));
    }
    glass::card(
        container(dir::row(parts).spacing(space::GAP).align_y(Center)).padding([4.0, 14.0]),
        f32::INFINITY,
    )
}

/// The picture of a trashed file while it is still in memory, else a plain dot.
fn thumb<'a>(state: &'a State, e: &Entry) -> Element<'a, Message> {
    match e.asset.and_then(|id| match state.library.thumbs.peek(&id) {
        Some(Thumb::Picture { handle, .. }) => Some(handle.clone()),
        _ => None,
    }) {
        Some(handle) => media::clip(
            lucidra_kit::fade::picture(handle)
                .width(THUMB)
                .height(THUMB)
                .border_radius(6.0)
                .content_fit(iced::ContentFit::Cover),
        ),
        None => dot(),
    }
}

/// The toast's dot (the accent, as the board's).
fn dot<'a>() -> Element<'a, Message> {
    container(Space::new().width(8).height(8))
        .style(|_| container::Style {
            background: Some(c().accent.into()),
            border: iced::Border::default().rounded(4.0),
            ..container::Style::default()
        })
        .into()
}
