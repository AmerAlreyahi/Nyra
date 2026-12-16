// SPDX-License-Identifier: GPL-3.0-or-later
//! A year pick: one year (`1994`) or a range (`1990-1999`, `1990..1999`, `1990-` from, `-1999`
//! up to), as typed or ticked. Anything else is no year: it matches nothing.

/// An inclusive span of years.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: u16,
    pub to: u16,
}

impl Span {
    /// The span `text` names, if it names one (a reversed range is turned round).
    pub fn parse(text: &str) -> Option<Span> {
        let text = text.trim();
        let year = |t: &str| {
            t.trim()
                .parse::<u16>()
                .ok()
                .filter(|y| (1..=9999).contains(y))
        };
        let (a, b) = match text.split_once("..").or_else(|| text.split_once('-')) {
            Some((a, b)) => (a.trim(), b.trim()),
            None => {
                let y = year(text)?;
                return Some(Span { from: y, to: y });
            }
        };
        let (from, to) = match (a.is_empty(), b.is_empty()) {
            (true, true) => return None,
            (false, true) => (year(a)?, 9999),
            (true, false) => (1, year(b)?),
            (false, false) => (year(a)?, year(b)?),
        };
        Some(Span {
            from: from.min(to),
            to: from.max(to),
        })
    }

    /// A song of `year` (0: none) is in the span.
    pub fn has(self, year: u16) -> bool {
        year != 0 && (self.from..=self.to).contains(&year)
    }
}

#[cfg(test)]
#[path = "years_tests.rs"]
mod tests;
