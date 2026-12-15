// SPDX-License-Identifier: GPL-3.0-or-later
//! What the search box holds (AC-MF-2): plain words, or a typed token in the making
//! (`artist:Alan`). A token is made by Enter (or a suggestion's press); an unknown key
//! (`http:`) is plain text, never an error.
use super::Field;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typed<'a> {
    /// Plain words: they search names.
    Words(&'a str),
    /// A known key and what follows it (quotes taken off, blanks trimmed).
    Token(Field, &'a str),
}

/// Reads the box's text.
pub fn parse_draft(draft: &str) -> Typed<'_> {
    if let Some((key, rest)) = draft.trim_start().split_once(':')
        && let Some(field) = Field::of_key(key)
    {
        return Typed::Token(field, rest.trim().trim_matches('"').trim());
    }
    Typed::Words(draft.trim())
}

#[cfg(test)]
#[path = "token_tests.rs"]
mod tests;
