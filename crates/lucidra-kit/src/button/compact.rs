// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/button.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The compact buttons: round, spinning, accent, elevated.

use super::*;

/// A compact pill's height inside a style E segment (`.pl`).
pub const COMPACT_H: f32 = widget_e::PILL_H;

/// The compact pill (the bar's Search in browser, Copy text, Translate): a
/// 14 px glyph and an 11.5 px label (`label: None` = the glyph alone, narrow
/// screens), centred in `width` x `COMPACT_H`, radius 12. `.oc-btn`'s look:
/// `elevated` with its edge, lighter under the cursor, a 2 px inset edge while
/// pressed. `active` (the current choice) is `accent_soft` with `accent` text;
/// Tab's focus an `accent` edge; no `on_press` = dimmed, same size and place.
pub fn compact<'a, Message: Clone + 'a>(
    glyph: char,
    label: Option<&'a str>,
    width: f32,
    state: (bool, bool),
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let glyph = text(glyph)
        .font(crate::icon::FONT)
        .size(crate::scale::len(size::ICON_SMALL));
    compact_with(
        glyph.into(),
        label,
        (width, len(COMPACT_H)),
        state,
        on_press,
    )
}

/// The chat composer's round send / stop button (design `.send`): `side` px across, the accent
/// fill with an on-accent glyph while it can act (`on_press`), the `hover` fill with a muted glyph
/// while it cannot (`.send.dis`).
pub fn compact_round<'a, Message: Clone + 'a>(
    glyph: char,
    side: f32,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    use iced_button::Status;
    let live = on_press.is_some();
    let glyph = text(glyph)
        .font(crate::icon::FONT)
        .size(crate::scale::len(size::ICON_SMALL));
    crate::focus::press(
        iced_button(container(glyph).center(Fill))
            .width(side)
            .height(side)
            .padding(0)
            .style(move |_, status| {
                let (fill, ink) = match live {
                    true => (c().accent, crate::themes::on(c().accent)),
                    false => (c().hover, c().text_muted),
                };
                let fill = match status {
                    Status::Hovered | Status::Pressed if live => brighter(fill),
                    _ => fill,
                };
                iced_button::Style {
                    background: Some(fill.into()),
                    text_color: ink,
                    border: Border::default().rounded(radius::FULL),
                    ..iced_button::Style::default()
                }
            }),
        radius::FULL,
        on_press,
    )
    .into()
}

/// `compact` with the kit spinner (`spinner::spinner`, `turn` of the way
/// round; `still` = reduced motion) in its glyph's place: the pill's work
/// goes on (main mode's Copy text while the screen's text is read, #169).
pub fn compact_spinning<'a, Message: Clone + 'a>(
    (turn, still): (f32, bool),
    label: Option<&'a str>,
    width: f32,
    state: (bool, bool),
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let logo = crate::logo::logo(size::ICON_SMALL as u32);
    let glyph = crate::spinner::spinner(logo, size::ICON_SMALL, turn, still);
    compact_with(glyph, label, (width, len(COMPACT_H)), state, on_press)
}

pub(super) fn compact_with<'a, Message: Clone + 'a>(
    glyph: Element<'a, Message>,
    label: Option<&'a str>,
    (width, height): (f32, f32),
    (active, focused): (bool, bool),
    on_press: Option<Message>,
) -> Element<'a, Message> {
    use crate::tokens::{Role, space};
    use iced_button::Status;
    let live = on_press.is_some();
    let content = row![glyph]
        .push(label.map(|l| {
            text(l)
                .size(crate::text::size(Role::BAR_PILL))
                .font(crate::text::font(Role::BAR_PILL))
        }))
        .spacing(len(space::GAP))
        .align_y(Center);
    crate::focus::press(
        iced_button(container(content).center(Fill))
            .width(width)
            .height(height)
            .padding(0)
            .style(move |_, status| {
                let hot = live && matches!(status, Status::Hovered | Status::Pressed);
                let fill = match () {
                    _ if active && live => Some(c().accent_soft),
                    _ if hot => Some(c().hover),
                    _ => None,
                };
                let text_color = match () {
                    _ if !live => faded(c().text, 0.40),
                    _ if active => c().accent,
                    _ => c().text,
                };
                let (width, edge) = match () {
                    _ if live && status == Status::Pressed => (2.0, c().widget),
                    _ if focused => (1.0, c().accent),
                    _ => (0.0, Color::TRANSPARENT),
                };
                iced_button::Style {
                    background: fill.map(Into::into),
                    text_color,
                    border: Border::default()
                        .rounded(half(radius::FULL))
                        .width(width)
                        .color(edge),
                    ..iced_button::Style::default()
                }
            }),
        half(radius::FULL),
        on_press,
    )
    .into()
}

/// Compact label-sized accent CTA button (icon + label, 42 px high, 24 px side pad, 11 px corners).
pub fn compact_accent<'a, Message: Clone + 'a>(
    glyph_char: char,
    txt: &'a str,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    use crate::tokens::Role;
    use crate::tokens::button as tok;
    use iced_button::Status;
    let enabled = on_press.is_some();
    let inner = crate::dir_row![
        crate::icon::glyph(glyph_char, size::ICON_SMALL).color(themes::on_accent()),
        text(txt)
            .size(crate::text::size(Role::CONCARD_CTA))
            .font(crate::text::font(Role::CONCARD_CTA))
            .color(themes::on_accent()),
    ]
    .spacing(crate::tokens::space::GAP)
    .align_y(Center);
    crate::focus::press(
        iced_button(container(inner).center_y(Fill))
            .height(tok::COMPACT_ACCENT_H)
            .padding([0.0, tok::COMPACT_ACCENT_PAD_X])
            .style(move |_, status| {
                let hot = matches!(status, Status::Hovered | Status::Pressed);
                let bg = if !enabled {
                    faded(c().accent, 0.45)
                } else if hot {
                    crate::colour::mix(c().accent, Color::WHITE, tok::COMPACT_ACCENT_HOVER_MIX)
                } else {
                    c().accent
                };
                iced_button::Style {
                    background: Some(bg.into()),
                    text_color: themes::on_accent(),
                    border: Border::default().rounded(tok::COMPACT_ACCENT_RADIUS),
                    ..iced_button::Style::default()
                }
            }),
        tok::COMPACT_ACCENT_RADIUS,
        on_press,
    )
    .into()
}

/// Compact elevated action button (38 px high, 20 px side pad, 9 px corners, 1 px rim).
pub fn compact_elevated<'a, Message: Clone + 'a>(
    txt: &'a str,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    use crate::tokens::button as tok;
    use iced_button::Status;
    let enabled = on_press.is_some();
    crate::focus::press(
        iced_button(container(label(txt)).center_y(Fill))
            .height(tok::COMPACT_ELEVATED_H)
            .padding([0.0, tok::COMPACT_ELEVATED_PAD_X])
            .style(move |_, status| {
                let hot = matches!(status, Status::Hovered | Status::Pressed);
                let (bg, fg) = elevated_colours(hot, enabled);
                iced_button::Style {
                    background: Some(bg.into()),
                    text_color: fg,
                    border: Border::default()
                        .rounded(radius::CONTROL)
                        .width(1)
                        .color(c().rim),
                    ..iced_button::Style::default()
                }
            }),
        radius::CONTROL,
        on_press,
    )
    .into()
}
