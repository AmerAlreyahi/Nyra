// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/modal.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A modal dialog, the familiar way: a solid card (never see-through) centred over the
//! window, which is dimmed behind it; an X at the card's top end; a press outside the
//! card closes it, and so does Esc (the host sends the same `close`). One behaviour for
//! every dialog and sheet of a window (the Studio's question, shortcuts, restore sheet,
//! preferences ...); small glance-only things are a `popover`, big temporary tasks a
//! `slide_over`.
use iced::widget::{column, container, mouse_area, opaque, stack};
use iced::{Center, Element, Fill, Length};

use super::icon::Icon;
use super::icon_button::{self, State};
use super::text::{sub, text};
use super::tokens::{Role, fixed, radius, space};

/// The dialog's top line (it acts as a title bar): `title` (and a grey one-line `subtitle`) and the X.
pub fn header<'a, Message: Clone + 'a>(
    title: &'a str,
    subtitle: Option<&'a str>,
    close: Message,
) -> Element<'a, Message> {
    let words = match subtitle {
        Some(sub_line) => column![
            text(Role::CARD_HEADING, title),
            sub(Role::ROW_DESC, sub_line)
        ]
        .into(),
        None => Element::from(text(Role::CARD_HEADING, title)),
    };
    let x = icon_button::square(Icon::Close.glyph(), State::default(), Some(close));
    // (never mirrored, like a title bar: the title at the left, the x at the right, in every language)
    iced::widget::row![container(words).width(Fill), x]
        .spacing(space::GAP)
        .align_y(Center)
        .into()
}

/// `base` with `content` as a solid card, `width` wide (at most the window's), centred
/// over a dimmed window; a press on the dim sends `close`.
pub fn over<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: impl Into<Element<'a, Message>>,
    width: f32,
    close: Message,
) -> Element<'a, Message> {
    over_sized(base, card(content, width), close)
}

/// A dialog's solid card, `width` wide (at most the window's).
pub fn card<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    container(content)
        .style(|_| card_style(radius::CARD))
        .width(Length::Fixed(width))
        .max_width(width)
        .into()
}

/// A dialog's card over the dim: `widget`, and on a dark theme its white 10 % edge
/// (`themes::dialog_edge`: a dimmed dark app and a dark card are ~1.2:1 apart); light themes
/// part by tone alone (a white card on the dimmed app, 5:1).
pub fn card_style(radius: f32) -> container::Style {
    let border = iced::Border::default().rounded(super::scale::half(radius));
    container::Style {
        background: Some(super::themes::c().widget.into()),
        border,
        ..container::Style::default()
    }
}

/// `over`, rising (see `over_rising`).
pub fn over_lifted<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    content: impl Into<Element<'a, Message>>,
    width: f32,
    close: Message,
    rise: f32,
) -> Element<'a, Message> {
    let card = container(content)
        .style(|_| card_style(radius::CARD))
        .width(Length::Fixed(width))
        .max_width(width);
    over_rising(base, card, close, rise)
}

/// A dialog's option buttons, centred across the card (owner, 2026-11-27): the one row every
/// dialog uses, in reading order (from the right in RTL).
pub fn buttons<'a, Message: 'a>(items: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(super::dir::row(items).spacing(space::GAP).align_y(Center))
        .center_x(Fill)
        .into()
}

/// The body of a small confirmation: `body` under the header, `buttons` below it.
pub fn pad<'a, Message: 'a>(parts: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    container(column(parts).spacing(space::PAGE[1]))
        .padding(space::PAGE)
        .into()
}

/// `over` for content that is its own solid card and sizes itself (a sheet, a dialog):
/// the dim, the centring and the outside press are the same.
pub fn over_sized<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    card: impl Into<Element<'a, Message>>,
    close: Message,
) -> Element<'a, Message> {
    over_rising(base, card, close, 0.0)
}

/// `over_sized`, the card `rise` px lower than it will rest (it opens: the host lowers `rise` to
/// 0 over `motion::OPEN`; the dim is static, only the card's place redraws).
pub fn over_rising<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    card: impl Into<Element<'a, Message>>,
    close: Message,
    rise: f32,
) -> Element<'a, Message> {
    // (centred, then lowered: twice the rise as top padding moves the centre by the rise)
    let placed = container(opaque(card.into()))
        .padding(iced::Padding {
            top: 2.0 * rise,
            ..iced::Padding::ZERO
        })
        .width(Fill)
        .height(Fill)
        .center(Fill);
    stack![base, dim(close), placed].into()
}

/// The dim behind a dialog; a press on it sends `close` (mouse only: Esc is the host's). Its
/// colour is read when it is drawn, so a fade scope dims it by its opacity.
fn dim<'a, Message: Clone + 'a>(close: Message) -> Element<'a, Message> {
    dim_of(fixed::MODAL_DIM, close)
}

/// [`dim`] in `colour`.
fn dim_of<'a, Message: Clone + 'a>(colour: iced::Color, close: Message) -> Element<'a, Message> {
    mouse_area(
        container(iced::widget::Space::new())
            .width(Fill)
            .height(Fill)
            .style(move |_| container::Style {
                background: Some(super::fade::apply(colour).into()),
                ..container::Style::default()
            }),
    )
    .on_press(close) // mouse only: a press outside the card closes it (Esc is the host's)
    .into()
}

