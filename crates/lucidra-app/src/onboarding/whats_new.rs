// SPDX-License-Identifier: GPL-3.0-or-later
//! What's new (AC-ONBOARD-10): the list of a release, compiled into the app. Five rows each, in
//! the order the card draws them; the strings are in `i18n`.
use lucidra_kit::icon::Icon;

use crate::i18n::Strings;

/// One row: its glyph, bold title and one line.
pub struct Row {
    pub icon: Icon,
    pub title: &'static str,
    pub line: &'static str,
}

/// The rows of this release (0.1).
// ponytail: one list, for 0.1; the next release adds its own match arm and its strings.
pub fn rows(s: &'static Strings) -> [Row; 5] {
    [
        Row {
            icon: Icon::Tag,
            title: s.wn_1_t,
            line: s.wn_1_d,
        },
        Row {
            icon: Icon::Scan,
            title: s.wn_2_t,
            line: s.wn_2_d,
        },
        Row {
            icon: Icon::Hand,
            title: s.wn_3_t,
            line: s.wn_3_d,
        },
        Row {
            icon: Icon::Waveform,
            title: s.wn_4_t,
            line: s.wn_4_d,
        },
        Row {
            icon: Icon::Refresh,
            title: s.wn_5_t,
            line: s.wn_5_d,
        },
    ]
}

/// "0.1" of "0.1.0": the title's version.
pub fn major_minor(version: &str) -> String {
    let [a, b, _] = super::when::parts(version);
    format!("{a}.{b}")
}

/// The release page (the one network action the user triggers, through `Message::OpenLink`).
pub const CHANGELOG_URL: &str = "https://github.com/AmerAlreyahi/Nyra/releases";

/// What's new while it shows: `from` is the version the user updated from (the header's arrow);
/// none when it was opened from Settings › About or the Activity card ("Nyra 0.1.0", D8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct News {
    pub from: Option<String>,
}
