// SPDX-License-Identifier: GPL-3.0-or-later
//! Track menu labels.

use super::*;

/// A track's menu label: its title, else its language (by its own name, the same in every UI
/// language), else "Track n"; audio adds its channel layout (`5.1`).
pub fn label(t: &Track, s: &crate::i18n::Strings) -> String {
    let lang = t
        .lang
        .as_deref()
        .map(|l| endonym(l).unwrap_or(l).to_string());
    // (mpv titles an external file by its file name: its language reads better)
    let title = t
        .title
        .as_ref()
        .filter(|_| !(t.external && t.lang.is_some()));
    let mut out = match (title, lang) {
        (Some(title), Some(lang)) if !title.contains(&lang) => format!("{title} · {lang}"),
        (Some(title), _) => title.clone(),
        (None, Some(lang)) => lang,
        (None, None) => crate::i18n::fmt(s.p_track, &[&t.id]),
    };
    if t.kind == TrackKind::Audio
        && let Some(layout) = t.channels.and_then(channels)
    {
        out = format!("{out} · {layout}");
    }
    out
}

/// A channel count as a layout (`2.0`, `5.1`).
pub(super) fn channels(n: i64) -> Option<&'static str> {
    Some(match n {
        1 => "1.0",
        2 => "2.0",
        3 => "2.1",
        6 => "5.1",
        8 => "7.1",
        _ => return None,
    })
}

/// A language's name in itself for its ISO 639 code (the common ones; others show their code).
pub(super) fn endonym(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "en" | "eng" => "English",
        "ar" | "ara" => "العربية",
        "fr" | "fre" | "fra" => "Français",
        "de" | "ger" | "deu" => "Deutsch",
        "es" | "spa" => "Español",
        "it" | "ita" => "Italiano",
        "pt" | "por" => "Português",
        "nl" | "dut" | "nld" => "Nederlands",
        "ru" | "rus" => "Русский",
        "tr" | "tur" => "Türkçe",
        "fa" | "per" | "fas" => "فارسی",
        "ur" | "urd" => "اردو",
        "he" | "heb" => "עברית",
        "hi" | "hin" => "हिन्दी",
        "ja" | "jpn" => "日本語",
        "ko" | "kor" => "한국어",
        "zh" | "chi" | "zho" => "中文",
        _ => return None,
    })
}

/// A speed on the 0.25 grid, within the range.
pub(super) fn round_speed(s: f64) -> f64 {
    ((s / SPEED_STEP).round() * SPEED_STEP).clamp(SPEED_MIN, SPEED_MAX)
}
