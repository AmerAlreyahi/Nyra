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
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut v: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        v.sort_by_cached_key(|n| key(n));
        v
    }

    #[test]
    fn ac_view_2_numbers_sort_by_value() {
        assert_eq!(
            sorted(&["IMG_10.jpg", "IMG_2.jpg", "IMG_1.jpg", "IMG_100.jpg"]),
            ["IMG_1.jpg", "IMG_2.jpg", "IMG_10.jpg", "IMG_100.jpg"]
        );
    }

    #[test]
    fn ac_view_2_case_does_not_matter_but_the_order_is_total() {
        assert_eq!(cmp("a.jpg", "B.jpg"), Ordering::Less);
        assert_eq!(cmp("b.jpg", "A.jpg"), Ordering::Greater);
        // same letters, different case: a stable, total order
        assert_ne!(cmp("a.jpg", "A.jpg"), Ordering::Equal);
        assert_eq!(cmp("a.jpg", "a.jpg"), Ordering::Equal);
    }

    #[test]
    fn ac_view_2_leading_zeros_and_huge_numbers() {
        assert_eq!(
            sorted(&["x007", "x7", "x10", "x99999999999999999999999", "x0"]),
            ["x0", "x7", "x007", "x10", "x99999999999999999999999"]
        );
    }

    #[test]
    fn ac_view_2_numbers_before_text_and_arabic_names() {
        assert_eq!(
            sorted(&["b.png", "2.png", "صورة 10.png", "صورة 9.png", "a.png"]),
            ["2.png", "a.png", "b.png", "صورة 9.png", "صورة 10.png"]
        );
    }
}
