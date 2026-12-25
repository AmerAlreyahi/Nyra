// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's Up next list for films and its "Up next" card (docs/specs/next-video.md AC-NV-2,
//! AC-NV-4; owner, 2026-12-15, option A): each film a row with its 16:9 frame (the library's
//! video thumbnail), one line of title and `2:04:28 · 1080p` under it; the playing film
//! highlighted, its watched share drawn along the frame's foot; a click plays it. The card at the
//! end of a film shows the next film's frame the same way. Pure: a function of `State`. Nothing
//! here moves: the card fades in and out with the `next` fader, a row has no hover motion.
use iced::widget::{Space, column, container, mouse_area, stack};
use iced::{Border, Center, Element, Fill, Length, Padding, mouse};
use lucidra_kit::icon::Icon;
use lucidra_kit::scale::{half, len};
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;
use lucidra_kit::{button, chrome, dir, text};
use lucidra_library::ident::Id;

use crate::app::links::LinkMsg;
use crate::app::{Message, State};
use crate::i18n::{self, Strings};
use crate::library::Thumb;
use crate::video::playlist::{Entry, quality, title_of};
use crate::video::{Msg, NEXT_AFTER};

/// A row's frame (16:9) and the card's.
const FRAME: (f32, f32) = (112.0, 63.0);
const CARD_FRAME: (f32, f32) = (128.0, 72.0);
/// The card's width (the Up next card of the canvas, bottom end).
const CARD_W: f32 = 340.0;
/// Films round the playing one whose frames are asked for (a folder of hundreds does not decode
/// them all).
// ponytail: the frames round the playing film only; ask by the list's scroll offset
// (`scroll.on_scroll`) when folders of hundreds need the rest.
pub const NEAR: usize = 8;

fn vm(m: Msg) -> Message {
    Message::Video(m)
}

/// The frame of a film 16:9: its library thumbnail (cropped to fill) or the film glyph, with
/// the watched share (0..1) along its foot.
fn frame<'a>(
    state: &State,
    id: Option<&Id>,
    (w, h): (f32, f32),
    watched: f32,
) -> Element<'a, Message> {
    let (w, h) = (len(w), len(h));
    let radius = half(6.0);
    let picture: Element<'a, Message> = match id.and_then(|id| state.library.thumbs.peek(id)) {
        Some(Thumb::Picture { handle, .. }) => lucidra_kit::fade::picture(handle.clone())
            .width(w)
            .height(h)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(radius)
            .into(),
        _ => container(lucidra_kit::icon::icon(Icon::Film, 22.0).color(c().text_muted))
            .center(Length::Fill)
            .into(),
    };
    let base = container(picture)
        .width(w)
        .height(h)
        .clip(true)
        .style(move |_| {
            container::Style::default()
                .background(c().track)
                .border(Border::default().rounded(radius))
        });
    let watched = watched.clamp(0.0, 1.0);
    if watched <= 0.0 {
        return base.into();
    }
    let gone = ((watched * 1000.0).round() as u16).clamp(1, 1000);
    let line = dir::row(vec![
        container(Space::new().height(3))
            .width(Length::FillPortion(gone))
            .style(|_| container::Style::default().background(c().accent))
            .into(),
        Space::new().width(Length::FillPortion(1000 - gone)).into(),
    ])
    .width(Fill);
    stack![base, container(line).width(w).height(h).align_bottom(h)]
        .width(w)
        .height(h)
        .into()
}

/// The length and quality line: `2:04:28 · 1080p`, whichever of the two is known.
fn meta(length: Option<f64>, height: u32) -> String {
    let length = length
        .filter(|d| *d > 0.0)
        .map(|d| lucidra_kit::scrubber::timecode(d as f32, d as f32));
    match (length, quality(height)) {
        (Some(l), Some(q)) => format!("{l} · {q}"),
        (Some(l), None) => l,
        (None, Some(q)) => q,
        (None, None) => String::new(),
    }
}

/// The share of `entry` watched: the playing film's position, or where the resume list left it.
fn watched(state: &State, entry: &Entry, current: bool) -> f32 {
    let v = &state.video;
    match (current, v.duration) {
        (true, Some(d)) if d > 0.0 => (v.position / d) as f32,
        (true, _) => 0.0,
        (false, _) => match (
            state
                .settings
                .video
                .resume_at(&crate::video::key(&entry.path)),
            entry.length,
        ) {
            (Some(at), Some(d)) if d > 0.0 => (at / d) as f32,
            _ => 0.0,
        },
    }
}

