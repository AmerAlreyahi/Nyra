// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio view of the Player (`docs/design/components/now_playing.md`): the stage card (cover
//! art, title, artist · album, the scrubber, the transport, volume and favourite) and the queue
//! card (Up next, its rows, the total). Two floating cards on the window's pane; it follows the
//! theme (a library-like screen, not media chrome) and nothing auto-hides.
//!
//! RTL: the cards and the rows mirror (queue on the left, the current row's bar at the right);
//! the progress and the transport keep their left-to-right order (spec §6.2). Titles keep their
//! own direction (an English title in an Arabic list is shaped left to right) and line up with
//! the row's start.
use iced::widget::{Space, column, container, image, stack};
use iced::{Border, Center, Color, Element, Fill, Padding};

use super::floating_toolbar::{self as ft, Action};
use super::icon::{self, Icon};
use super::scale::{half, len};
use super::scrubber::{Scrubber, timecode};
use super::themes::c;
use super::tokens::{Role, player as p, radius, size, widget_e};
use super::{dir, divider, media, scroll, slider, text};

/// Repeat: off, the whole queue, one track (`repeat-1`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// The words on the view, in the app's language.
#[derive(Debug, Clone, Copy)]
pub struct Words {
    pub shuffle: &'static str,
    pub previous: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub next: &'static str,
    pub repeat: &'static str,
    pub mute: &'static str,
    pub favourite: &'static str,
    pub up_next: &'static str,
    pub more: &'static str,
    pub queue: &'static str,
    /// The queue card's footer button.
    pub clear: &'static str,
}

impl Words {
    pub const EN: Words = Words {
        shuffle: "Shuffle",
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
        repeat: "Repeat",
        mute: "Mute",
        favourite: "Favourite",
        up_next: "Up next",
        more: "More",
        queue: "Queue",
        clear: "Clear queue",
    };
}

/// What a control sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Shuffle,
    Previous,
    PlayPause,
    Next,
    Repeat,
    Mute,
    Favourite,
    /// The volume slider's new value.
    Volume(u8),
    Queue,
    More,
    /// A queue row (its index).
    Row(usize),
    /// A queue row's right-click menu (its index; where, in whole window px; opened by a key).
    RowMenu(usize, [i32; 2], bool),
    /// The docked bar's "Open now playing".
    Open,
    /// The queue list scrolled to this offset (px from its top).
    Scrolled(u32),
    /// The queue card's "Clear queue".
    Clear,
}

/// The stage card's state.
pub struct Stage<'a, M> {
    pub art: Option<image::Handle>,
    /// The art's side (`ART` 360; `ART_WIDE` 480 on a wide window).
    pub art_px: f32,
    pub title: &'a str,
    pub artist: &'a str,
    pub album: &'a str,
    /// The release year (the byline's end), when the tags know it.
    pub year: Option<&'a str>,
    /// The progress: the waveform (`waveform::Waveform::view`) or the scrubber's stacked form.
    pub progress: Element<'a, M>,
    /// The format line under the transport (`FLAC 24-bit · 96 kHz · ● Gapless · …`); empty: none.
    pub details: Vec<super::waveform::Detail>,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub favourite: bool,
    pub volume: u8,
    /// Previous exists (at the queue's start with repeat off it dims).
    pub previous: bool,
    pub words: Words,
}

/// The art `px` square (or a `track` square with a `disc` glyph), rounded `corner`s, a 1 px rim.
pub fn art<'a, M: 'a>(handle: Option<image::Handle>, px: f32, corner: f32) -> Element<'a, M> {
    let px = len(px);
    let face: Element<'a, M> = match handle {
        Some(h) => image(h)
            .opacity(super::fade::alpha())
            .width(px)
            .height(px)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(half(corner))
            .into(),
        None => {
            container(icon::icon(Icon::Disc, (px * 0.3).clamp(16.0, 48.0)).color(c().text_muted))
                .center(px)
                .style(move |_| {
                    container::Style::default()
                        .background(c().track)
                        .border(Border::default().rounded(half(corner)))
                })
                .into()
        }
    };
    let rim = container(Space::new().width(px).height(px)).style(move |_| container::Style {
        border: Border {
            color: c().rim,
            width: len(1.0),
            radius: half(corner).into(),
        },
        ..container::Style::default()
    });
    stack![face, rim].into()
}

