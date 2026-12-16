// SPDX-License-Identifier: GPL-3.0-or-later
//! "Found on this computer" (docs/specs/media-folders.md): the user's standard Pictures, Videos
//! and Music folders offered as a checklist on the empty states, the Onboarding board's folder
//! list (`design/canvas/Onboarding.dc.html`: a bordered card, a row per folder with its checkbox,
//! folder glyph, name and `~/path`), and one click to add the ticked ones. Nothing is added or
//! scanned before that click (AGENTS rule 6). Pure: the folders were found off the UI thread.
use iced::widget::{Space, button, column, container};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_core::folders::Standard;
use lucidra_kit::empty_state::{self, EmptyState};
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{dir, focus, text};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::library::Msg;

/// The checklist's rows (the board's 58 px rows at its 14 / 12 px type; the kit's roles are a
/// step smaller, so 52).
const ROW_H: f32 = 52.0;
/// The block's width (the empty state's).
const WIDTH: f32 = 420.0;

fn lm(msg: Msg) -> Message {
    Message::Library(msg)
}

/// A standard folder's name.
pub fn name(kind: Standard, s: &'static Strings) -> &'static str {
    match kind {
        Standard::Pictures => s.f_pictures,
        Standard::Videos => s.f_videos,
        Standard::Music => s.f_music,
    }
}

/// What an empty state that offers folders says.
pub struct Offer<'a> {
    pub glyph: Icon,
    pub headline: &'a str,
    pub body: &'a str,
    /// The found folders it offers: of this kind (all kinds: `None`).
    pub kind: Option<Standard>,
    /// Its quiet second action when no folder is offered.
    pub other: Option<(&'a str, Message)>,
    /// A line under it.
    pub hint: Option<&'a str>,
}

/// An empty state that offers folders: the block (glyph, headline, body), the found folders of
/// the offer's kind as a checklist when there are any, then the one primary action — add the
/// ticked folders, or the folder dialog when none is offered or ticked — and a quiet second one
/// (the offer's `other`, or "Add another folder…" beside the checklist's primary).
pub fn empty<'a>(state: &'a State, s: &'static Strings, offer: Offer<'a>) -> Element<'a, Message> {
    let Offer {
        glyph,
        headline,
        body,
        kind,
        other,
        hint,
    } = offer;
    let lib = &state.library;
    let offered = lib.offered(kind);
    if offered.is_empty() {
        let block = empty_state::empty_state(EmptyState {
            glyph,
            headline,
            body,
            primary: Some((s.l_add_folder, lm(Msg::PickFolder))),
            secondary: other,
            keys: &[],
        });
        let block = match hint {
            Some(h) => column![block, container(text::sub(Role::META, h)).center_x(Fill)]
                .spacing(16)
                .max_width(WIDTH)
                .into(),
            None => block,
        };
        return empty_state::placed(block);
    }
    let head = empty_state::empty_state(EmptyState {
        glyph,
        headline,
        body,
        primary: None,
        secondary: None,
        keys: &[],
    });
    let ticked = offered
        .iter()
        .filter(|p| !lib.unticked.contains(*p))
        .count();
    let actions: Vec<Element<'a, Message>> = match ticked {
        0 => vec![empty_state::primary(s.l_add_folder, lm(Msg::PickFolder))],
        n => vec![
            empty_state::primary(
                if n == 1 { s.f_add_this } else { s.f_add_these },
                lm(Msg::AddFound(kind)),
            ),
            empty_state::quiet(s.f_add_other, lm(Msg::PickFolder)),
        ],
    };
    let mut block = column![
        head,
        Space::new().height(20),
        checklist(state, s, kind),
        Space::new().height(20),
        dir::row(actions).spacing(10).align_y(Center),
        Space::new().height(16),
        note(s),
    ]
    .align_x(Center)
    .width(Fill)
    .max_width(WIDTH);
    if let Some(h) = hint {
        block = block.push(Space::new().height(8));
        block = block.push(container(text::sub(Role::META, h)).center_x(Fill));
    }
    empty_state::placed(block)
}

