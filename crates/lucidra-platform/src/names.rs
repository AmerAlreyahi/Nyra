// SPDX-License-Identifier: GPL-3.0-or-later
//! Is this a name the OS lets a file have? The one check behind rename (and any later feature
//! that names a file): Windows' rules on Windows (forbidden characters, reserved device names,
//! a trailing dot or space), the rules every OS shares everywhere (empty, `/`, NUL, control
//! characters, `.` and `..`, over 255 bytes), and the bidi override characters that make a name
//! read as another one (a right-to-left override inside `photo-gpj.exe` shows it as `photo-exe.jpg`).
//!
//! Arabic, emoji and the plain right-to-left marks are ordinary letters here: they pass.

/// The longest name, in bytes (every OS's limit, counted in UTF-8).
pub const MAX_BYTES: usize = 255;

/// Why a name is refused (each has a friendly line, EN + AR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Empty,
    /// `.` and `..`.
    Dots,
    TooLong,
    /// This character may not be in a name here.
    Forbidden(char),
    /// A Windows device name (CON, NUL, COM1, …), with or without an extension.
    Reserved,
    /// Windows: a name cannot end in a dot or a space.
    Trailing,
}

/// Which OS's rules to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    pub windows: bool,
}

impl Rules {
    pub const WINDOWS: Rules = Rules { windows: true };
    pub const UNIX: Rules = Rules { windows: false };

    /// The rules of the OS this runs on.
    pub const fn here() -> Rules {
        Rules {
            windows: cfg!(windows),
        }
    }
}

/// `Ok` when `name` may name a file under `rules`.
pub fn check(name: &str, rules: Rules) -> Result<(), Refusal> {
    if name.trim().is_empty() {
        return Err(Refusal::Empty);
    }
    if name == "." || name == ".." {
        return Err(Refusal::Dots);
    }
    if name.len() > MAX_BYTES {
        return Err(Refusal::TooLong);
    }
    if let Some(c) = name.chars().find(|&c| forbidden(c, rules)) {
        return Err(Refusal::Forbidden(c));
    }
    if rules.windows {
        if name.ends_with(['.', ' ']) {
            return Err(Refusal::Trailing);
        }
        if reserved(name) {
            return Err(Refusal::Reserved);
        }
    }
    Ok(())
}

fn forbidden(c: char, rules: Rules) -> bool {
    // (control characters: a name with a line break in it breaks every list that shows it; the
    // bidi embeddings, overrides and isolates reorder the text around them)
    c == '/'
        || c.is_control()
        || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        || rules.windows && matches!(c, '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}

/// CON, PRN, AUX, NUL, COM1–9, LPT1–9 (and the superscript digits Windows also reserves), whatever
/// the case, with anything after the first dot ignored (`con.txt` is the console too).
fn reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let up = stem.to_uppercase();
    matches!(
        up.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        up.strip_prefix(p).is_some_and(|d| {
            let mut it = d.chars();
            matches!(it.next(), Some('1'..='9' | '¹' | '²' | '³')) && it.next().is_none()
        })
    })
}

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;
