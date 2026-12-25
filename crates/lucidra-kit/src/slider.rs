// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/slider.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A whole number dragged along a rail (the custom look's glow and dim; the
//! design has no slider): a 4 px rail, `accent` up to the value and `track`
//! after it, a 14 px round `text` handle (`accent` while held or under the
//! cursor), the value in mono `text_sub` at the right. As wide as a settings row's control column.
use std::ops::RangeInclusive;

use iced::widget::slider::{self as rail, Handle, HandleShape, Rail};
use iced::widget::{container, text};
use iced::{Border, Center, Color, Element};

use super::text::font;
use super::themes::{c, control};
use super::tokens::{Role, radius, size, space};

const RAIL: f32 = 4.0;
const HANDLE: f32 = 7.0;
/// The value's column ("100 %").
const VALUE: f32 = 44.0;

pub fn slider<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    unit: &'a str,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    let role = Role::KEYCAP;
    crate::dir_row![
        line(range, value, false, on_change),
        text(format!("{value}{unit}"))
            .size(super::text::size(role))
            .font(font(role))
            .color(c().text_sub)
            .width(VALUE)
            .align_x(super::dir::end()),
    ]
    .spacing(space::GAP)
    .width(size::CONTROL_COLUMN)
    .align_y(Center)
    .into()
}

/// The rail alone, `width` across (Snip's toolbar panels: the value shows
/// in the panel's row); `dim`: faded (Auto decides; dragging it still works).
pub fn bare<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    width: f32,
    dim: bool,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    container(line(range, value, dim, on_change))
        .width(width)
        .into()
}

/// The rail alone with no knob, filled in `text_sub` (the docked player's volume, canvas
/// `LibraryMusic.dc.html`); dragging and the arrows still set it.
pub fn plain<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    width: f32,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    container(line_with(range, value, false, true, control(), on_change))
        .width(width)
        .into()
}

/// [`bare`] over a film: the part above the value is as bright as the seek bar's
/// (`player::BRIGHT_ALPHA`), or it is lost on the glass.
pub fn bright<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    width: f32,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    let rest = super::button::faded(c().text, super::tokens::player::BRIGHT_ALPHA);
    container(line_with(range, value, false, false, rest, on_change))
        .width(width)
        .into()
}

fn line<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    dim: bool,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    line_with(range, value, dim, false, control(), on_change)
}

fn line_with<'a, Message: Clone + 'a>(
    range: RangeInclusive<u8>,
    value: u8,
    dim: bool,
    plain: bool,
    rest: Color,
    on_change: impl Fn(u8) -> Message + 'a,
) -> Element<'a, Message> {
    let alpha = if dim { 0.45 } else { 1.0 };
    let fade = move |colour: Color| super::button::faded(colour, alpha);
    // right to left: the least at the right, filled from the right (the
    // rail runs mirrored: its value is the distance from the other end)
    let rtl = super::dir::rtl();
    let (lo, hi) = (*range.start(), *range.end());
    let flip = move |v: u8| match rtl {
        true => hi - (v - lo),
        false => v,
    };
    let fill = match plain {
        true => Color {
            a: 1.0,
            ..c().text_sub
        },
        false => c().accent,
    };
    let filled = (fade(fill).into(), rest.into());
    let backgrounds = match rtl {
        true => (filled.1, filled.0),
        false => filled,
    };
    let on_change = std::rc::Rc::new(on_change);
    let step = on_change.clone();
    let rail = rail::Slider::new(range, flip(value), move |v| on_change(flip(v))).style(
        move |_, status| rail::Style {
            rail: Rail {
                backgrounds,

                width: RAIL,
                border: Border::default().rounded(radius::FULL),
            },
            handle: Handle {
                shape: HandleShape::Circle {
                    radius: if plain { 0.0 } else { HANDLE },
                },
                background: fade(match status {
                    rail::Status::Active => c().text,
                    _ => c().accent,
                })
                .into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        },
    );
    // the arrows: one more / less (left is more right to left, as the rail runs)
    super::focus::stop(rail, radius::FULL, None)
        .up_is_on()
        .steps(move |s| {
            let to = match s {
                super::focus::Step::On => value.checked_add(1).filter(|v| *v <= hi)?,
                super::focus::Step::Back => value.checked_sub(1).filter(|v| *v >= lo)?,
            };
            Some(step(to))
        })
        .into()
}

