// SPDX-License-Identifier: GPL-3.0-or-later
//! Language codes of subtitle and audio tracks (AC-SET2-6): the player stores ISO 639-2/T
//! (`deu`); a film's track says 639-1 (`de`), 639-2/T (`deu`) or 639-2/B (`ger`). One small table:
//! the app's 10 languages first, then the ones a track is often picked in.

/// (639-1, 639-2/T, 639-2/B)
const TABLE: [(&str, &str, &str); 20] = [
    ("en", "eng", "eng"),
    ("ar", "ara", "ara"),
    ("de", "deu", "ger"),
    ("es", "spa", "spa"),
    ("fr", "fra", "fre"),
    ("id", "ind", "ind"),
    ("it", "ita", "ita"),
    ("ms", "msa", "may"),
    ("pt", "por", "por"),
    ("tr", "tur", "tur"),
    ("ja", "jpn", "jpn"),
    ("ko", "kor", "kor"),
    ("zh", "zho", "chi"),
    ("ru", "rus", "rus"),
    ("hi", "hin", "hin"),
    ("nl", "nld", "dut"),
    ("pl", "pol", "pol"),
    ("sv", "swe", "swe"),
    ("fa", "fas", "per"),
    ("he", "heb", "heb"),
];

fn row(code: &str) -> Option<&'static (&'static str, &'static str, &'static str)> {
    // ("pt-BR" and "pt_BR" are Portuguese)
    let base = code.split(['-', '_']).next().unwrap_or_default();
    let base = base.to_ascii_lowercase();
    TABLE
        .iter()
        .find(|r| r.0 == base || r.1 == base || r.2 == base)
}

/// The ISO 639-2/T code of `code` in any of its three forms (what the player stores); `None` for
/// a code the table does not know.
pub fn to_639_2t(code: &str) -> Option<&'static str> {
    row(code).map(|r| r.1)
}

/// Whether a track tagged `track` is the language `want` (either in any form; an unknown code
/// matches only itself, ignoring case).
pub fn matches(want: &str, track: &str) -> bool {
    match (row(want), row(track)) {
        (Some(a), Some(b)) => a.1 == b.1,
        _ => !want.is_empty() && want.eq_ignore_ascii_case(track),
    }
}

#[cfg(test)]
#[path = "track_lang_tests.rs"]
mod tests;