/// The stage card's content: art, title, byline, progress, transport, then favourite and
/// volume, centred in the card.
pub fn stage<'a, M: Clone + 'a>(s: Stage<'a, M>, on: impl Fn(Press) -> M + 'a) -> Element<'a, M> {
    let on = std::rc::Rc::new(on);
    let w = s.words;
    let width = len(p::PROGRESS_MAX);
    let title = text::own(Role::PREVIEW_MAX_TITLE, s.title.to_string());
    // `Artist · Album · Year` (canvas NowPlaying.dc.html): the album in `accent`, the dots and
    // the year quiet
    let byline = {
        let part = |t: &'a str, colour: Color| text::own(Role::ROW_TITLE, t).color(colour);
        let dot = || part("·", c().text_muted).into();
        let mut parts: Vec<Element<'a, M>> = vec![
            part(s.artist, c().text_sub).into(),
            dot(),
            part(s.album, c().accent).into(),
        ];
        if let Some(year) = s.year {
            parts.push(dot());
            parts.push(part(year, c().text_muted).into());
        }
        dir::row(parts).spacing(len(5.0)).align_y(Center)
    };
    let transport = {
        // tape direction: never mirrored (spec §6.2)
        let _ltr = dir::scope(false);
        let glyph = if s.playing { Icon::Pause } else { Icon::Play };
        let repeat = match s.repeat {
            Repeat::One => Icon::Repeat1,
            _ => Icon::Repeat,
        };
        let a = |icon, label, keys, press| Action::new(icon, label, keys, Some(on(press)));
        let play = super::tooltip::hint_for(
            glyph,
            media::primary_button(glyph, Some(on(Press::PlayPause))),
            if s.playing { w.pause } else { w.play },
            super::tooltip::Why::Keys("Space"),
            iced::widget::tooltip::Position::Top,
        );
        let previous = Action::new(
            Icon::SkipBack,
            w.previous,
            "Shift+N",
            s.previous.then(|| on(Press::Previous)),
        );
        dir::row(vec![
            ft::action(a(Icon::Shuffle, w.shuffle, "Alt+S", Press::Shuffle).on(s.shuffle)),
            ft::action(previous),
            container(play).padding([0.0, len(10.0)]).into(),
            ft::action(a(Icon::SkipForward, w.next, "N", Press::Next)),
            ft::action(a(repeat, w.repeat, "Alt+R", Press::Repeat).on(s.repeat != Repeat::Off)),
        ])
        .spacing(len(12.0))
        .align_y(Center)
    };
    let heart = ft::action(
        Action::new(
            Icon::Heart,
            w.favourite,
            "Ctrl+D",
            Some(on(Press::Favourite)),
        )
        .on(s.favourite),
    );
    let volume = dir::row(vec![
        ft::action(Action::new(
            match s.volume {
                0 => Icon::VolumeX,
                1..=40 => Icon::Volume1,
                _ => Icon::Volume2,
            },
            w.mute,
            "M",
            Some(on(Press::Mute)),
        )),
        slider::bare(0..=100, s.volume, len(96.0), false, {
            let on = on.clone();
            move |v| on(Press::Volume(v))
        }),
    ])
    .spacing(len(4.0))
    .align_y(Center);
    let extras = dir::row(vec![heart, Space::new().width(Fill).into(), volume.into()])
        .align_y(Center)
        .width(width);
    let body = column![
        art(s.art, s.art_px, radius::CARD),
        Space::new().height(len(28.0)),
        title,
        Space::new().height(len(4.0)),
        byline,
        Space::new().height(len(20.0)),
        container(s.progress).width(width).center_x(width),
        Space::new().height(len(6.0)),
        transport,
        Space::new().height(len(10.0)),
        extras,
        Space::new().height(len(if s.details.is_empty() {
            0.0
        } else {
            DETAILS_GAP
        })),
        super::waveform::details(s.details),
    ]
    .align_x(Center);
    container(body).center(Fill).padding(len(24.0)).into()
}

