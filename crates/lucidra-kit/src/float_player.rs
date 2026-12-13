// SPDX-License-Identifier: GPL-3.0-or-later
//! The floating player (`docs/specs/floating-player.md`, design `NowPlayingStudy.dc.html` frames
//! 2, 3, 9, 10; owner decision B, 2026-12-07): the one widget that shows what plays while the
//! library is browsed. A **pill** for a song (art, title / artist, previous · play · next, expand,
//! ×, a progress line along its bottom) and the same widget grown upward into a **picture card**
//! for a video (the live picture on top, the pill's row under it).
//!
//! It is drawn on the standard chrome surface (`chrome::surface`: Liquid Glass where the renderer
//! has it and something lies behind, else the flat translucent face with its hairline), so it
//! follows the theme: light glass in light themes, dark glass in dark ones. Transport, the
//! progress line and the picture never mirror (design spec §6.2); in RTL the text is
//! right-aligned and expand / × sit on the outer (left) side. Pure: no IO, no clock.
use iced::widget::{Space, column, container, image, mouse_area, row, stack};
use iced::{Border, Center, Element, Fill, Length, Padding};

use super::floating_toolbar::{self as ft, Action};
use super::icon::Icon;
use super::scale::{half, len};
use super::themes::{c, control};
use super::tokens::{Role, chrome as k};
use super::{chrome, dir, media, text};

/// The pill (design: 420 × 64).
pub const WIDTH: f32 = 420.0;
pub const PILL_H: f32 = 64.0;
/// The picture card: the live picture 408 × 230, 6 px inside the surface, over the pill's row.
pub const PICTURE: (f32, f32) = (408.0, 230.0);
pub const PICTURE_INSET: f32 = (WIDTH - PICTURE.0) / 2.0;
pub const CARD_H: f32 = PICTURE_INSET + PICTURE.1 + PILL_H;
const _: () = assert!(PICTURE.0 + 2.0 * PICTURE_INSET == WIDTH);
/// From the content card's bottom and side edges (design: 16 px inset).
pub const INSET: f32 = 16.0;
/// Pages under the widget get this much more bottom padding than its height (§3.5: + 32 px).
pub const CLEARANCE: f32 = 32.0;
/// The art (40, radius 8), the play button (32 round, 13 px glyph).
const ART: f32 = 40.0;
const ART_RADIUS: f32 = 8.0;
const PLAY: f32 = 32.0;
const PLAY_GLYPH: f32 = 13.0;
/// The row's padding: 10 before the art, 12 after the last button; 12 between its parts.
const PAD_START: f32 = 10.0;
const PAD_END: f32 = 12.0;
const GAP: f32 = 12.0;
/// The progress line: 3 px, 14 px from the sides, 5 px from the bottom.
const LINE_H: f32 = 3.0;
const LINE_SIDE: f32 = 14.0;
const LINE_BOTTOM: f32 = 5.0;
/// The picture's corner (inside the surface's).
const PICTURE_RADIUS: f32 = 10.0;

/// What the widget looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    /// A song (or audio-only): 420 × 64.
    Pill,
    /// A video: the picture over the pill's row.
    Card,
}

impl Size {
    /// The widget's height at its full width (logical px, before the interface scale).
    pub fn height(self) -> f32 {
        self.height_at(WIDTH)
    }

    /// The widget's height `width` wide: the card's picture keeps 408 : 230 (narrow windows).
    pub fn height_at(self, width: f32) -> f32 {
        match self {
            Size::Pill => PILL_H,
            Size::Card => PICTURE_INSET + picture_h(width) + PILL_H,
        }
    }

    /// The bottom padding a scrolling page gets while the widget shows (AC-FP-6).
    pub fn clearance(self) -> f32 {
        self.height() + CLEARANCE
    }

    /// [`clearance`](Self::clearance) for the widget `width` wide.
    pub fn clearance_at(self, width: f32) -> f32 {
        self.height_at(width) + CLEARANCE
    }
}

/// The card's picture height in a widget `width` wide.
fn picture_h(width: f32) -> f32 {
    ((width - 2.0 * PICTURE_INSET).max(0.0) * PICTURE.1 / PICTURE.0).round()
}

/// The narrowest widget: play and × with the pill's paddings (a window this narrow drops the
/// text too).
pub const MIN_WIDTH: f32 = 104.0;

/// The widget's width with `room` (the content card's width less both insets): 420 when it fits,
/// else the room, never below [`MIN_WIDTH`].
pub fn width_for(room: f32) -> f32 {
    room.clamp(MIN_WIDTH, WIDTH)
}

