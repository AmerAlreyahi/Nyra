// SPDX-License-Identifier: GPL-3.0-or-later
//! The welcome guide, What's new and the tour, drawn (docs/specs/onboarding.md, "The card"):
//! `design/canvas/Onboarding-A-v02.dc.html`. One 640 px card, radius 30, centred over the blurred
//! page; the card is a floating card on the user's glass (flat where there is none). A pure view
//! of `State`: the step, the draft and the folder list are the guide's.
use iced::widget::{Space, column, container, opaque};
use iced::{Border, Center, Element, Fill, Padding};
use lucidra_kit::button::Kind;
use lucidra_kit::icon::{self, Icon};
use lucidra_kit::themes::{self, c};
use lucidra_kit::tokens::Role;
use lucidra_kit::{button as kit_button, dir, focus, text};

use crate::app::{Message, State};
use crate::i18n::Strings;
use crate::onboarding::{Msg, Step};

mod faces;
mod folders;
mod look;
mod ready;
mod smart;
pub(super) mod tour;
mod updates;
mod welcome;
mod whats_new;

pub use self::look::theme_order;

const CARD_W: f32 = 640.0;
const CARD_H: f32 = 620.0;
const CARD_R: f32 = 30.0;
const PAD: f32 = 30.0;
/// What stays clear round the card in a small window.
const ROOM: f32 = 24.0;

pub(super) fn g(msg: Msg) -> Message {
    Message::Guide(msg)
}

/// A step title (24 px, 600) and its line (14 px, `text_sub`).
const TITLE: Role = Role {
    size: 24.0,
    weight: iced::font::Weight::Semibold,
    mono: false,
};

/// The title and the line under it, at the reading start.
fn heading<'a>(title: &'a str, line: &'a str) -> Element<'a, Message> {
    column![
        container(text::text(TITLE, title))
            .width(Fill)
            .align_x(dir::start()),
        container(text::sub(Role::EMPTY_BODY, line))
            .width(Fill)
            .align_x(dir::start()),
    ]
    .spacing(8)
    .into()
}

/// A quiet line with a glyph in front (the boards' lock and info notes).
fn note<'a>(glyph: Icon, line: &'a str) -> Element<'a, Message> {
    dir::row([
        icon::icon(glyph, 14.0).color(c().text_muted).into(),
        text::muted(Role::NOTE, line).into(),
    ])
    .spacing(8)
    .align_y(Center)
    .into()
}

/// A raised row of the guide (the boards' `.row`): a bare glyph, a bold title with its line, and
/// a control at the end. `lead` is the glyph's width (the board's 22 px glyph + gap).
fn row_card<'a>(
    glyph: Icon,
    title: &'a str,
    line: &'a str,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    let words = column![
        container(text::text(Role::CHOICE_TITLE, title))
            .width(Fill)
            .align_x(dir::start()),
        container(text::sub(Role::CHOICE_DESC, line))
            .width(Fill)
            .align_x(dir::start()),
    ]
    .spacing(2)
    .width(Fill);
    raised(
        dir::row([
            icon::icon(glyph, 18.0).color(c().text_sub).into(),
            words.into(),
            control,
        ])
        .spacing(14)
        .align_y(Center),
    )
}

/// `content` on a raised box (14 px corners), padded as the boards' rows.
fn raised<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(content)
        .padding([13.0, 14.0])
        .width(Fill)
        .style(|_| container::Style {
            background: Some(themes::raised().into()),
            border: Border::default().rounded(14),
            ..container::Style::default()
        })
        .into()
}

/// An accent text link (the boards' "Settings › Network & privacy").
fn link<'a>(label: String, press: Message) -> Element<'a, Message> {
    focus::press(
        iced::widget::button(
            text::accent(Role::CONTROL, label).font(text::weight(iced::font::Weight::Semibold)),
        )
        .padding(0)
        .style(|_, _| iced::widget::button::Style::default()),
        6.0,
        Some(press),
    )
    .into()
}

/// The dots: done ones in the accent, the current one stretched, the rest dim.
fn dots<'a>(step: Step) -> Element<'a, Message> {
    let dot = |i: usize| {
        let (w, colour) = match i.cmp(&step.index()) {
            std::cmp::Ordering::Less => (6.0, c().accent),
            std::cmp::Ordering::Equal => (22.0, c().accent),
            std::cmp::Ordering::Greater => (6.0, c().text_muted),
        };
        container(Space::new().width(w).height(6))
            .style(move |_| container::Style {
                background: Some(colour.into()),
                border: Border::default().rounded(3),
                ..container::Style::default()
            })
            .into()
    };
    dir::row((0..Step::ALL.len()).map(dot))
        .spacing(6)
        .align_y(Center)
        .into()
}

/// The card's frame: `header`, the body (centred, scrolling inside the card when the window is
/// short), `footer`; the glass or the flat face behind them.
fn frame<'a>(
    state: &'a State,
    header: Element<'a, Message>,
    body: Element<'a, Message>,
    footer: Element<'a, Message>,
) -> Element<'a, Message> {
    let inner = column![
        container(header).padding(Padding {
            top: 24.0,
            right: PAD,
            bottom: 0.0,
            left: PAD,
        }),
        container(lucidra_kit::scroll::scroll(container(body).padding([0.0, PAD])).width(Fill))
            .width(Fill)
            .height(Fill)
            .center_y(Fill),
        footer,
    ]
    .width(Fill)
    .height(Fill);
    let height = (state.window_size.height - 2.0 * ROOM).clamp(0.0, CARD_H);
    let card = container(inner)
        .width(CARD_W)
        .height(height)
        .max_width(state.window_size.width.max(0.0))
        .style(|_| container::Style {
            // (on glass the card keeps no fill of its own)
            background: (!lucidra_kit::glass::frosting()).then(|| c().widget.into()),
            border: Border::default().rounded(CARD_R),
            ..container::Style::default()
        });
    container(opaque(lucidra_kit::glass::frosted(CARD_R, card)))
        .width(Fill)
        .height(Fill)
        .center(Fill)
        .into()
}