/// The picture's height now (the playing film's: what mpv decodes), else the library's.
fn height_of(state: &State, entry: &Entry, current: bool) -> u32 {
    match (current, state.video.frames.as_ref().map(|f| f.video())) {
        (true, Some((_, h))) if h > 0 => h,
        _ => entry.height,
    }
}

/// One row: frame, title (one line), meta; the playing one on `accent_soft`.
fn row<'a>(
    state: &State,
    entry: &Entry,
    current: bool,
    on: Option<Message>,
) -> Element<'a, Message> {
    let v = &state.video;
    let length = match current {
        true => v.duration.or(entry.length),
        false => entry.length,
    };
    let title = title_of(&entry.path);
    let words = column![
        text::text(Role::ROW_TITLE, title)
            .color(c().text)
            .wrapping(iced::widget::text::Wrapping::None),
        text::own(Role::META, meta(length, height_of(state, entry, current))).color(c().text_sub),
    ]
    .spacing(2)
    .width(Fill)
    .align_x(dir::start());
    let body = dir::row(vec![
        frame(
            state,
            Some(&entry.id),
            FRAME,
            watched(state, entry, current),
        ),
        container(words).width(Fill).clip(true).into(),
    ])
    .spacing(10)
    .align_y(Center);
    let row = container(body)
        .padding([6.0, 8.0])
        .width(Fill)
        .style(move |_| match current {
            true => container::Style::default()
                .background(c().accent_soft)
                .border(Border::default().rounded(8.0)),
            false => container::Style::default(),
        });
    match on {
        Some(m) => mouse_area(row)
            .on_press(m)
            .interaction(mouse::Interaction::Pointer)
            .into(),
        None => row.into(),
    }
}

/// The Up next tab for a film: its folder's films, the playing one highlighted. A film the
/// library does not hold is the one row.
pub fn up_next<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let v = &state.video;
    let rows: Vec<Element<'a, Message>> = match v.list.is_empty() {
        true => {
            let alone = Entry {
                path: v.path.clone().unwrap_or_default(),
                id: [0; 32],
                length: v.duration,
                height: 0,
            };
            vec![row(state, &alone, true, None)]
        }
        false => v
            .list
            .entries
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let current = v.list.at == Some(i);
                row(state, e, current, (!current).then(|| vm(Msg::PlayAt(i))))
            })
            .collect(),
    };
    let list = lucidra_kit::scroll::scroll(
        column(rows)
            .spacing(2)
            .padding(Padding::from(8.0))
            .width(Fill),
    )
    .height(Fill);
    // (playlist files: AC-PF-10)
    let file = |words, m| {
        lucidra_kit::option_list::floating_item(words, false, None, false, false, Message::Link(m))
    };
    let files = column![
        lucidra_kit::option_list::floating_separator(),
        file(s.p_open_list, LinkMsg::PickList),
        file(s.p_save_list, LinkMsg::SaveList),
    ];
    column![list, container(files).padding(8)].into()
}

/// The card at the end of a film, bottom end above the bar (AC-NV-2): the next film's frame and
/// title, how long to go, Play now, Cancel. `None` when it is not up.
pub fn next_card<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    let v = &state.video;
    let since = v.next_card?;
    let entry = v.list.next()?;
    let left = NEXT_AFTER
        .saturating_sub(state.now.saturating_duration_since(since))
        .as_secs_f32()
        .ceil() as u32;
    // (built inside the dark scope: the card's colours are the chrome's in every theme)
    let card = lucidra_kit::media::chrome_dark(move || {
        let words = column![
            text::text(Role::SECTION, s.up_next).color(c().text_sub),
            text::own(Role::ROW_TITLE, title_of(&entry.path))
                .color(c().text)
                .wrapping(iced::widget::text::Wrapping::None),
            text::own(Role::META, i18n::fmt(s.nv_playing_in, &[&left])).color(c().text_sub),
        ]
        .spacing(2)
        .width(Fill)
        .align_x(dir::start());
        let top = dir::row(vec![
            frame(state, Some(&entry.id), CARD_FRAME, 0.0),
            container(words).width(Fill).clip(true).into(),
        ])
        .spacing(12)
        .align_y(Center);
        let buttons = dir::row(vec![
            Space::new().width(Fill).into(),
            button::button(
                button::label(s.nv_cancel),
                button::Kind::Quiet,
                Some(vm(Msg::CancelNext)),
            ),
            button::regular(s.nv_play_now, true, Some(vm(Msg::Step(true)))),
        ])
        .spacing(8)
        .align_y(Center);
        chrome::surface(
            container(column![top, buttons].spacing(12))
                .padding(14)
                .width(len(CARD_W)),
        )
    });
    Some(card)
}