/// What the pill's row keeps at a width: parts go in this order as the window narrows (the
/// art, then previous / next, then ⌃, then the two lines); play and × always stay (AC-FP-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    pub art: bool,
    pub siblings: bool,
    pub expand: bool,
    pub words: bool,
}

/// The parts the row keeps `width` wide (none ever overlaps another: the lines get what is
/// left and are cut with an ellipsis).
pub fn fit(width: f32) -> Fit {
    Fit {
        art: width >= 400.0,
        siblings: width >= 330.0,
        expand: width >= 250.0,
        words: width >= 170.0,
    }
}

/// The play / pause button: no visible tooltip (a familiar control, design spec §1.4), its name
/// stays its accessible name. Also the song view's (`side`, `glyph_px`).
pub fn play_button<'a, M: Clone + 'a>(
    playing: bool,
    words: Words,
    side: f32,
    glyph_px: f32,
    on_press: Option<M>,
) -> Element<'a, M> {
    let (glyph, label) = match playing {
        true => (Icon::Pause, words.pause),
        false => (Icon::Play, words.play),
    };
    super::tooltip::hint_for(
        glyph,
        media::primary_button_sized(glyph, side, glyph_px, on_press),
        label,
        super::tooltip::Why::Keys("Space"),
        iced::widget::tooltip::Position::Top,
    )
}

/// The buttons' names (their tooltips) in the app's language.
#[derive(Debug, Clone, Copy)]
pub struct Words {
    pub previous: &'static str,
    pub play: &'static str,
    pub pause: &'static str,
    pub next: &'static str,
    pub expand: &'static str,
    pub stop: &'static str,
}

/// What a press sends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Previous,
    PlayPause,
    Next,
    /// ⌃ or a press on the widget's free space / picture: the expanded player.
    Expand,
    /// ×: stop, save the place, remove the widget.
    Stop,
    /// A press on the widget's free space (the app tells a click from a drag).
    Grab,
}

/// The widget's state.
pub struct FloatPlayer<'a, M> {
    pub size: Size,
    /// The art (a song) or none (a video: its picture is the card's top).
    pub art: Option<image::Handle>,
    /// The live picture (a video card): the app's video surface, or a still in goldens.
    pub picture: Option<Element<'a, M>>,
    pub title: &'a str,
    pub byline: &'a str,
    pub playing: bool,
    /// Previous / next can act.
    pub siblings: (bool, bool),
    /// 0..1 of the way through (the line along the bottom).
    pub progress: f32,
    pub words: Words,
    /// Its width (`width_for` the room it has): 420, or less in a narrow window.
    pub width: f32,
}

fn press<'a, M: Clone + 'a>(
    icon: Icon,
    label: &'a str,
    keys: &'a str,
    on: Option<M>,
) -> Element<'a, M> {
    ft::action(Action::new(icon, label, keys, on))
}

