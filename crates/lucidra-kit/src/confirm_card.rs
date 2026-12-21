// SPDX-License-Identifier: GPL-3.0-or-later
//! The confirm card (the approved "A2" style, docs/specs/settings-v02.md AC-SET2-5): one card for
//! every "are you sure" that is not a full dialog (Reset all settings, Move to Trash, People's
//! cards). A flat solid card, no glass and **no outer border** (owner rule 2026-12-17), centred
//! left to right, its bottom edge [`CONFIRM_LIFT`] of the window's height above the window's
//! bottom edge, over the kit's dialog dim. Inside: a header, one action row (a bare glyph, the
//! action's name, what it keeps), a hairline and Cancel. Cancel takes the keyboard first
//! (`focus::CANCEL`), so Enter cancels; Esc and a press on the dim close it (the host's `close`).
use std::borrow::Cow;

use iced::widget::{Space, button, column, container, mouse_area, stack};
use iced::{Border, Center, Element, Fill, Length, Padding};

use super::icon::{self, Icon};
use super::themes::c;
use super::tokens::{Role, fixed, radius};

/// How far above the window's bottom edge the card's bottom sits, as a share of the window's
/// height. The one constant: every confirm card uses it.
pub const CONFIRM_LIFT: f32 = 0.15;
/// The card's width.
pub const WIDTH: f32 = 330.0;
const PAD: f32 = 12.0;
const ACTION_PAD: [f32; 2] = [10.0, 12.0];

/// The card's one action: a bare glyph (in the danger colour when `danger`), the action's name and
/// a line saying what stays.
pub struct Action<'a, Message> {
    pub glyph: Icon,
    pub danger: bool,
    pub name: Cow<'a, str>,
    pub line: Cow<'a, str>,
    pub on_press: Message,
}

/// "Don't ask again": a tick under the action, its label, whether it is ticked and what a press on
/// it sends.
pub struct Check<'a, Message> {
    pub label: &'a str,
    pub on: bool,
    pub on_press: Message,
}

/// `base` under the dim with the confirm card over it. `window_h` is the window's height (UI px),
/// `close` what a press on the dim sends (and what Cancel sends).
pub fn over<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    header: &'a str,
    action: Action<'a, Message>,
    check: Option<Check<'a, Message>>,
    cancel: &'a str,
    window_h: f32,
    close: Message,
) -> Element<'a, Message> {
    stack![base, layer(header, action, check, cancel, window_h, close)].into()
}

/// The dim and the card alone, a layer for a window's stack of layers (always there, so the
/// widget tree's root never changes when a card comes and goes).
pub fn layer<'a, Message: Clone + 'a>(
    header: &'a str,
    action: Action<'a, Message>,
    check: Option<Check<'a, Message>>,
    cancel: &'a str,
    window_h: f32,
    close: Message,
) -> Element<'a, Message> {
    let dim: Element<'a, Message> = mouse_area(
        container(Space::new())
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style {
                background: Some(super::fade::apply(fixed::MODAL_DIM).into()),
                ..container::Style::default()
            }),
    )
    .on_press(close.clone()) // mouse only: a press outside the card closes it (Esc is the host's)
    .into();
    stack![
        dim,
        placed(card(header, action, check, cancel, close), window_h)
    ]
    .into()
}

/// The card centred across the window, its bottom `CONFIRM_LIFT` of `window_h` up.
fn placed<'a, Message: Clone + 'a>(
    card: Element<'a, Message>,
    window_h: f32,
) -> Element<'a, Message> {
    container(iced::widget::opaque(card))
        .width(Fill)
        .height(Fill)
        .align_x(Center)
        .align_y(iced::alignment::Vertical::Bottom)
        .padding(Padding {
            bottom: CONFIRM_LIFT * window_h,
            ..Padding::ZERO
        })
        .into()
}

/// The card alone (what the layer places; the gallery's sheet draws it).
pub fn card<'a, Message: Clone + 'a>(
    header: &'a str,
    action: Action<'a, Message>,
    check: Option<Check<'a, Message>>,
    cancel: &'a str,
    close: Message,
) -> Element<'a, Message> {
    const HEADER: Role = Role {
        size: 13.0,
        weight: iced::font::Weight::Medium,
        mono: false,
    };
    const NAME: Role = Role {
        size: 14.0,
        weight: iced::font::Weight::Semibold,
        mono: false,
    };
    let glyph = icon::icon(action.glyph, 18.0).color(match action.danger {
        true => fixed::DANGER,
        false => c().text,
    });
    let words = column![
        super::text::text(NAME, action.name),
        super::text::sub(Role::ROW_DESC, action.line)
    ]
    .spacing(2)
    .width(Fill);
    let action_row = super::focus::press(
        button(
            super::dir::row([glyph.into(), words.into()])
                .spacing(12)
                .align_y(Center),
        )
        .width(Fill)
        .padding(ACTION_PAD)
        .style(|_, status| {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: Some(
                    match hot {
                        true => c().elevated_hover,
                        false => c().elevated,
                    }
                    .into(),
                ),
                text_color: c().text,
                border: Border::default().rounded(radius::CONTROL),
                ..button::Style::default()
            }
        }),
        radius::CONTROL,
        Some(action.on_press),
    );
    let cancel = super::button::cancel(
        super::button::label(cancel)
            .font(super::text::font(NAME))
            .color(c().text),
        super::button::Kind::Quiet,
        close,
    );
    // (the tick at the start, Cancel at the end of one line)
    let mut foot = vec![];
    if let Some(check) = check {
        foot.push(tick(check));
    }
    foot.push(Space::new().width(Fill).into());
    foot.push(cancel);
    let foot = container(super::dir::row(foot).align_y(Center)).padding([4.0, 6.0]);
    container(
        column![
            container(super::text::text(HEADER, header))
                .width(Fill)
                .align_x(super::dir::start())
                .padding([0.0, 4.0]),
            action_row,
            super::divider::divider(),
            foot
        ]
        .spacing(8),
    )
    .width(Length::Fixed(WIDTH))
    .padding(PAD)
    .style(|_| container::Style {
        // (flat and solid, no outer border: AGENTS.md "No outer white borders")
        background: Some(c().widget.into()),
        border: Border::default().rounded(radius::CARD),
        ..container::Style::default()
    })
    .into()
}

/// The "Don't ask again" tick: a small box (accent with a check when ticked) and its label.
fn tick<'a, Message: Clone + 'a>(check: Check<'a, Message>) -> Element<'a, Message> {
    let boxed = container(match check.on {
        true => Element::from(icon::icon(Icon::Check, 11.0).color(super::themes::on(c().accent))),
        false => Space::new().into(),
    })
    .center(16)
    .style(move |_| container::Style {
        background: check.on.then(|| c().accent.into()),
        border: Border::default()
            .rounded(radius::CONTROL.min(5.0))
            .width(if check.on { 0.0 } else { 1.5 })
            .color(c().text_sub),
        ..container::Style::default()
    });
    super::focus::press(
        button(
            super::dir::row([
                boxed.into(),
                super::text::sub(Role::ROW_DESC, check.label).into(),
            ])
            .spacing(8)
            .align_y(Center),
        )
        .padding(0)
        .style(|_, _| button::Style::default()),
        radius::CONTROL,
        Some(check.on_press),
    )
    .into()
}