/// The board's lock line: nothing leaves the computer.
fn note<'a>(s: &'static Strings) -> Element<'a, Message> {
    dir::row([
        icon::icon(Icon::Lock, 13.0).color(c().text_sub).into(),
        text::sub(Role::NOTE, s.f_note).into(),
    ])
    .spacing(8)
    .align_y(Center)
    .into()
}

/// The found folders of `kind` as rows in a bordered card.
fn checklist<'a>(
    state: &'a State,
    s: &'static Strings,
    kind: Option<Standard>,
) -> Element<'a, Message> {
    let lib = &state.library;
    let offered = lib.offered(kind);
    let mut rows = column![].width(Fill);
    let mut first = true;
    for f in lib.found.iter().filter(|f| offered.contains(&f.path)) {
        if !first {
            rows = rows.push(
                container(Space::new().width(Fill).height(1))
                    .style(|_| container::Style::default().background(c().divider)),
            );
        }
        first = false;
        let on = !lib.unticked.contains(&f.path);
        rows = rows.push(row(name(f.kind, s), &f.shown, on, f.path.clone()));
    }
    container(rows)
        .width(Fill)
        .clip(true)
        .style(|_| container::Style {
            border: Border::default()
                .rounded(12)
                .width(1)
                .color(lucidra_kit::themes::edge()),
            ..container::Style::default()
        })
        .into()
}

/// One folder: its checkbox, the folder glyph, its name over its path; a press ticks it.
fn row<'a>(
    name: &'static str,
    shown: &'a str,
    on: bool,
    path: std::path::PathBuf,
) -> Element<'a, Message> {
    let line = |role: Role, t: String, colour: iced::Color| {
        container(
            text::own(role, t)
                .color(colour)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .align_x(dir::start())
        .clip(true)
    };
    let words = column![
        line(Role::ROW_TITLE, name.to_string(), c().text),
        // (a path reads left to right in Arabic too: a LEFT-TO-RIGHT MARK first, else `~/Music`
        // came out as `Music/~`)
        line(Role::META, format!("\u{2066}{shown}\u{2069}"), c().text_sub),
    ]
    .spacing(2)
    .width(Fill);
    let content = dir::row([
        checkbox(on),
        icon::icon(Icon::Folder, 18.0).color(c().accent).into(),
        words.into(),
    ])
    .spacing(12)
    .align_y(Center)
    .padding(Padding::from([0.0, 14.0]));
    let b = button(container(content).center_y(Fill))
        .width(Fill)
        .height(ROW_H)
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: hot.then(|| c().hover.into()),
                text_color: c().text,
                ..button::Style::default()
            }
        });
    focus::press(b, 0.0, Some(lm(Msg::FoundToggle(path)))).into()
}

/// The board's 18 px checkbox: the accent with a check when ticked, an outline when not.
fn checkbox<'a>(on: bool) -> Element<'a, Message> {
    // (a tick pops in from 0.75 and an untick lets go from 1.25: `Follow`, no state in the app)
    lucidra_kit::anim::Follow::new(tick_box(on), f32::from(u8::from(on)), iced::Vector::ZERO)
        .scaling(0.25)
        .into()
}

/// The checkbox at rest, still: the Music filters' checklists use it (owner 2026-12-15: nothing
/// pops or bounces).
pub(super) fn tick_box<'a>(on: bool) -> Element<'a, Message> {
    let inner: Element<'a, Message> = match on {
        true => icon::icon(Icon::Check, 13.0)
            .color(lucidra_kit::themes::on(c().accent))
            .into(),
        false => Space::new().into(),
    };
    container(inner)
        .center(18)
        .style(move |_| container::Style {
            background: on.then(|| c().accent.into()),
            border: Border::default()
                .rounded(4)
                .width(if on { 0.0 } else { 1.5 })
                .color(c().text_muted),
            ..container::Style::default()
        })
        .into()
}
