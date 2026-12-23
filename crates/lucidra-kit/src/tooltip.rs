// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/tooltip.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! A control's name and, when it adds something, a visible tooltip: the
//! design's are native `title`s (DESIGN_BEHAVIOR §2, "Tooltips"), drawn here
//! as the one hint pill (`surface::hint`) beside the control.
use iced::Element;
use iced::widget::tooltip::Position;

/// The pill's distance from its control.
const GAP: f32 = 10.0;
/// The pill's least distance from the window's edge: iced snaps a tooltip
/// to the window, flush against its edge, where the window's own border and
/// rounding cut it; a clear margin keeps it whole.
const EDGE: f32 = 8.0;

/// How long the pointer rests on a control before its tooltip shows (AC-UXF-7): a pass over a
/// row of buttons shows nothing.
// ponytail: a fixed 500 ms; the spec's 60 ms for the next neighbour needs state iced's tooltip
// does not keep (sequential reveal) - add it with the motion system.
// motion-lively: move to motion.rs
pub const DELAY: std::time::Duration = crate::motion::TOOLTIP_DELAY;

/// Why a control shows a visible tooltip at all. A tooltip that only repeats
/// what the control already says is noise, so these are the only three reasons.
#[derive(Debug, Clone, Copy)]
pub enum Why<'a> {
    /// Nothing but a glyph on it: the label is its only name.
    Icon,
    /// The shortcut is not written on the control: "Label · Ctrl+C".
    Keys(&'a str),
    /// Its text is cut short: the tooltip is the whole text.
    Cut(&'a str),
    /// It is a drag handle and nothing on it says so (Snip's size chip).
    Drag,
}

/// A control's accessible name (screen readers, automation, the unique-label
/// test) with a visible tooltip for one of the `Why` reasons.
pub fn hint<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    why: Why<'a>,
    side: Position,
) -> Element<'a, Message> {
    hint_if(true, content, label, why, side)
}

/// `hint` that shows its tooltip only while `show` (else its pill is nothing): the widget tree
/// is the same either way, so a control that loses its tooltip for a while (a sidebar moving, a
/// rail opening into labelled rows) keeps its state and focus.
pub fn hint_if<'a, Message: 'a>(
    show: bool,
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    why: Why<'a>,
    side: Position,
) -> Element<'a, Message> {
    #[cfg_attr(not(test), allow(unused_mut))]
    let mut content = content.into();
    let shown = match why {
        Why::Icon | Why::Drag => label.to_string(),
        Why::Keys(keys) => format!("{label} · {keys}"),
        Why::Cut(full) => full.to_string(),
    };
    #[cfg(test)]
    if show {
        tests_support::record_shown(&mut content, label, why, &shown);
    }
    pilled(content, show.then_some(shown), side)
}

/// Controls everyone knows by their glyph alone (design spec §1.4, owner 2026-12-07): close ×,
/// back / forward, play / pause, previous / next, zoom ±. They get no visible tooltip, not even
/// one with a shortcut: their name stays their accessible name (`tip`).
// ponytail: decided by the glyph alone; a control that shows a familiar glyph for an unusual
// action would need its own flag on `Action`.
pub fn familiar(icon: super::icon::Icon) -> bool {
    use super::icon::Icon::*;
    matches!(
        icon,
        Close
            | Minimise
            | Maximise
            | Restore
            | Back
            | Forward
            | ChevronLeft
            | ChevronRight
            | Play
            | Pause
            | SkipBack
            | SkipForward
            | ZoomIn
            | ZoomOut
    )
}

/// `hint` for a control showing `icon`: none visible when the glyph is `familiar`, only its
/// accessible name.
pub fn hint_for<'a, Message: 'a>(
    icon: super::icon::Icon,
    content: impl Into<Element<'a, Message>>,
    label: &'a str,
    why: Why<'a>,
    side: Position,
) -> Element<'a, Message> {
    match familiar(icon) {
        true => tip(content, label, side),
        false => hint(content, label, why, side),
    }
}

/// `content` whose text is cut short, with `full` (the whole text) as the
/// visible tooltip above it: a `Why::Cut` for a row whose text isn't a
/// control name of its own (a list's options).
pub fn cut<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    full: String,
) -> Element<'a, Message> {
    shown(content, full, Position::Top)
}

/// `content` with a visible tooltip of `text` (made when drawn: a status that changes) on `side`.
pub fn shown<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    text: String,
    side: Position,
) -> Element<'a, Message> {
    shown_if(true, content, text, side)
}

/// [`shown`] only while `show` (the widget tree is the same either way, as [`hint_if`]'s).
pub fn shown_if<'a, Message: 'a>(
    show: bool,
    content: impl Into<Element<'a, Message>>,
    text: String,
    side: Position,
) -> Element<'a, Message> {
    pilled(content, show.then_some(text), side)
}

/// `content` with the tooltip pill of `text` on `side` (none: an empty pill, nothing drawn).
pub(crate) fn pilled<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    text: Option<String>,
    side: Position,
) -> Element<'a, Message> {
    let pill: Element<'a, Message> = match text {
        Some(text) => iced::widget::container(super::surface::tooltip_pill(text))
            .padding(EDGE)
            .into(),
        None => iced::widget::Space::new().into(),
    };
    iced::widget::tooltip(
        super::anim::hint::host(content),
        super::anim::hint::pill(pill),
        side,
    )
    .gap(GAP - EDGE)
    .delay(DELAY)
    .into()
}

/// A control's accessible name (iced has no a11y tree): what automation calls it,
/// and what the test registry checks is unique per screen. It shows NO tooltip,
/// since the control's own text says it; `hint` is for icon-only, cut or
/// shortcut-carrying controls. `side` stays so a call can become a `hint` in place.
pub fn tip<'a, Message: 'a>(
    content: impl Into<Element<'a, Message>>,
    label: impl AsRef<str>,
    _side: Position,
) -> Element<'a, Message> {
    #[cfg(test)]
    TIPS.with(|t| t.borrow_mut().push(label.as_ref().to_string()));
    #[cfg(not(test))]
    let _ = label;
    content.into()
}

#[cfg(test)]
#[path = "tooltip_tests.rs"]
mod tests;

#[cfg(test)]
thread_local! {
    pub static TIPS: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Every visible tooltip built (its text, why, and the texts its control shows).
    pub static SHOWN: std::cell::RefCell<Vec<tests_support::Shown>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The tooltip policy as a test: what a screen's visible tooltips say must add
/// something to what their controls already show.
#[cfg(test)]
#[path = "tooltip_support_tests.rs"]
pub mod tests_support;