/// The stage card: a floating card tinted with the art's colour (`ART_TINT` over `widget`).
pub fn stage_card<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    tint: Option<Color>,
) -> Element<'a, M> {
    let tint = tint.map(|t| Color {
        a: p::ART_TINT,
        ..t
    });
    stack![
        super::floating_card::floating_card(Space::new().width(Fill).height(Fill))
            .width(Fill)
            .height(Fill),
        container(content.into())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: tint.map(Into::into),
                border: Border::default().rounded(half(super::tokens::settings::CARD_RADIUS)),
                ..container::Style::default()
            }),
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// A queue row: its art, title, artist and length.
pub struct Row<'a> {
    pub art: Option<image::Handle>,
    pub title: &'a str,
    pub artist: &'a str,
    pub seconds: u32,
    /// It could not be played (skipped): a `WARN` `alert` glyph in place of its number.
    pub failed: bool,
}

/// The queue card's state. Only the rows on screen are built (`rows` from index `start` of
/// `total`); the list keeps the full height, so the scroll bar and offsets are true.
pub struct Queue<'a> {
    pub rows: Vec<Row<'a>>,
    /// The index of `rows[0]` in the queue, and the queue's length.
    pub start: usize,
    pub total: usize,
    /// The playing row.
    pub current: usize,
    /// A row the keyboard is on (its focus shade).
    pub focused: Option<usize>,
    /// `Coastlines · 24 tracks · 1 h 32 min` (in the header).
    pub summary: String,
    pub words: Words,
}

/// One row (52 high): the number (the playing one: an `accent` bars glyph and the 3 × 16
/// `accent` bar at the start edge, on `accent_soft`), the art, title over artist, the length.
fn row<'a, M: Clone + 'a>(
    i: usize,
    r: Row<'a>,
    current: bool,
    focused: bool,
    on: &impl Fn(Press) -> M,
) -> Element<'a, M> {
    let lead: Element<'a, M> = match (current, r.failed) {
        // the playing row: ▶ in `accent` (canvas NowPlaying.dc.html)
        (true, _) => ft::drawn(ft::Drawn::Play, CURRENT_MARK, c().accent),
        (false, true) => icon::icon(Icon::Alert, size::ICON_SMALL)
            .color(super::fade::apply(super::tokens::fixed::WARN))
            .into(),
        (false, false) => text::own(Role::META, (i + 1).to_string())
            .font(text::mono(iced::font::Weight::Normal))
            .color(c().text_sub)
            .into(),
    };
    let lead = container(lead).center_x(len(22.0));
    let start = dir::start();
    let line = |role: Role, s: &'a str, colour: Color| {
        container(
            text::own(role, s)
                .color(colour)
                .wrapping(iced::widget::text::Wrapping::None),
        )
        .width(Fill)
        .align_x(start)
        .clip(true)
    };
    let words = column![
        line(
            Role::ROW_TITLE,
            r.title,
            if current { c().accent } else { c().text }
        ),
        line(Role::META, r.artist, c().text_sub),
    ]
    .spacing(len(2.0))
    .width(Fill);
    let length = {
        let _ltr = dir::scope(false);
        text::own(Role::META, timecode(r.seconds as f32, r.seconds as f32))
            .font(text::mono(iced::font::Weight::Normal))
            .color(c().text_sub)
    };
    let bar: Element<'a, M> = match current {
        true => container(
            Space::new()
                .width(len(widget_e::CURRENT_BAR_W))
                .height(len(widget_e::CURRENT_BAR_H)),
        )
        .style(|_| {
            container::Style::default()
                .background(c().accent)
                .border(Border::default().rounded(half(2.0)))
        })
        .into(),
        false => Space::new().width(len(widget_e::CURRENT_BAR_W)).into(),
    };
    let content = dir::row(vec![
        bar,
        lead.into(),
        art(r.art, p::QUEUE_ART, radius::MENU_ITEM),
        words.into(),
        length.into(),
    ])
    .spacing(len(10.0))
    .align_y(Center)
    .padding(dir::pad(Padding {
        left: 0.0,
        right: len(12.0),
        top: 0.0,
        bottom: 0.0,
    }));
    let press = on(Press::Row(i));
    let corner = half(radius::TRACK);
    let b = iced::widget::button(container(content).center_y(Fill))
        .width(Fill)
        .height(len(p::QUEUE_ROW))
        .padding(0)
        .style(move |_, status| {
            let hot = matches!(
                status,
                iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed
            );
            let fill = match () {
                _ if current => Some(c().accent_soft),
                _ if focused => Some(c().accent_soft),
                _ if hot => Some(c().hover),
                _ => None,
            };
            iced::widget::button::Style {
                background: fill.map(Into::into),
                text_color: c().text,
                border: Border::default().rounded(corner),
                ..iced::widget::button::Style::default()
            }
        });
    super::focus::press(b, corner, Some(press)).into()
}

