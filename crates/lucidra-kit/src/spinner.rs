// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/spinner.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The one loading mark (`UI.LogoSpinner`): the logo stays still and pulses,
//! its opacity easing (a plain sine, no scale, no overshoot) between `DIM` and
//! 1 once every `TURN`, at any size; reduced motion = the logo at full
//! opacity. No generic spinner or AI glyph. `turn` (0..1 of a turn) comes from the caller's frame clock, so
//! nothing here reads a clock; only the logo's opacity changes between frames.
use std::time::Duration;

use iced::border::Radius;
use iced::widget::{container, image};
use iced::{Center, Element, Fill};

use super::text::sub;
use super::themes::c;
use super::tokens::{Role, radius, size};

/// The logo's lowest opacity in the pulse.
pub const DIM: f32 = 0.45;

/// One pulse of the logo (`logoSpinnerDuration`).
pub const TURN: Duration = super::motion::SPIN;

/// The chat's thinking row's logo (`LogoSpinner(16)`).
const THINKING: f32 = size::ICON;
/// The thinking row's padding (`px-3 py-2`).
const ROW_PAD: [f32; 2] = [8.0, 12.0];
/// Between the logo and the label (`gap-2`).
const ROW_GAP: f32 = 8.0;

/// How far through its turn the logo is `elapsed` after it began (linear).
pub fn turn(elapsed: Duration) -> f32 {
    super::motion::spin(elapsed)
}

/// The logo's opacity `turn` of the way through a pulse: full at 0, `DIM` at
/// half, a sine between (never outside `DIM..=1`); `still` (reduced motion) or Saver mode
/// (`motion::loops()` off): full, whatever `turn` is.
pub fn opacity(turn: f32, still: bool) -> f32 {
    if still || !super::motion::loops() {
        return 1.0;
    }
    super::motion::pulse(turn, DIM)
}

/// The logo `px` square, `turn` of the way through a pulse; `still`: full opacity.
pub fn spinner<'a, Message: 'a>(
    logo: image::Handle,
    px: f32,
    turn: f32,
    still: bool,
) -> Element<'a, Message> {
    super::fade::picture(logo)
        .width(px)
        .height(px)
        .opacity(opacity(turn, still) * super::fade::alpha())
        .into()
}

/// The AI chat's thinking row (`renderAiThinkingHtml`): the 16 px spinner and
/// `label` (12 px `text_sub`) on `hover`, radius 12.
pub fn thinking<'a, Message: 'a>(
    logo: image::Handle,
    turn: f32,
    still: bool,
    label: &'a str,
) -> Element<'a, Message> {
    container(
        crate::dir_row![spinner(logo, THINKING, turn, still), sub(Role::NOTE, label)]
            .spacing(ROW_GAP)
            .align_y(Center),
    )
    .padding(ROW_PAD)
    .width(Fill)
    .style(|_| container::Style {
        background: Some(c().hover.into()),
        border: iced::Border {
            radius: Radius::new(radius::CARD),
            ..iced::Border::default()
        },
        ..container::Style::default()
    })
    .into()
}

#[cfg(test)]
#[path = "spinner_tests.rs"]
mod tests;
