// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/error_card.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The calm error card (an AI provider's error): a small icon in the danger
//! tone, a short plain headline, the cause small and muted (at most two lines;
//! "Show details" for the rest), then one fix button and, where it helps,
//! Retry. Only the icon is red; the text keeps the normal tokens.
use super::scale::{half, len};
use iced::widget::{column, container};
use iced::{Border, Center, Element, Fill};

use super::button::{Kind, button, label, regular};
use super::icon::{Icon, icon};
use super::text;
use super::themes::c;
use super::tokens::{Role, fixed, radius, size};

const PAD: f32 = 12.0;
/// Between the icon and the text.
const ICON_GAP: f32 = 10.0;
/// Between the headline, the detail and the buttons.
const STACK: f32 = 6.0;
/// Between the fix button and Retry.
const ACTIONS_GAP: f32 = 14.0;
/// The detail's line height (times its size).
const LINE: f32 = 1.5;
/// The detail shows this many lines until it is opened.
pub const LINES: usize = 2;

/// What the card says and offers.
pub struct ErrorCard<M> {
    /// The red sign at its start.
    pub mark: Icon,
    pub headline: String,
    /// What to do about it (F12): shown whole under the headline. With a hint
    /// the card is the one failure card: `detail` (the system's own text) is
    /// folded behind "Show details" next to the buttons. Empty: the AI chat's
    /// card, whose detail shows two lines until opened.
    pub hint: String,
    pub detail: String,
    /// The card's width (px), to clamp the detail to `LINES`.
    pub width: f32,
    /// The whole detail shows ("Show details" was clicked).
    pub open: bool,
    pub on_details: M,
    /// The kind's fix button (its label and message).
    pub fix: Option<(&'static str, M)>,
    /// A quiet Retry beside the fix (`None` when the fix is Retry itself).
    pub retry: Option<M>,
    /// The words on the card, in the app's language.
    pub words: Words,
}

/// "Show details", "Hide details" and "Retry".
#[derive(Debug, Clone, Copy)]
pub struct Words {
    pub show: &'static str,
    pub hide: &'static str,
    pub retry: &'static str,
}

/// The detail cut to `LINES` lines with "…" at `width` px, or `None` when it fits.
pub fn clamp(detail: &str, width: f32) -> Option<String> {
    let (size, font) = (super::text::size(Role::NOTE), text::font(Role::NOTE));
    let fits = |s: &str| text::lines(s, size, font, width) <= LINES;
    if fits(detail) {
        return None;
    }
    let chars: Vec<char> = detail.chars().collect();
    let cut = |n: usize| format!("{}…", chars[..n].iter().collect::<String>().trim_end());
    // the longest start that fits, by halving (shaping is the cost)
    let (mut lo, mut hi) = (0, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        match fits(&cut(mid)) {
            true => lo = mid,
            false => hi = mid - 1,
        }
    }
    Some(cut(lo))
}

/// The detail's width inside a card `width` px wide.
fn detail_width(width: f32) -> f32 {
    (width - 2.0 * len(PAD) - len(size::ICON) - len(ICON_GAP)).max(1.0)
}

/// The provider's own message, as received: its lines start where its own
/// content does (an English message stays left to right in an Arabic card).
fn detail_text<'a, M: 'a>(detail: String) -> Element<'a, M> {
    let start = super::dir::content_start(&detail);
    text::own(Role::NOTE, detail)
        .color(c().text_muted)
        .line_height(LINE)
        .width(Fill)
        .align_x(start)
        .into()
}

pub fn error_card<'a, M: Clone + 'a>(card: ErrorCard<M>) -> Element<'a, M> {
    let headline = text::text(Role::ROW_TITLE, card.headline);
    let mut body = column![headline]
        .spacing(len(STACK))
        .width(Fill)
        .align_x(super::dir::start());
    let folded = !card.hint.is_empty();
    let word = match card.open {
        true => card.words.hide,
        false => card.words.show,
    };
    let mut toggle = None;
    if folded {
        body = body.push(detail_text(card.hint));
        if !card.detail.is_empty() {
            toggle = Some(button(label(word), Kind::Quiet, Some(card.on_details)));
        }
    } else if !card.detail.is_empty() {
        let short = (!card.open)
            .then(|| clamp(&card.detail, detail_width(card.width)))
            .flatten();
        let long = card.open || short.is_some();
        let shown: Element<'a, M> = match short {
            Some(short) => detail_text(short),
            None => detail_text(card.detail.clone()),
        };
        body = body.push(shown);
        if long {
            body = body.push(button(label(word), Kind::Quiet, Some(card.on_details)));
        }
    }
    let mut actions = super::dir::row([])
        .spacing(len(ACTIONS_GAP))
        .align_y(Center);
    if let Some((name, msg)) = card.fix {
        actions = actions.push(regular(name, false, Some(msg)));
    }
    if let Some(retry) = card.retry {
        actions = actions.push(button(label(card.words.retry), Kind::Quiet, Some(retry)));
    }
    if let Some(toggle) = toggle {
        actions = actions.push(toggle);
    }
    body = body.push(container(actions).padding([len(4.0), 0.0]));
    if folded && card.open && !card.detail.is_empty() {
        body = body.push(
            container(
                text::own(Role::NOTE, card.detail)
                    .font(super::text::mono(iced::font::Weight::Normal))
                    .color(c().text_muted)
                    .width(Fill),
            )
            .padding([len(6.0), len(8.0)])
            .width(Fill)
            .style(|_| container::Style {
                background: Some(c().track.into()),
                border: Border::default().rounded(half(radius::TRACK)),
                ..container::Style::default()
            }),
        );
    }
    let mark = container(icon(card.mark, size::ICON).color(fixed::DANGER)).padding([len(1.0), 0.0]);
    container(crate::dir_row![mark, body].spacing(len(ICON_GAP)))
        .padding(len(PAD))
        .width(Fill)
        .style(|_| container::Style {
            background: Some(c().card_idle.into()),
            border: Border::default().rounded(half(radius::CARD)),
            ..container::Style::default()
        })
        .into()
}

#[cfg(test)]
#[path = "error_card_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "error_card_f12_tests.rs"]
mod f12_tests;