/// The queue card's content: `Up next` with `⋯`, the rows (scrolling), the total.
/// Between the volume row and the format line.
const DETAILS_GAP: f32 = 14.0;

/// The playing row's ▶ (the canvas' 11 px mark).
const CURRENT_MARK: f32 = 11.0;

/// The room between two queue rows.
pub const ROW_GAP: f32 = 2.0;

/// Which queue rows a list scrolled to `offset` px shows in `height` px (with a few rows to
/// spare either side): `(start, count)`.
pub fn visible_rows(offset: f32, height: f32, total: usize) -> (usize, usize) {
    let step = len(p::QUEUE_ROW + ROW_GAP);
    let first = ((offset.max(0.0) / step) as usize)
        .saturating_sub(4)
        .min(total);
    let count = ((height.max(0.0) / step).ceil() as usize + 8).min(total - first);
    (first, count)
}

/// What the last change to the list did to its rows (`LIST`, AC-ML-5): the rows glide from
/// where they were to where they are, and a removed one leaves as a drawn copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    #[default]
    None,
    /// The item at `from` now sits at `to`.
    Moved { from: usize, to: usize },
    /// The item at `at` was taken out.
    Removed { at: usize },
}

impl Change {
    /// How many rows lower than now (negative: higher) the row now at index `j` was drawn.
    pub fn steps(self, j: usize) -> f32 {
        match self {
            Change::None => 0.0,
            Change::Moved { from, to } if j == to => from as f32 - to as f32,
            Change::Moved { from, to } if from < to && (from..to).contains(&j) => 1.0,
            Change::Moved { from, to } if to < from && (to + 1..=from).contains(&j) => -1.0,
            Change::Moved { .. } => 0.0,
            Change::Removed { at } if j >= at => 1.0,
            Change::Removed { .. } => 0.0,
        }
    }
}

/// One change of the list still settling: `k` goes 0 to 1 as its rows settle.
pub struct Step<'a> {
    pub k: f32,
    pub change: Change,
    /// A removed row, at the index it had: drawn fading out in its place, taking no press.
    pub leaving: Option<(usize, Row<'a>)>,
}

/// The list's motion at one moment: the changes still settling, the oldest first (a held key
/// makes several at once; each row is drawn from where the one before left it). Empty: at rest.
pub struct ListMotion<'a> {
    pub steps: Vec<Step<'a>>,
}

