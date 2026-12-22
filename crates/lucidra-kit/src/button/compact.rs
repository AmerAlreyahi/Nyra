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
