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
use iced::widget::{Space, column, container, image, mouse_area, stack};
use iced::{Border, Center, Element, Fill, Padding};

use super::floating_toolbar::{self as ft, Action};
use super::icon::Icon;
use super::scale::{half, len};
use super::scrubber::Scrubber;
use super::themes::c;
use super::tokens::{
    Role, chrome as k,
    player::{THIN_HIT, THIN_HOT},
};
use super::{chrome, dir, media, text};

/// The pill (design: 420 × 64).
pub const WIDTH: f32 = 420.0;
pub const PILL_H: f32 = 64.0;
/// The picture card: the live picture 408 × 230, 6 px inside the surface, over the pill's row.
pub const PICTURE: (f32, f32) = (408.0, 230.0);
pub const PICTURE_INSET: f32 = (WIDTH - PICTURE.0) / 2.0;
/// A card's row is taller than the pill's by this much: its progress line keeps `LINE_SIDE` from
/// the bottom edge, as from the sides (owner, 2026-12-15; the pill's is 5), under the same buttons.
pub const CARD_EXTRA: f32 = LINE_SIDE - LINE_BOTTOM;
pub const CARD_H: f32 = PICTURE_INSET + PICTURE.1 + PILL_H + CARD_EXTRA;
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
/// The picture's corner: the surface's own less the room between them, so the two curves run side by side
/// (owner, 2026-12-24: "make them the same").
const PICTURE_RADIUS: f32 = k::RADIUS - PICTURE_INSET;

/// The film's own corner in the card, as drawn: whoever draws the picture rounds it (nothing
/// around it can: a layer clips to a rectangle).
pub fn picture_radius() -> f32 {
    half(PICTURE_RADIUS)
}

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
            Size::Card => PICTURE_INSET + picture_h(width) + PILL_H + CARD_EXTRA,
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

/// The card's picture height in a widget `width` wide (16:9, until the film's shape is known).
pub fn picture_height(width: f32) -> f32 {
    picture_h(width)
}

fn picture_h(width: f32) -> f32 {
    ((width - 2.0 * PICTURE_INSET).max(0.0) * PICTURE.1 / PICTURE.0).round()
}

/// The video card's size: its width and its picture's height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    pub width: f32,
    pub picture: f32,
}

impl Card {
    /// The card's whole height: the picture with its inset, and the pill's row.
    pub fn height(self) -> f32 {
        PICTURE_INSET + self.picture + PILL_H + CARD_EXTRA
    }
}

/// The tallest a card grows, as a multiple of the 16:9 card's height (a portrait film).
const TALL: f32 = 1.6;
/// ... and as a share of the window's height.
const TALL_SHARE: f32 = 0.55;