/// The pill's row: art, two lines of text, the transport, a divider, ⌃ and × — the parts the
/// width keeps ([`fit`]).
fn bar<'a, M: Clone + 'a>(
    p: &FloatPlayer<'a, M>,
    on: &dyn Fn(Press) -> M,
    art: Option<image::Handle>,
) -> Element<'a, M> {
    let w = p.words;
    let fit = fit(p.width);
    let button = super::tokens::size::ICON_BUTTON;
    let mut lead: Vec<Element<'a, M>> = Vec::new();
    // (the fixed parts' room: play and ×, then what the width keeps)
    let mut fixed = PLAY + button;
    if fit.art && (art.is_some() || p.size == Size::Pill) {
        lead.push(match (art, p.size) {
            (Some(h), _) => image(h)
                // (at its `fade` scope's opacity, as the pill around it)
                .opacity(super::fade::alpha())
                .width(len(ART))
                .height(len(ART))
                .content_fit(iced::ContentFit::Cover)
                .border_radius(half(ART_RADIUS))
                .into(),
            (None, Size::Pill) => {
                container(super::icon::icon(Icon::Music, 16.0).color(c().text_sub))
                    .center(len(ART))
                    .style(|_| {
                        container::Style::default()
                            .background(c().track)
                            .border(Border::default().rounded(half(ART_RADIUS)))
                    })
                    .into()
            }
            (None, Size::Card) => Space::new().into(),
        });
        if p.size == Size::Pill {
            fixed += ART + GAP;
        }
    }
    if fit.siblings {
        fixed += 2.0 * button;
    }
    if fit.expand {
        fixed += button + 1.0 + 2.0 * k::DIVIDER_GAP;
    }
    let start = dir::start();
    if fit.words {
        // (the room the two lines get: the pill less its paddings, the fixed parts and the gaps)
        let room = len((p.width - PAD_START - PAD_END - fixed - 1.5 * GAP).max(24.0));
        let line = |role: Role, s: &str, colour| {
            let s = text::cut(s, text::size(role), text::font(role), room);
            container(
                text::own(role, s)
                    .color(colour)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .width(Fill)
            .align_x(start)
            .clip(true)
        };
        lead.push(
            column![
                line(Role::CHOICE_TITLE, p.title, c().text),
                line(Role::CHOICE_DESC, p.byline, c().text_sub),
            ]
            .width(Fill)
            .into(),
        );
    } else {
        lead.push(Space::new().width(Fill).into());
    }
    // the transport keeps its tape order in both directions (spec §6.2)
    let transport = {
        let _ltr = dir::scope(false);
        let (prev, next) = p.siblings;
        let play = play_button(p.playing, w, PLAY, PLAY_GLYPH, Some(on(Press::PlayPause)));
        let mut items = Vec::new();
        if fit.siblings {
            items.push(press(
                Icon::SkipBack,
                w.previous,
                "Ctrl+←",
                prev.then(|| on(Press::Previous)),
            ));
        }
        items.push(play);
        if fit.siblings {
            items.push(press(
                Icon::SkipForward,
                w.next,
                "Ctrl+→",
                next.then(|| on(Press::Next)),
            ));
        }
        dir::row(items).align_y(Center)
    };
    // (the art and the two lines 12 px apart; the buttons keep their own 34 px targets)
    let mut parts: Vec<Element<'a, M>> = vec![
        dir::row(lead)
            .spacing(len(GAP))
            .align_y(Center)
            .width(Fill)
            .into(),
        Space::new().width(len(GAP / 2.0)).into(),
        transport.into(),
    ];
    if fit.expand {
        parts.push(chrome::divider());
        parts.push(press(
            Icon::ChevronUp,
            w.expand,
            "Ctrl+Shift+P",
            Some(on(Press::Expand)),
        ));
    }
    parts.push(ft::bare(Action::new(
        Icon::Close,
        w.stop,
        "",
        Some(on(Press::Stop)),
    )));
    container(dir::row(parts).align_y(Center).width(Fill))
        .height(len(PILL_H))
        .center_y(len(PILL_H))
        .padding(dir::pad(Padding {
            top: 0.0,
            bottom: 0.0,
            left: len(PAD_START),
            right: len(PAD_END - (button - 16.0) / 2.0),
        }))
        .into()
}

/// The progress line along the bottom (never mirrored: time runs left to right).
fn line<'a, M: 'a>(progress: f32) -> Element<'a, M> {
    let done = (progress.clamp(0.0, 1.0) * 1000.0).round() as u16;
    let r = half(LINE_H);
    let filled: Element<'a, M> = match done {
        0 => Space::new().width(Length::FillPortion(1)).into(),
        _ => container(Space::new().height(len(LINE_H)))
            .width(Length::FillPortion(done))
            .style(move |_| {
                container::Style::default()
                    .background(c().accent)
                    .border(Border::default().rounded(r))
            })
            .into(),
    };
    let rest: Element<'a, M> = Space::new()
        .width(Length::FillPortion((1000 - done).max(1)))
        .into();
    let track = container(row![filled, rest].height(len(LINE_H)))
        .width(Fill)
        .height(len(LINE_H))
        .style(move |_| {
            container::Style::default()
                .background(control())
                .border(Border::default().rounded(r))
        });
    container(track)
        .width(Fill)
        .height(Fill)
        .align_bottom(Fill)
        .padding(Padding {
            top: 0.0,
            bottom: len(LINE_BOTTOM),
            left: len(LINE_SIDE),
            right: len(LINE_SIDE),
        })
        .into()
}

