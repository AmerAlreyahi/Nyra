// SPDX-License-Identifier: GPL-3.0-or-later
//! The one place a shortcut reads a letter, on every keyboard layout (guarded by
//! `review_no_letter_is_matched_outside_the_helper`). Text fields do not come through here.
use iced::keyboard::Key;
use iced::keyboard::key::Physical;

/// The character a shortcut is matched by, lower case: what the layout prints when it is Latin
/// (AZERTY, Dvorak), else the letter or digit at that place on a QWERTY keyboard (Arabic,
/// Cyrillic, ...).
// ponytail: punctuation (`, . [ ] \ ?`) has no place fallback on a non-Latin layout; map those
// codes here if they are asked for.
pub(crate) fn latin(key: &Key, physical: Physical) -> Option<char> {
    key.to_latin(physical).map(|c| c.to_ascii_lowercase())
}

#[cfg(test)]
#[path = "keys_tests.rs"]
pub(crate) mod tests;