impl ListMotion<'_> {
    pub const REST: ListMotion<'static> = ListMotion { steps: Vec::new() };

    /// How many rows lower than its place (negative: higher) the row now at `j` is drawn, given
    /// the changes from the newest back to `from` (each shifts the index the older ones see).
    fn offset(&self, j: usize, from: usize) -> f32 {
        let (mut at, mut rows) = (j as isize, 0.0);
        for s in self.steps[from..].iter().rev() {
            let by = s.change.steps(at.max(0) as usize);
            rows += by * (1.0 - s.k);
            at += by as isize;
        }
        rows
    }
}

pub fn queue<'a, M: Clone + 'a>(q: Queue<'a>, on: impl Fn(Press) -> M + 'a) -> Element<'a, M> {
    queue_moving(q, ListMotion::REST, on)
}

/// [`queue`] with its rows gliding after a change. Every row is wrapped the same way moving or
/// at rest and the removed row's slot is always a layer, so the tree never changes shape.
pub fn queue_moving<'a, M: Clone + 'a>(
    q: Queue<'a>,
    list: ListMotion<'a>,
    on: impl Fn(Press) -> M + 'a,
) -> Element<'a, M> {
    let on = std::rc::Rc::new(on);
    let on_scroll = {
        let on = on.clone();
        move |y: f32| on(Press::Scrolled(y.max(0.0) as u32))
    };
    let menu = on.clone();
    let on = move |p: Press| on(p);
    let w = q.words;
    // `Up next` and `album · N tracks · M min` (canvas NowPlaying.dc.html)
    let head = dir::row(vec![
        container(text::text(Role::PAGE_TITLE, w.up_next))
            .width(Fill)
            .align_x(dir::start())
            .into(),
        text::own(Role::NOTE, q.summary)
            .color(c().text_muted)
            .wrapping(iced::widget::text::Wrapping::None)
            .into(),
    ])
    .spacing(len(12.0))
    .align_y(Center)
    .padding([0.0, len(16.0)]);
    let current = q.current;
    let focused = q.focused;
    let step = len(p::QUEUE_ROW + ROW_GAP);
    let shown = q.rows.len();
    let mut rows: Vec<Element<'a, M>> = Vec::with_capacity(shown + 2);
    if q.start > 0 {
        rows.push(
            Space::new()
                .height(step * q.start as f32 - len(ROW_GAP))
                .into(),
        );
    }
    rows.extend((q.rows.into_iter().enumerate()).map(|(k, r)| {
        let i = q.start + k;
        let menu = menu.clone();
        // (a right-click, Shift+F10 or the Menu key on a row: its menu, flow 7 §3.8)
        let row = super::context_menu::area(
            row(i, r, i == current, focused == Some(i), &on),
            true,
            move |p, key| {
                menu(Press::RowMenu(
                    i,
                    [p.x.round() as i32, p.y.round() as i32],
                    key,
                ))
            },
        );
        // (a row glides from where it was: drawn that far from its place)
        let off = list.offset(i, 0) * step;
        super::fade::drawn(
            1.0,
            super::fade::Shift::by(iced::Vector::new(0.0, off)),
            row,
        )
    }));
    let after = q.total.saturating_sub(q.start + shown);
    if after > 0 {
        rows.push(
            Space::new()
                .height(step * after as f32 - len(ROW_GAP))
                .into(),
        );
    }
    // (the removed rows' slot: always one layer over the rows, an empty space at rest; each copy
    // fades out in the place it had, moving with the changes made after it)
    let places: Vec<Option<(f32, f32)>> = (0..list.steps.len())
        .map(|n| {
            let s = &list.steps[n];
            (s.leaving.as_ref().filter(|_| s.k < 1.0)).map(|(at, _)| {
                let top = step * (*at as f32 + list.offset(*at, n + 1));
                (1.0 - s.k, top.max(0.0))
            })
        })
        .collect();
    let leaving: Vec<Element<'a, M>> = list
        .steps
        .into_iter()
        .zip(places)
        .filter_map(|(s, place)| {
            let ((left, top), (at, r)) = (place?, s.leaving?);
            Some(super::fade::fade(
                left.clamp(0.0, 1.0),
                super::fade::Shift::NONE,
                || {
                    container(row(at, r, false, false, &on))
                        .padding(Padding {
                            top,
                            left: len(8.0),
                            right: len(8.0),
                            bottom: 0.0,
                        })
                        .into()
                },
            ))
        })
        .collect();
    let gone: Element<'a, M> = match leaving.is_empty() {
        true => Space::new().into(),
        false => super::context_menu::inert(stack(leaving).width(Fill).height(Fill).into()),
    };
    let list = scroll::scroll(stack![
        container(column(rows).spacing(len(ROW_GAP))).padding([0.0, len(8.0)]),
        gone
    ])
    .on_scroll(move |v| on_scroll(v.absolute_offset().y))
    .height(Fill);
    let foot = container(super::button::button(
        super::button::label(w.clear),
        super::button::Kind::Quiet,
        Some(on(Press::Clear)),
    ))
    .width(Fill)
    .align_x(dir::start())
    .padding([len(8.0), len(12.0)]);
    column![
        container(head).height(len(52.0)).center_y(len(52.0)),
        container(divider::divider()).padding([0.0, len(16.0)]),
        Space::new().height(len(6.0)),
        list,
        container(divider::divider()).padding([0.0, len(16.0)]),
        foot,
    ]
    .width(Fill)
    .height(Fill)
    .into()
}