/// The floating player: the pill, or the picture card. `on` maps a press to the app's message.
pub fn float_player<'a, M: Clone + 'a>(
    p: FloatPlayer<'a, M>,
    on: impl Fn(Press) -> M + 'a,
) -> Element<'a, M> {
    let art = p.art.clone();
    let row_h = len(PILL_H);
    let pill = stack![bar(&p, &on, art), line(p.progress)]
        .width(Fill)
        .height(row_h);
    let body: Element<'a, M> = match (p.size, p.picture) {
        (Size::Card, Some(picture)) => {
            let picture = mouse_area(
                container(picture)
                    .width(len((p.width - 2.0 * PICTURE_INSET).max(0.0)))
                    .height(len(picture_h(p.width)))
                    .clip(true)
                    .style(|_| {
                        container::Style::default()
                            .background(super::fade::apply(iced::Color::BLACK))
                            .border(Border::default().rounded(half(PICTURE_RADIUS)))
                    }),
            )
            .on_press(on(Press::Expand)); // mouse only: ⌃ and Ctrl+Shift+P expand from the keyboard
            column![
                container(picture)
                    .padding(Padding {
                        top: len(PICTURE_INSET),
                        bottom: 0.0,
                        left: len(PICTURE_INSET),
                        right: len(PICTURE_INSET),
                    })
                    .width(Fill),
                pill
            ]
            .width(Fill)
            .into()
        }
        _ => pill.into(),
    };
    let surface = chrome::surface(
        container(body)
            .width(len(p.width))
            .height(len(p.size.height_at(p.width))),
    );
    // a press on the free space: the app starts a drag, or expands on a click (AC-FP-5)
    mouse_area(surface).on_press(on(Press::Grab)).into() // mouse only: a drag; ⌃ expands
}

/// The widget's corner (it never covers the sidebar, the title bar or a dialog: it lives in
/// the content card's layer).
pub fn corner_x(end: bool) -> iced::alignment::Horizontal {
    match (end, dir::rtl()) {
        (true, false) | (false, true) => iced::alignment::Horizontal::Right,
        _ => iced::alignment::Horizontal::Left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::alignment::Horizontal;

    /// AC-FP-10: the end corner is the bottom-right in LTR and the bottom-left in RTL.
    #[test]
    fn ac_fp_10_the_end_corner_mirrors_in_rtl() {
        {
            let _ltr = dir::scope(false);
            assert_eq!(corner_x(true), Horizontal::Right);
            assert_eq!(corner_x(false), Horizontal::Left);
        }
        let _rtl = dir::scope(true);
        assert_eq!(corner_x(true), Horizontal::Left);
        assert_eq!(corner_x(false), Horizontal::Right);
    }

    /// Review (narrow window): the row drops parts in order and keeps play and × at every
    /// width; the parts it keeps fit (no overlap).
    #[test]
    fn review_narrow_pill_drops_parts_in_order_and_keeps_play_and_stop() {
        let full = fit(WIDTH);
        assert!(full.art && full.siblings && full.expand && full.words);
        let mut last = full;
        for w in (MIN_WIDTH as u32..=WIDTH as u32).rev() {
            let f = fit(w as f32);
            // (once a part goes it stays gone as the width shrinks, in the stated order)
            assert!(!f.art || last.art);
            assert!(f.art <= f.siblings && f.siblings <= f.expand && f.expand <= f.words);
            let button = crate::tokens::size::ICON_BUTTON;
            let mut fixed = PAD_START + PAD_END + PLAY + button;
            fixed += [
                (f.art, ART + GAP),
                (f.siblings, 2.0 * button),
                (f.expand, button + 1.0 + 2.0 * k::DIVIDER_GAP),
                (f.words, 60.0),
            ]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, px)| px)
            .sum::<f32>();
            assert!(fixed <= w as f32 + 0.5, "{w} px: {f:?} needs {fixed}");
            last = f;
        }
        assert_eq!(width_for(1000.0), WIDTH);
        assert_eq!(width_for(300.0), 300.0);
        assert_eq!(width_for(20.0), MIN_WIDTH);
    }

    /// Review (tooltips): play / pause is a familiar control — no visible tooltip.
    #[test]
    fn review_play_pause_has_no_visible_tooltip() {
        use crate::tooltip::tests_support::shown;
        let words = Words {
            previous: "Previous",
            play: "Play",
            pause: "Pause",
            next: "Next",
            expand: "Open player",
            stop: "Stop",
        };
        let _ = shown();
        for playing in [true, false] {
            let _: Element<'_, ()> = play_button(playing, words, PLAY, PLAY_GLYPH, Some(()));
        }
        let _: Element<'_, ()> = float_player(
            FloatPlayer {
                size: Size::Pill,
                art: None,
                picture: None,
                title: "Glass Harbour",
                byline: "Nadia Saleh",
                playing: true,
                siblings: (true, true),
                progress: 0.5,
                words,
                width: WIDTH,
            },
            |_| (),
        );
        let tips = shown();
        assert!(
            !tips
                .iter()
                .any(|t| t.starts_with("Pause") || t.starts_with("Play")),
            "{tips:?}"
        );
    }

    /// AC-FP-6: the page padding is the widget's height + 32 px (96 for the pill).
    #[test]
    fn ac_fp_6_clearance_is_the_height_plus_32() {
        assert_eq!(Size::Pill.clearance(), 96.0);
        assert_eq!(Size::Card.clearance(), CARD_H + 32.0);
    }
}
