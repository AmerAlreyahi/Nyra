// SPDX-License-Identifier: GPL-3.0-or-later
//! Natural sort (AC-VIEW-2): `IMG_2` before `IMG_10`, as file managers sort. Runs of digits
//! compare as numbers (any length: no overflow), the rest case-insensitively by code point;
//! equal keys fall back to the exact name so the order is total and stable.
use std::cmp::Ordering;

/// One run of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part {
    /// Digits without their leading zeros, and how many zeros there were (`007` after `7`).
    Number(String, usize),
    Text(String),
}

impl Ord for Part {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Part::Number(a, za), Part::Number(b, zb)) => a
                .len()
                .cmp(&b.len())
                .then_with(|| a.cmp(b))
                .then_with(|| za.cmp(zb)),
            // a number sorts before text at the same place (`2.jpg` before `a.jpg`)
            (Part::Number(..), Part::Text(_)) => Ordering::Less,
            (Part::Text(_), Part::Number(..)) => Ordering::Greater,
            (Part::Text(a), Part::Text(b)) => a.cmp(b),
        }
    }
}

impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The sort key of a name: compute once per name (`sort_by_cached_key`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    parts: Vec<Part>,
    exact: String,
}

impl Ord for Key {
    fn cmp(&self, other: &Self) -> Ordering {
        self.parts
            .cmp(&other.parts)
            .then_with(|| self.exact.cmp(&other.exact))
    }
}

impl PartialOrd for Key {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The natural sort key of `name`.
pub fn key(name: &str) -> Key {
    let mut parts = Vec::new();
    let mut digits = String::new();
    let mut text = String::new();
    let flush_digits = |digits: &mut String, parts: &mut Vec<Part>| {
        if !digits.is_empty() {
            let trimmed = digits.trim_start_matches('0');
            let zeros = digits.len() - trimmed.len();
            parts.push(Part::Number(trimmed.to_string(), zeros));
            digits.clear();
        }
    };
    for ch in name.chars() {
        if ch.is_ascii_digit() {
            if !text.is_empty() {
                parts.push(Part::Text(std::mem::take(&mut text)));
            }
            digits.push(ch);
        } else {
            flush_digits(&mut digits, &mut parts);
            text.extend(ch.to_lowercase());
        }
    }
    flush_digits(&mut digits, &mut parts);
    if !text.is_empty() {
        parts.push(Part::Text(text));
    }
    Key {
        parts,
        exact: name.to_string(),
    }
}

/// Compares two names naturally.
pub fn cmp(a: &str, b: &str) -> Ordering {
    key(a).cmp(&key(b))
}

#[cfg(test)]
#[path = "natural_tests.rs"]
mod tests;
