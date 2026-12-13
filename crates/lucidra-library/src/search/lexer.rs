// SPDX-License-Identifier: GPL-3.0-or-later
//! The query text split into terms (AC-SR-4): `-` negation, `key:value`, quotes, `OR`. Total: any
//! text lexes (control characters and direction marks are blanks; an unterminated quote runs to
//! the end), and the work is bounded ([`MAX_CHARS`], [`MAX_TERMS`]).

/// The most characters read from a query (a 10 KB paste is cut here).
pub const MAX_CHARS: usize = 1024;
/// The most terms kept.
pub const MAX_TERMS: usize = 24;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Or,
    Term(Term),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
    pub neg: bool,
    /// Lower-case token name (`year` of `year:2024`).
    pub key: Option<String>,
    pub value: String,
    pub quoted: bool,
}

/// Characters that read as a space: controls (NUL, tabs) and the invisible direction and
/// zero-width marks a right-to-left keyboard can leave in the text.
fn blank(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

pub fn lex(input: &str) -> Vec<Tok> {
    let chars: Vec<char> = input.chars().take(MAX_CHARS).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() && out.len() < MAX_TERMS {
        if blank(chars[i]) {
            i += 1;
            continue;
        }
        let neg = chars[i] == '-' && chars.get(i + 1).is_some_and(|c| !blank(*c));
        if neg {
            i += 1;
        }
        let (mut word, mut quoted, mut phrase) = (String::new(), false, false);
        // a quote that opens the term, or follows `key:`
        while i < chars.len() && !blank(chars[i]) {
            if chars[i] == '"' && (word.is_empty() || (word.ends_with(':') && !quoted)) {
                phrase = word.is_empty();
                quoted = true;
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    word.push(if blank(chars[i]) { ' ' } else { chars[i] });
                    i += 1;
                }
                i += 1; // the closing quote
                break;
            }
            word.push(chars[i]);
            i += 1;
        }
        out.push(split(word, neg, quoted, phrase));
    }
    out
}

/// `key:value`, a bare word, a quoted phrase (`phrase`: never a token) or `OR`.
fn split(word: String, neg: bool, quoted: bool, phrase: bool) -> Tok {
    if !neg && !quoted && word == "OR" {
        return Tok::Or;
    }
    if !phrase
        && let Some((k, v)) = word.split_once(':')
        && (1..=8).contains(&k.len())
        && k.chars().all(|c| c.is_ascii_alphabetic())
        && !(v.is_empty() && !quoted)
    {
        return Tok::Term(Term {
            neg,
            key: Some(k.to_ascii_lowercase()),
            value: v.trim().to_string(),
            quoted,
        });
    }
    Tok::Term(Term {
        neg,
        key: None,
        value: word,
        quoted,
    })
}
