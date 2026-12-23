// SPDX-License-Identifier: GPL-3.0-or-later
//! The mini player (`docs/design/components/mini_player.md`): picture in picture for video,
//! and the compact audio player. Both are the content of a small window of their own (the app
//! opens it undecorated, always on top); they fill the size the window gives them.
//!
//! Always dark (`media::chrome_dark`, spec §9.4), in both themes. The window's corners are
//! `WINDOW` 16 with a 1 px edge (`accent` while dragged: `held`). Over video the buttons sit on
//! `GLASS` and the transport keeps its left-to-right order in RTL (spec §6.2); the top buttons
//! mirror (close at the top left). The audio body mirrors (art at the right) except its
//! transport and progress.
use iced::widget::{Space, column, container, image, stack};
use iced::{Border, Center, Element, Fill, Padding};

use super::floating_toolbar::{self as ft, Action};
use super::icon::Icon;
use super::scale::{half, len};
use super::scrubber::{Scrubber, timecode};
use super::themes::c;
use super::tokens::{Role, player as p, radius, size, widget_e};
use super::{dir, icon_button, media, text};

/// What the buttons are called (their tooltips) in the app's language.
#[derive(Debug, Clone, Copy)]
pub struct Words {
    pub back: &'static str,
    pub close: &'static str,
    pub previous: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub next: &'static str,
}

impl Words {
    pub const EN: Words = Words {
        back: "Back to player",
        close: "Close",
        previous: "Previous",
        play: "Play",
        pause: "Pause",
        next: "Next",
    };
}

/// What a button sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Back,
    Close,
    Previous,
    PlayPause,
    Next,
}

/// The video mini player's state.
pub struct Video<'a, M> {
    /// The current frame (the video texture in the app).
    pub frame: image::Handle,
    /// The pointer is over the window: scrims, buttons and the thin scrubber show.
    pub chrome: bool,
    pub playing: bool,
    /// Picked up and dragged: the `accent` edge.
    pub held: bool,
    /// The thin scrubber (shown with the chrome).
    pub progress: Scrubber<'a, M>,
    /// Previous / next exist (a playlist): `(previous, next)`; at an end the button dims.
    pub siblings: (bool, bool),
    pub words: Words,
}