/// The narrow window's way to the queue (below 1100 px it is a slide-over): a round
/// `list-music` button, `on` while the queue is open.
pub fn queue_toggle<'a, M: Clone + 'a>(
    open: bool,
    words: Words,
    on: impl Fn(Press) -> M,
) -> Element<'a, M> {
    ft::action(Action::new(Icon::ListMusic, words.queue, "Q", Some(on(Press::Queue))).on(open))
}

/// The two cards on the pane, `GUTTER` apart: the stage, then (wide enough) the queue, which
/// is `QUEUE_W` wide at the end edge.
pub fn cards<'a, M: 'a>(stage: Element<'a, M>, queue: Option<Element<'a, M>>) -> Element<'a, M> {
    let gutter = len(super::tokens::settings::GUTTER);
    let mut items = vec![stage];
    if let Some(q) = queue {
        items.push(
            super::floating_card::floating_card(q)
                .width(len(p::QUEUE_W))
                .height(Fill)
                .into(),
        );
    }
    dir::row(items)
        .spacing(gutter)
        .width(Fill)
        .height(Fill)
        .into()
}

/// The words on the docked bar beyond the transport's.
#[derive(Debug, Clone, Copy)]
pub struct DockWords {
    pub volume: &'static str,
    /// The queue button (`list-music`): opens Now playing at the queue.
    pub queue: &'static str,
    pub open: &'static str,
}

impl DockWords {
    pub const EN: DockWords = DockWords {
        volume: "Volume",
        queue: "Queue",
        open: "Open now playing",
    };
}

/// The now-playing bar's state (`LibraryMusic.dc.html`, docked under a page while music plays).
pub struct Dock<'a, M> {
    pub art: Option<image::Handle>,
    pub title: &'a str,
    /// `Artist · Album`.
    pub byline: &'a str,
    /// The progress: the kit scrubber's thin form between the two timecodes.
    pub progress: Scrubber<'a, M>,
    pub position: f32,
    pub duration: f32,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    pub previous: bool,
    pub volume: u8,
    pub words: Words,
    pub dock_words: DockWords,
}