/// The hint line: keycaps and what they do.
fn hint<'a>(keys: &[(&'a str, Option<&'a str>)]) -> Element<'a, Message> {
    let part = |(key, what): &(&'a str, Option<&'a str>)| -> Element<'a, Message> {
        let mut parts: Vec<Element<'a, Message>> = vec![lucidra_kit::key_hint::cap(key)];
        if let Some(what) = what {
            parts.push(text::muted(Role::META, *what).into());
        }
        dir::row(parts).spacing(6).align_y(Center).into()
    };
    dir::row(keys.iter().map(part))
        .spacing(12)
        .align_y(Center)
        .into()
}

/// The footer: Skip at the start, Back and the primary at the end, the hint under them.
fn footer<'a>(
    skip: Element<'a, Message>,
    back: Option<Element<'a, Message>>,
    primary: Element<'a, Message>,
    hint: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut ends: Vec<Element<'a, Message>> = Vec::new();
    ends.extend(back);
    ends.push(primary);
    column![
        dir::row([
            skip,
            Space::new().width(Fill).into(),
            dir::row(ends).spacing(8).into(),
        ])
        .align_y(Center),
        container(hint).center_x(Fill),
    ]
    .spacing(14)
    .padding(Padding {
        top: 0.0,
        right: PAD,
        bottom: 22.0,
        left: PAD,
    })
    .into()
}

/// Skip: quiet text at the start.
fn skip_button<'a>(s: &'static Strings) -> Element<'a, Message> {
    kit_button::button(
        kit_button::label(s.ob_skip).font(lucidra_kit::text::weight(iced::font::Weight::Semibold)),
        Kind::Quiet,
        Some(g(Msg::Skip)),
    )
}

/// Back (dimmed and inert on step 1) and Next / Start.
fn nav_buttons<'a>(
    s: &'static Strings,
    step: Step,
    enabled: bool,
) -> (Element<'a, Message>, Element<'a, Message>) {
    let back = kit_button::stepped(
        s.ob_back,
        Icon::ChevronLeft.directed(),
        true,
        88.0,
        Kind::Elevated,
        None,
        (step != Step::Welcome && enabled).then(|| g(Msg::Back)),
    );
    let (label, width, glyph, message) = match step {
        Step::Ready => (s.ob_start, 80.0, None, Msg::Start),
        _ => (
            s.ob_next,
            103.0,
            Some(Icon::ChevronRight.directed()),
            Msg::Next,
        ),
    };
    let next = match glyph {
        Some(glyph) => kit_button::stepped(
            label,
            glyph,
            false,
            width,
            Kind::Accent,
            Some(crate::app::NEXT_ID),
            enabled.then(|| g(message)),
        ),
        None => kit_button::dialog(label, width, Kind::Accent, g(message)),
    };
    (back, next)
}

/// The guide: the card of the open step.
pub fn guide<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    let Some(guide) = state.guide.as_deref() else {
        return Space::new().into();
    };
    let step = guide.step;
    let body = match step {
        Step::Welcome => welcome::view(s),
        Step::Folders => folders::view(state, guide, s),
        Step::Smart => smart::view(guide, s),
        Step::Look => look::view(state, s),
        Step::Updates => updates::view(guide, s),
        Step::Ready => ready::view(state, guide, s),
    };
    let header = dir::row([
        dots(step),
        Space::new().width(Fill).into(),
        text::muted(
            Role::META,
            crate::i18n::fmt(s.ob_step, &[&(step.index() + 1), &step.name(s)]),
        )
        .into(),
    ])
    .align_y(Center)
    .into();
    // (the faces confirm over the card: the card behind it takes no press, its buttons are inert)
    let live = !guide.confirm_faces;
    let (back, next) = nav_buttons(s, step, live);
    let mut keys: Vec<(&str, Option<&str>)> = vec![
        (
            "Enter",
            Some(if step == Step::Ready {
                s.ob_start
            } else {
                s.ob_next
            }),
        ),
        ("Esc", Some(s.ob_skip)),
    ];
    if step == Step::Look {
        keys.push(("← →", Some(s.ob_hint_theme)));
    }
    let foot = footer(skip_button(s), Some(back), next, hint(&keys));
    let card = frame(state, header, body, foot);
    match guide.confirm_faces {
        true => iced::widget::stack![card, faces::confirm(s)].into(),
        false => card,
    }
}

/// What's new: the same card.
pub fn news<'a>(state: &'a State, s: &'static Strings) -> Element<'a, Message> {
    whats_new::view(state, s)
}

/// The tour's or the coach mark's layer (over the window; nothing while none shows).
pub fn tour_layer<'a>(state: &'a State, s: &'static Strings) -> Option<Element<'a, Message>> {
    tour::layer(state, s)
}