/// The window's 1 px edge over everything (no fill: the content shows through).
fn edge<'a, M: 'a>(held: bool) -> Element<'a, M> {
    container(Space::new().width(Fill).height(Fill))
        .style(move |_| container::Style {
            border: Border {
                color: c().accent,
                width: if held { len(1.0) } else { 0.0 },
                radius: half(radius::WINDOW).into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A round `GLASS` button over video.
fn glass<'a, M: Clone + 'a>(
    icon: Icon,
    label: &'static str,
    keys: &'static str,
    on: impl Fn(Press) -> M,
    press: Press,
    live: bool,
) -> Element<'a, M> {
    ft::glass(Action::new(icon, label, keys, live.then(|| on(press))))
}

/// Picture in picture: the frame fills the window (rounded); on hover the scrims, back to the
/// player and close at the top end, the transport in the middle (play stays while paused), the
/// thin scrubber along the bottom.
pub fn video<'a, M: Clone + 'a>(v: Video<'a, M>, on: impl Fn(Press) -> M) -> Element<'a, M> {
    media::chrome_dark(move || {
        let w = v.words;
        let frame = super::fade::picture(v.frame)
            .width(Fill)
            .height(Fill)
            .content_fit(iced::ContentFit::Cover)
            .border_radius(half(radius::WINDOW));
        let mut layers = stack![frame].width(Fill).height(Fill);
        let centre = v.chrome || !v.playing;
        if v.chrome {
            layers = layers
                .push(container(media::scrim_edge(true, TOP_SCRIM, radius::WINDOW)).align_top(Fill))
                .push(
                    container(media::scrim_edge(false, BOTTOM_SCRIM, radius::WINDOW))
                        .align_bottom(Fill),
                );
            let top = dir::row(vec![
                Space::new().width(Fill).into(),
                glass(Icon::Maximize2, w.back, "P", &on, Press::Back, true),
                glass(Icon::Close, w.close, "Ctrl+W", &on, Press::Close, true),
            ])
            .spacing(len(widget_e::SEGMENT_GAP + 4.0))
            .width(Fill);
            layers = layers.push(container(top).width(Fill).padding(len(p::MINI_PAD - 4.0)));
            layers = layers.push(
                container(v.progress.thin())
                    .width(Fill)
                    .align_bottom(Fill)
                    .padding(Padding {
                        left: len(p::MINI_PAD),
                        right: len(p::MINI_PAD),
                        bottom: len(8.0),
                        top: 0.0,
                    }),
            );
        }
        if centre {
            let (prev, next) = v.siblings;
            let glyph = if v.playing { Icon::Pause } else { Icon::Play };
            let label = if v.playing { w.pause } else { w.play };
            let play = super::tooltip::hint_for(
                glyph,
                media::primary_button(glyph, Some(on(Press::PlayPause))),
                label,
                super::tooltip::Why::Keys("Space"),
                iced::widget::tooltip::Position::Top,
            );
            // tape direction: never mirrored (spec §6.2)
            let _ltr = dir::scope(false);
            let mut items = Vec::new();
            if v.chrome {
                items.push(glass(
                    Icon::SkipBack,
                    w.previous,
                    "Shift+N",
                    &on,
                    Press::Previous,
                    prev,
                ));
            }
            items.push(play);
            if v.chrome {
                items.push(glass(
                    Icon::SkipForward,
                    w.next,
                    "N",
                    &on,
                    Press::Next,
                    next,
                ));
            }
            layers = layers
                .push(container(dir::row(items).spacing(len(16.0)).align_y(Center)).center(Fill));
        }
        stack![layers, edge(v.held)].width(Fill).height(Fill).into()
    })
}

/// The scrims' heights in the small window (the full-size ones would cover it).
const TOP_SCRIM: f32 = 72.0;
const BOTTOM_SCRIM: f32 = 88.0;

/// The audio mini player's state.
pub struct Audio<'a, M> {
    pub art: Option<image::Handle>,
    pub title: &'a str,
    /// `Artist · Album`.
    pub byline: &'a str,
    pub position: f32,
    pub duration: f32,
    pub playing: bool,
    pub siblings: (bool, bool),
    pub held: bool,
    pub words: Words,
    pub on_seek: Option<Box<dyn Fn(f32) -> M + 'a>>,
}

/// The audio mini player (360 × 88): art, title and byline, the transport at the end, the
/// progress with its time and the way back to the full player under them. Never hides.
pub fn audio<'a, M: Clone + 'a>(a: Audio<'a, M>, on: impl Fn(Press) -> M) -> Element<'a, M> {
    media::chrome_dark(move || {
        let w = a.words;
        let art_px = len(p::MINI_ART);
        let art: Element<'a, M> = match a.art {
            Some(h) => super::fade::picture(h)
                .width(art_px)
                .height(art_px)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(half(radius::CONTROL))
                .into(),
            None => container(super::icon::icon(Icon::Disc, size::ICON).color(c().text_muted))
                .center(art_px)
                .style(|_| {
                    container::Style::default()
                        .background(c().track)
                        .border(Border::default().rounded(half(radius::CONTROL)))
                })
                .into(),
        };
        let start = dir::start();
        let room = len(p::MINI_AUDIO.0 - 2.0 * p::MINI_PAD - p::MINI_ART - 12.0 - 3.0 * 34.0 - 8.0);
        let line = |role: Role, s: &str, colour| {
            let s = text::cut(s, text::size(role), text::font(role), room);
            container(
                text::own(role, s)
                    .color(colour)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Fill)
            .align_x(start)
        };
        let words = column![
            line(Role::ROW_TITLE, a.title, c().text),
            line(Role::META, a.byline, c().text_sub),
        ]
        .spacing(len(2.0))
        .width(Fill);
        let transport = {
            let _ltr = dir::scope(false);
            let (prev, next) = a.siblings;
            let glyph = if a.playing { Icon::Pause } else { Icon::Play };
            let label = if a.playing { w.pause } else { w.play };
            dir::row(vec![
                ft::action(Action::new(
                    Icon::SkipBack,
                    w.previous,
                    "Shift+N",
                    prev.then(|| on(Press::Previous)),
                )),
                super::tooltip::hint_for(
                    glyph,
                    media::primary_button_sized(
                        glyph,
                        size::ICON_BUTTON,
                        size::ICON,
                        Some(on(Press::PlayPause)),
                    ),
                    label,
                    super::tooltip::Why::Keys("Space"),
                    iced::widget::tooltip::Position::Top,
                ),
                ft::action(Action::new(
                    Icon::SkipForward,
                    w.next,
                    "N",
                    next.then(|| on(Press::Next)),
                )),
            ])
            .spacing(0)
            .align_y(Center)
        };
        let top = dir::row(vec![words.into(), transport.into()])
            .spacing(len(8.0))
            .align_y(Center)
            .width(Fill);
        let mut bar = Scrubber::new(a.duration, a.position);
        if let Some(seek) = a.on_seek {
            bar = bar.on_seek(seek);
        }
        let time = {
            let _ltr = dir::scope(false);
            text::own(
                Role::META,
                format!(
                    "{} / {}",
                    timecode(a.position, a.duration),
                    timecode(a.duration, a.duration)
                ),
            )
            .font(text::mono(iced::font::Weight::Normal))
            .color(c().text_sub)
        };
        let back = super::tooltip::hint(
            icon_button::quiet_small(Icon::Maximize2.glyph(), false, Some(on(Press::Back))),
            w.back,
            super::tooltip::Why::Keys("P"),
            iced::widget::tooltip::Position::Top,
        );
        // the progress and its time never mirror; the way back sits at the end
        let progress = {
            let _ltr = dir::scope(false);
            iced::widget::row![container(bar.thin()).width(Fill), time,]
                .spacing(len(10.0))
                .align_y(Center)
        };
        let bottom = dir::row(vec![progress.into(), back])
            .spacing(len(6.0))
            .align_y(Center)
            .width(Fill);
        let body = column![top, bottom].spacing(len(2.0)).width(Fill);
        let card = container(
            dir::row(vec![art, body.into()])
                .spacing(len(12.0))
                .align_y(Center),
        )
        .padding(len(p::MINI_PAD))
        .width(Fill)
        .height(Fill)
        .center_y(Fill)
        .style(move |_| container::Style {
            background: Some(c().widget.into()),
            border: Border {
                color: if a.held {
                    c().accent
                } else {
                    media::card_edge()
                },
                width: len(1.0),
                radius: half(radius::WINDOW).into(),
            },
            ..container::Style::default()
        });
        card.into()
    })
}
