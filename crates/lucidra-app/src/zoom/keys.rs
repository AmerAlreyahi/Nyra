// SPDX-License-Identifier: GPL-3.0-or-later
//! The zoom shortcuts (docs/specs/timeline-zoom.md AC-TZ-1): Ctrl `=` / `+` bigger, Ctrl `-`
//! smaller, Ctrl `0` back to Medium. The same keys in Arabic; the layout mirrors, the keys do not.
use iced::keyboard::Modifiers;

/// One zoom request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Bigger,
    Smaller,
    Reset,
}

/// The step a key press asks for (`key`: the character the layout produced).
pub fn step_of(key: &str, modifiers: Modifiers) -> Option<Step> {
    if !modifiers.command() || modifiers.alt() {
        return None;
    }
    match key {
        "=" | "+" => Some(Step::Bigger),
        "-" | "_" => Some(Step::Smaller),
        "0" => Some(Step::Reset),
        _ => None,
    }
}