/// `layer` (a full-window dialog layer that dims nothing itself, as Settings' frame) over `base`
/// and a dim, both at `alpha` and the layer moved by `shift`: a dialog opening or closing
/// (`motion::DIALOG`; `docs/design/motion.md` §3: the dim fades with the same timing). At alpha 1
/// with no shift it is the plain stack: no wrapper, the goldens' path. `layer` is built inside
/// the fade scope (its text colours are chosen then). `inert`: a dialog already closed, only
/// fading out: its dim and layer take no click, key or focus.
pub fn layered<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    layer: impl FnOnce() -> Element<'a, Message>,
    close: Message,
    alpha: f32,
    shift: super::fade::Shift,
    inert: bool,
) -> Element<'a, Message> {
    layered_with(base, layer, close, alpha, shift, inert, false)
}

/// [`layered`] with what lies behind frosted (Settings: the focus is on the dialog, owner
/// 2026-12-15): the window is captured once when the dialog first draws (`glass::snapshot`, kept
/// while it is open, again only after a resize) and drawn blurred under the dim. Where there is
/// no glass it is the plain dim.
pub fn layered_blurred<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    layer: impl FnOnce() -> Element<'a, Message>,
    close: Message,
    alpha: f32,
    shift: super::fade::Shift,
    inert: bool,
) -> Element<'a, Message> {
    layered_with(base, layer, close, alpha, shift, inert, true)
}

fn layered_with<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    layer: impl FnOnce() -> Element<'a, Message>,
    close: Message,
    alpha: f32,
    shift: super::fade::Shift,
    inert: bool,
    blur: bool,
) -> Element<'a, Message> {
    // (the dim, and over a frosted window the veil under it; OLED dims it on to black)
    let dimmer = |close: Message| -> Element<'a, Message> {
        match blur {
            false => dim(close),
            // (the blurred page is dimmed lightly, with or without glass: it stays in view)
            true => stack![
                super::glass::veil(),
                // (OLED stays dark: black over the blur, then the full dim)
                match super::themes::oled() {
                    true => black_veil(),
                    false => iced::widget::Space::new().into(),
                },
                dim_of(
                    match super::themes::oled() {
                        true => fixed::MODAL_DIM,
                        false => fixed::MODAL_DIM_BLURRED,
                    },
                    close
                )
            ]
            .width(Fill)
            .height(Fill)
            .into(),
        }
    };
    if alpha >= 1.0 && shift == super::fade::Shift::NONE && !inert {
        return match blur {
            true => stack![base, super::glass::snapshot(stack![dimmer(close), layer()])].into(),
            false => stack![base, dimmer(close), layer()].into(),
        };
    }
    let fading: Element<'a, Message> = stack![
        super::fade::drawn(alpha, super::fade::Shift::NONE, dimmer(close)),
        // (the card is opaque after a third of the fade: the page is not seen through its words)
        super::fade::fade((alpha * 3.0).min(1.0), shift, layer)
    ]
    .width(Fill)
    .height(Fill)
    .into();
    let fading = match inert {
        true => super::context_menu::inert(fading),
        false => fading,
    };
    match blur {
        true => stack![base, super::glass::snapshot(fading)].into(),
        false => stack![base, fading].into(),
    }
}

/// OLED: the dim goes on to black (the blurred picture is a ghost of the page).
fn black_veil<'a, Message: 'a>() -> Element<'a, Message> {
    container(iced::widget::Space::new())
        .width(Fill)
        .height(Fill)
        .style(|_| container::Style {
            background: Some(super::fade::apply(fixed::MODAL_BLACK).into()),
            ..container::Style::default()
        })
        .into()
}

/// `over_sized` fading: the dim and the card at `alpha`, the card moved by `shift` (about the
/// window's centre it is centred on). `card` is built inside the fade scope.
pub fn over_fading<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    card: impl FnOnce() -> Element<'a, Message>,
    close: Message,
    alpha: f32,
    shift: super::fade::Shift,
    inert: bool,
) -> Element<'a, Message> {
    layered(
        base,
        || {
            container(opaque(card()))
                .width(Fill)
                .height(Fill)
                .center(Fill)
                .into()
        },
        close,
        alpha,
        shift,
        inert,
    )
}

/// `over_fading` with the card standing `lift` px above the window's bottom edge, centred left to
/// right (the delete card, `docs/specs/selection.md` AC-SEL-5: over the grid's action bar, not in
/// the middle of the photos).
pub fn over_fading_low<'a, Message: Clone + 'a>(
    base: Element<'a, Message>,
    card: impl FnOnce() -> Element<'a, Message>,
    close: Message,
    alpha: f32,
    shift: super::fade::Shift,
    inert: bool,
    lift: f32,
) -> Element<'a, Message> {
    layered(
        base,
        || {
            container(opaque(card()))
                .width(Fill)
                .height(Fill)
                .center_x(Fill)
                .align_bottom(Fill)
                .padding(iced::Padding {
                    bottom: lift,
                    ..iced::Padding::ZERO
                })
                .into()
        },
        close,
        alpha,
        shift,
        inert,
    )
}

#[cfg(test)]
#[path = "modal_tests.rs"]
mod tests;