/// The card for a film of `aspect` (width / height, its rotation applied): `room` wide at most
/// ([`width_for`]), its picture exactly the film's shape, so no bars. Landscape keeps the width
/// and the height follows; a tall film is clamped in height (`TALL` x the 16:9 card, or 55 % of
/// the window's `window_h`, never below the 16:9 card) and the width narrows to match.
pub fn card_for(room: f32, window_h: f32, aspect: f32) -> Card {
    let width = width_for(room);
    let aspect = match aspect.is_finite() && aspect > 0.0 {
        true => aspect,
        false => PICTURE.0 / PICTURE.1,
    };
    let across = (width - 2.0 * PICTURE_INSET).max(0.0);
    let most = (TALL * CARD_H).min(TALL_SHARE * window_h).max(CARD_H)
        - PICTURE_INSET
        - PILL_H
        - CARD_EXTRA;
    let picture = (across / aspect).round();
    match picture <= most {
        true => Card { width, picture },
        false => {
            let across = (most * aspect).round().max(MIN_WIDTH - 2.0 * PICTURE_INSET);
            Card {
                width: across + 2.0 * PICTURE_INSET,
                picture: most,
            }
        }
    }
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
    /// ⌃ (the pill), Enter on the focused widget: the expanded player.
    Expand,
    /// ×: stop, save the place, remove the widget.
    Stop,
    /// A press on the widget's free space or a video's picture (the app tells a click, which
    /// opens the Player, from a drag).
    Grab,
    /// The pointer came into (`true`) or left the hot corner that shows a video's ✕.
    CloseZone(bool),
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
    /// The line along the bottom: a [`Scrubber`] with its position, hover and seek messages
    /// (`Scrubber::new(1.0, progress)` alone for a drawn copy).
    pub scrub: Scrubber<'a, M>,
    pub words: Words,
    /// Its width (`width_for` the room it has): 420, or less in a narrow window; a video
    /// card's is [`Card::width`].
    pub width: f32,
    /// A video card's picture height ([`Card::picture`]); unused by the pill.
    pub picture_h: f32,
    /// How far the video card's ✕ shows (0 hidden, 1 shown); it is always there to be focused.
    pub close: f32,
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
    let card = p.size == Size::Card;
    let fit = match card {
        // (a card's row: the title, previous · play · next; no ⌃ or × — the picture opens the
        // Player and has the ✕)
        true => Fit {
            art: false,
            siblings: p.width >= 200.0,
            expand: false,
            words: p.width >= 170.0,
        },
        false => fit(p.width),
    };
    let button = super::tokens::size::ICON_BUTTON;
    let mut lead: Vec<Element<'a, M>> = Vec::new();
    // (the fixed parts' room: play and ×, then what the width keeps)
    let mut fixed = PLAY + button;
    if fit.art && (art.is_some() || p.size == Size::Pill) {
        lead.push(match (art, p.size) {
            (Some(h), _) => super::fade::picture(h)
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
    if !card {
        parts.push(ft::bare(Action::new(
            Icon::Close,
            w.stop,
            "",
            Some(on(Press::Stop)),
        )));
    }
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

/// The progress line along the bottom: the kit's thin [`Scrubber`] (3 px, 6 hovered; hover
/// grows it, a click seeks, a drag seeks live; never mirrored: time runs left to right), in
/// the 14 px band under the buttons. While it is hovered or dragged the timecode shows (the
/// preview card, no picture on the thin form), above the pill's row: over the picture on the card.
fn line<'a, M: Clone + 'a>(scrub: Scrubber<'a, M>, bottom: f32) -> Element<'a, M> {
    // (the preview clears the pill's row, whose words and buttons it would cover: it sits above
    // the pill, or above the card's row, over its picture)
    let lift = PILL_H - THIN_HIT / 2.0 - THIN_HOT / 2.0 + super::tokens::player::PREVIEW_GAP;
    let shown = scrub.hover.is_some();
    container(scrub.lift(lift).handle(shown).thin())
        .width(Fill)
        .height(Fill)
        .align_bottom(Fill)
        .padding(Padding {
            top: 0.0,
            bottom: len((bottom + LINE_H / 2.0 - THIN_HIT / 2.0).max(0.0)),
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
    let card = p.size == Size::Card;
    // (a card's row keeps `LINE_SIDE` under its progress line, as at its sides)
    let row_h = len(match card {
        true => PILL_H + CARD_EXTRA,
        false => PILL_H,
    });
    let line_bottom = if card { LINE_SIDE } else { LINE_BOTTOM };
    let pill = stack![bar(&p, &on, art), line(p.scrub, line_bottom)]
        .width(Fill)
        .height(row_h);
    // (a card whose picture is not there keeps its room: the row stays at the card's foot)
    let body: Element<'a, M> = match p.size {
        Size::Card => {
            let (there, picture) = match p.picture {
                Some(picture) => (true, picture),
                None => (false, Space::new().into()),
            };
            let across = len((p.width - 2.0 * PICTURE_INSET).max(0.0));
            let picture = container(picture)
                .width(across)
                .height(len(p.picture_h))
                .clip(true)
                .style(move |_| {
                    let behind = match there {
                        true => iced::Color::BLACK,
                        false => iced::Color::TRANSPARENT,
                    };
                    container::Style::default()
                        .background(super::fade::apply(behind))
                        .border(Border::default().rounded(half(PICTURE_RADIUS)))
                });
            // the ✕ in the picture's end corner: its hot zone shows it; it is always in the tree,
            // so the keyboard reaches it (a focused control holds it shown)
            let close = mouse_area(
                container(super::fade::fade(p.close, super::fade::Shift::NONE, || {
                    ft::close_on_glass(Some(on(Press::Stop)))
                }))
                .width(len(CLOSE_ZONE))
                .height(len(CLOSE_ZONE))
                .padding(len(CLOSE_INSET))
                .align_x(dir::end())
                .align_y(iced::alignment::Vertical::Top),
            )
            .on_enter(on(Press::CloseZone(true)))
            .on_exit(on(Press::CloseZone(false)));
            let picture = stack![
                picture,
                container(close)
                    .width(across)
                    .height(len(p.picture_h))
                    .align_x(dir::end())
                    .align_y(iced::alignment::Vertical::Top)
            ];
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
        Size::Pill => pill.into(),
    };
    let surface = chrome::surface(container(body).width(len(p.width)).height(len(match card {
        true => PICTURE_INSET + p.picture_h + PILL_H + CARD_EXTRA,
        false => PILL_H,
    })));
    // Enter on the focused card opens the Player, as a click does
    let surface: Element<'a, M> = match card {
        true => super::focus::stop(surface, half(k::RADIUS), Some(on(Press::Expand)))
            .id(CARD_ID)
            .into(),
        false => surface,
    };
    // a press anywhere on the widget but a button — the picture included: the app starts a drag
    // (4 px of travel), or opens the Player on a click (AC-FP-5)
    mouse_area(surface).on_press(on(Press::Grab)).into() // mouse only: a drag; Enter expands
}

/// The card's focus stop, and its ✕'s.
pub const CARD_ID: &str = "kit-float-card";
pub const CLOSE_ID: &str = "kit-float-close";

/// The keyboard holds the card or its ✕ (Tab landed on one, or a key acted on one): the ✕ shows.
/// Any other control holding does not show it.
pub fn holds_close() -> bool {
    super::focus::holding_on(CARD_ID) || super::focus::holding_on(CLOSE_ID)
}

/// The hot corner that shows a card's ✕ (a square, in the picture's end corner: the ✕'s inset,
/// its 44 px and a 4 px margin; owner 2026-12-16: not the card's centre) and the ✕'s inset in it.
pub const CLOSE_ZONE: f32 = 56.0;
const CLOSE_INSET: f32 = 8.0;

/// The widget's corner (it never covers the sidebar, the title bar or a dialog: it lives in
/// the content card's layer).
pub fn corner_x(end: bool) -> iced::alignment::Horizontal {
    match (end, dir::rtl()) {
        (true, false) | (false, true) => iced::alignment::Horizontal::Right,
        _ => iced::alignment::Horizontal::Left,
    }
}

#[cfg(test)]
#[path = "float_player_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "float_scrub_tests.rs"]
mod scrub_tests;