/// How far `value` is along −`max`..=`max` (0..=1).
fn along(value: i8, max: i8) -> f32 {
    let max = f32::from(max.max(1));
    ((f32::from(value) + max) / (2.0 * max)).clamp(0.0, 1.0)
}

/// A rail whose accent runs from its middle to the handle: the parts before and after the handle (at `at`
/// along the rail, which runs towards `angle`).
fn from_middle(at: f32, angle: f32) -> (iced::Background, iced::Background) {
    let rest = super::button::faded(c().text, super::tokens::player::BRIGHT_ALPHA);
    let accent = c().accent;
    // (`first` up to `turn` of the part, `then` from there on)
    let part = |turn: f32, first: Color, then: Color| {
        let turn = turn.clamp(0.0, 1.0);
        iced::gradient::Linear::new(iced::Radians(angle))
            .add_stop(0.0, first)
            .add_stop(turn, first)
            .add_stop((turn + 0.001).min(1.0), then)
            .add_stop(1.0, then)
            .into()
    };
    match at {
        a if a > 0.501 => (part(0.5 / a, rest, accent), rest.into()),
        a if a < 0.499 => (rest.into(), part((0.5 - a) / (1.0 - a), accent, rest)),
        _ => (rest.into(), rest.into()),
    }
}

fn knob(status: rail::Status) -> Handle {
    Handle {
        shape: HandleShape::Circle { radius: HANDLE },
        background: match status {
            rail::Status::Active => c().text,
            _ => c().accent,
        }
        .into(),
        border_width: 0.0,
        border_color: Color::TRANSPARENT,
    }
}

/// The arrows on a −`max`..=`max` slider: one more, one less.
fn stepped(value: i8, max: i8, s: super::focus::Step) -> Option<i8> {
    let to = match s {
        super::focus::Step::On => value.checked_add(1)?,
        super::focus::Step::Back => value.checked_sub(1)?,
    };
    (-max..=max).contains(&to).then_some(to)
}

/// −`max`..=`max` over a film, 0 in the middle, filled from there (a film's brightness).
pub fn centred<'a, Message: Clone + 'a>(
    max: i8,
    value: i8,
    width: f32,
    on_change: impl Fn(i8) -> Message + 'a,
) -> Element<'a, Message> {
    // (right to left the rail runs mirrored, as `line_with`'s)
    let turn = if super::dir::rtl() { -1.0 } else { 1.0 };
    let shown = f32::from(value) * turn;
    let backgrounds = from_middle(along(shown as i8, max), std::f32::consts::FRAC_PI_2);
    let on_change = std::rc::Rc::new(on_change);
    let step = on_change.clone();
    let line = rail::Slider::new(-f32::from(max)..=f32::from(max), shown, move |v| {
        on_change((v * turn).round() as i8)
    })
    .step(1.0_f32)
    .style(move |_, status| rail::Style {
        rail: Rail {
            backgrounds,
            width: RAIL,
            border: Border::default().rounded(radius::FULL),
        },
        handle: knob(status),
    });
    let line = super::focus::stop(line, radius::FULL, None)
        .up_is_on()
        .steps(move |s| Some(step(stepped(value, max, s)?)));
    container(line).width(width).into()
}

/// [`centred`], upright (a band of the equaliser): up is more.
pub fn band<'a, Message: Clone + 'a>(
    max: i8,
    value: i8,
    height: f32,
    on_change: impl Fn(i8) -> Message + 'a,
) -> Element<'a, Message> {
    let on_change = std::rc::Rc::new(on_change);
    let step = on_change.clone();
    // (iced draws the part above the handle second, the one below first; the rail runs upward)
    let (below, above) = from_middle(along(value, max), 0.0);
    let line = iced::widget::vertical_slider(
        -f32::from(max)..=f32::from(max),
        f32::from(value),
        move |v| on_change(v.round() as i8),
    )
    .step(1.0)
    .height(height)
    .width(2.0 * HANDLE)
    .style(move |_, status| rail::Style {
        rail: Rail {
            backgrounds: (below, above),
            width: RAIL,
            border: Border::default().rounded(radius::FULL),
        },
        handle: knob(status),
    });
    super::focus::stop(line, radius::FULL, None)
        .up_is_on()
        .steps(move |s| Some(step(stepped(value, max, s)?)))
        .into()
}

#[cfg(test)]
#[path = "slider_tests.rs"]
mod tests;