/// The docked bar: a 76 px card 12 px in from the content card's sides and bottom — art 48,
/// title over byline (200 wide), the transport with the progress under it (centred, at most 440
/// wide), then volume, queue and "Open now playing" at the end. Mirrors in RTL except the
/// transport and the progress (spec §6.2).
pub fn dock<'a, M: Clone + 'a>(d: Dock<'a, M>, on: impl Fn(Press) -> M + 'a) -> Element<'a, M> {
    let on = std::rc::Rc::new(on);
    let w = d.words;
    let a = |icon, label, keys, press: Press| Action::new(icon, label, keys, Some(on(press)));
    let start = dir::start();
    let line = |t: iced::widget::Text<'a>| {
        container(t.wrapping(iced::widget::text::Wrapping::None))
            .width(Fill)
            .align_x(start)
            .clip(true)
    };
    let words = column![
        line(text::own(Role::CARD_HEADING, d.title)),
        line(text::own(Role::NOTE, d.byline).color(c().text_sub)),
    ]
    .spacing(len(2.0))
    .width(len(p::DOCK_TEXT_W));
    let centre = {
        // tape direction and the timeline: never mirrored
        let _ltr = dir::scope(false);
        // the canvas' circular ↻ (repeat one keeps `repeat-1`: the state must show)
        let repeat = match d.repeat {
            Repeat::One => Icon::Repeat1,
            _ => Icon::RotateCw,
        };
        let play = super::tooltip::hint_for(
            if d.playing { Icon::Pause } else { Icon::Play },
            media::primary_button(
                if d.playing { Icon::Pause } else { Icon::Play },
                Some(on(Press::PlayPause)),
            ),
            if d.playing { w.pause } else { w.play },
            super::tooltip::Why::Keys("Space"),
            iced::widget::tooltip::Position::Top,
        );
        let transport = iced::widget::row![
            ft::action(a(Icon::Shuffle, w.shuffle, "Alt+S", Press::Shuffle).on(d.shuffle)),
            ft::drawn_action(
                ft::Drawn::SkipBack,
                w.previous,
                "Shift+N",
                d.previous.then(|| on(Press::Previous)),
            ),
            play,
            ft::drawn_action(ft::Drawn::SkipForward, w.next, "N", Some(on(Press::Next))),
            ft::action(a(repeat, w.repeat, "Alt+R", Press::Repeat).on(d.repeat != Repeat::Off)),
        ]
        .spacing(len(8.0))
        .align_y(Center);
        let time = |s: String| text::own(Role::META, s).color(c().text_sub);
        let progress = iced::widget::row![
            time(timecode(d.position, d.duration)),
            container(d.progress.thin()).width(Fill),
            time(timecode(d.duration, d.duration)),
        ]
        .spacing(len(10.0))
        .align_y(Center)
        .width(Fill);
        column![
            transport,
            container(progress).max_width(len(p::DOCK_PROGRESS_MAX))
        ]
        .spacing(len(4.0))
        .align_x(Center)
        .width(Fill)
    };
    let volume_glyph = match d.volume {
        0 => Icon::VolumeX,
        1..=40 => Icon::Volume1,
        _ => Icon::Volume2,
    };
    let end = dir::row(vec![
        icon::icon(volume_glyph, size::ICON)
            .color(c().text_sub)
            .into(),
        // a plain rail, no knob (canvas LibraryMusic.dc.html)
        slider::plain(0..=100, d.volume, len(p::DOCK_VOLUME_W), {
            let on = on.clone();
            move |v| on(Press::Volume(v))
        }),
        ft::drawn_action(
            ft::Drawn::Lines,
            d.dock_words.queue,
            "Q",
            Some(on(Press::Queue)),
        ),
        ft::action(a(Icon::Maximize2, d.dock_words.open, "", Press::Open)),
    ])
    .spacing(len(8.0))
    .align_y(Center);
    let bar = dir::row(vec![
        art(d.art, p::DOCK_ART, p::DOCK_ART_RADIUS),
        words.into(),
        centre.into(),
        end.into(),
    ])
    .spacing(len(p::DOCK_GAP))
    .align_y(Center)
    .padding([0.0, len(p::DOCK_PAD)]);
    container(
        container(bar)
            .center_y(len(p::DOCK_H))
            .width(Fill)
            .style(|_| {
                container::Style::default()
                    .background(c().widget)
                    .border(Border::default().rounded(half(p::DOCK_RADIUS)))
            }),
    )
    .padding(Padding {
        top: 0.0,
        right: len(p::DOCK_MARGIN),
        bottom: len(p::DOCK_MARGIN),
        left: len(p::DOCK_MARGIN),
    })
    .width(Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_rows_on_screen_are_built() {
        let step = p::QUEUE_ROW + ROW_GAP;
        // the top of a 10,000-row queue in a 700 px card: a screenful and a few spare
        let (first, count) = visible_rows(0.0, 700.0, 10_000);
        assert_eq!(first, 0);
        assert!(count <= (700.0 / step).ceil() as usize + 8);
        // scrolled to row 5,000: the window starts a few rows above it
        let (first, count) = visible_rows(5_000.0 * step, 700.0, 10_000);
        assert_eq!(first, 4_996);
        assert!(count < 30);
        // near the end: never past it
        let (first, count) = visible_rows(1e9, 700.0, 10_000);
        assert_eq!(first + count, 10_000);
        assert_eq!(visible_rows(0.0, 700.0, 0), (0, 0));
    }

    /// AC-ML-5 LIST: after a move or a removal each row knows how far from its place it was
    /// drawn (in rows), so the rows glide there; the list keeps its sum (what goes up comes down).
    #[test]
    fn ac_ml_5_a_change_says_where_each_row_came_from() {
        let down = Change::Moved { from: 1, to: 3 };
        let steps: Vec<f32> = (0..5).map(|j| down.steps(j)).collect();
        assert_eq!(steps, [0.0, 1.0, 1.0, -2.0, 0.0], "moved down");
        let up = Change::Moved { from: 3, to: 1 };
        let steps: Vec<f32> = (0..5).map(|j| up.steps(j)).collect();
        assert_eq!(steps, [0.0, 2.0, -1.0, -1.0, 0.0], "moved up");
        let gone = Change::Removed { at: 2 };
        let steps: Vec<f32> = (0..5).map(|j| gone.steps(j)).collect();
        assert_eq!(
            steps,
            [0.0, 0.0, 1.0, 1.0, 1.0],
            "the rows after it slide up"
        );
        assert_eq!(Change::None.steps(2), 0.0);
    }

    /// AC-ML-5 LIST (breaker B4): a change made while an older one still settles starts from where
    /// the rows are drawn, never from where the older change had finished: two removals in a row
    /// draw the row below both exactly where one removal had it, plus the new place it gives up.
    #[test]
    fn ac_ml_5_a_change_in_flight_carries_the_older_offsets() {
        let step = |k, change| Step {
            k,
            change,
            leaving: None,
        };
        let rm = Change::Removed { at: 3 };
        // a row that was at 5: after the first removal it is at 4, drawn one place low
        let one = ListMotion {
            steps: vec![step(0.4, rm)],
        };
        let before = 4.0 + one.offset(4, 0);
        // the same removal again at once (k 0): the row is at 3, and drawn exactly where it was
        let two = ListMotion {
            steps: vec![step(0.4, rm), step(0.0, rm)],
        };
        let after = 3.0 + two.offset(3, 0);
        assert!(
            (before - after).abs() < 1e-4,
            "{before} vs {after}: no jump"
        );
        assert!((two.offset(3, 0) - (1.0 + 0.6)).abs() < 1e-4);
        // settled: nothing is left over
        let done = ListMotion {
            steps: vec![step(1.0, rm), step(1.0, rm)],
        };
        assert_eq!(done.offset(3, 0), 0.0);
        assert_eq!(ListMotion::REST.offset(3, 0), 0.0);
        // a leaving copy moves with the changes made after it
        assert!((two.offset(3, 1) - 1.0).abs() < 1e-4);
    }
}
