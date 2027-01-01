// SPDX-License-Identifier: GPL-3.0-or-later
//! Go to a time (docs/specs/player-features.md AC-PF-17): the controls' clock is a field, the seek
//! bar's preview shows the place it names, Enter goes there.

use super::*;

/// The field in the controls.
pub const FIELD: &str = "player-go-to";
/// "123:45:67" and some room: a longer text names no place in a film.
const LONGEST: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoTo {
    /// The clock was pressed, or Ctrl+T.
    Open,
    Typed(String),
    /// Enter.
    Go,
    /// Esc, or a press elsewhere.
    Leave,
}

/// What can be typed: figures (Arabic ones too, as their Latin ones) and colons.
pub(super) fn figures(typed: &str) -> String {
    typed
        .chars()
        .filter_map(|ch| match ch {
            '0'..='9' | ':' => Some(ch),
            '\u{660}'..='\u{669}' => char::from_digit(ch as u32 - 0x660, 10),
            '\u{6f0}'..='\u{6f9}' => char::from_digit(ch as u32 - 0x6f0, 10),
            '.' | ';' | '\u{61b}' | '\u{66b}' => Some(':'),
            _ => None,
        })
        .take(LONGEST)
        .collect()
}

/// The time `typed` names (s). With colons as written ("83:20" is 83 minutes); figures alone fill
/// from the end in pairs, as on a microwave oven ("130" is 1:30), and one or two are seconds.
pub fn parse(typed: &str) -> Option<f64> {
    let typed = figures(typed);
    if !typed.contains(|ch: char| ch.is_ascii_digit()) {
        return None;
    }
    let number = |part: &str| match part {
        "" => Some(0), // ("1:" on the way to "1:30")
        part => part.parse::<u64>().ok(),
    };
    let parts: Vec<u64> = match typed.contains(':') {
        true => typed.split(':').map(number).collect::<Option<_>>()?,
        false => {
            let n = number(&typed)?;
            vec![n / 10_000, n / 100 % 100, n % 100]
        }
    };
    (parts.len() <= 3).then(|| parts.iter().fold(0, |all, part| all * 60 + part) as f64)
}

impl Video {
    /// The place the field names, inside the film.
    fn named(&self) -> Option<f64> {
        let at = parse(self.goto.as_ref()?)?;
        Some(at.min(self.duration?))
    }

    pub(super) fn go_to(&mut self, msg: GoTo) -> Task<Msg> {
        match msg {
            GoTo::Open => {
                let Some(d) = self.duration.filter(|d| *d > 0.0) else {
                    return Task::none(); // (a live link has no places)
                };
                if !self.covers() || !self.playable() {
                    return Task::none();
                }
                self.menu = None;
                self.show_chrome();
                let now = self.position_now() as f32;
                self.goto = Some(lucidra_kit::scrubber::timecode(now, d as f32));
                Task::batch([
                    iced::widget::operation::focus(FIELD),
                    iced::widget::operation::select_all(FIELD),
                ])
            }
            GoTo::Typed(text) if self.goto.is_some() => {
                self.goto = Some(figures(&text));
                self.hover = self.named().map(|at| at as f32);
                self.seek_hover(self.hover)
            }
            GoTo::Typed(_) => Task::none(),
            GoTo::Go => {
                let at = self.named();
                let task = self.go_to(GoTo::Leave);
                if let Some(at) = at {
                    self.resume = None;
                    self.seek_to(at, true);
                }
                task
            }
            GoTo::Leave => {
                if self.goto.take().is_none() {
                    return Task::none();
                }
                self.hover = None;
                self.touch();
                self.seek_hover(None)
            }
        }
    }
}

#[cfg(test)]
#[path = "goto_tests.rs"]
mod tests;
