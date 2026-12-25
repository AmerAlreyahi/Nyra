// SPDX-License-Identifier: GPL-3.0-or-later
//! Player › Preferred subtitle and audio language (AC-SET2-6): the dropdowns' options. "Automatic
//! (app language)" or "Original" first, then the app's 10 languages by their own names; a code the
//! player stored that is none of them (`jpn`, picked in the player) is one more entry, selected.
use std::borrow::Cow;

use lucidra_core::track_lang;

use crate::i18n;

/// Which of the two lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Subtitle,
    Audio,
}

/// One option of a language dropdown.
#[derive(Debug, Clone, PartialEq)]
pub enum LangPick {
    /// Subtitles: the app language's track, else the first (stored `""`).
    Auto,
    /// Audio: the film's own default track (stored `""`).
    Original,
    /// A language: its ISO 639-2/T code (what is stored) and its name in itself.
    Code {
        code: Cow<'static, str>,
        name: Cow<'static, str>,
    },
}

impl std::fmt::Display for LangPick {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            LangPick::Auto => i18n::s().lang_auto,
            LangPick::Original => i18n::s().lang_original,
            LangPick::Code { name, .. } => name,
        })
    }
}

impl LangPick {
    /// What the settings file stores for this option.
    pub fn stored(&self) -> String {
        match self {
            LangPick::Auto | LangPick::Original => String::new(),
            LangPick::Code { code, .. } => code.to_string(),
        }
    }
}

/// The name of a language the player may have stored that the app has no table for.
fn other_name(code: &str) -> Cow<'static, str> {
    Cow::Borrowed(match track_lang::to_639_2t(code) {
        Some("jpn") => "日本語",
        Some("kor") => "한국어",
        Some("zho") => "中文",
        Some("rus") => "Русский",
        Some("hin") => "हिन्दी",
        Some("nld") => "Nederlands",
        Some("pol") => "Polski",
        Some("swe") => "Svenska",
        Some("fas") => "فارسی",
        Some("heb") => "עברית",
        _ => return Cow::Owned(code.to_string()),
    })
}

/// The options for `kind` with `stored` (the file's code) among them.
pub fn options(kind: Track, stored: &str) -> Vec<LangPick> {
    let mut out = vec![match kind {
        Track::Subtitle => LangPick::Auto,
        Track::Audio => LangPick::Original,
    }];
    out.extend(i18n::LANGUAGES.iter().map(|l| LangPick::Code {
        code: Cow::Borrowed(track_lang::to_639_2t(l.code).unwrap_or("eng")),
        name: Cow::Borrowed(l.endonym),
    }));
    if !stored.is_empty() && !out.iter().any(|o| is(o, stored)) {
        out.push(LangPick::Code {
            code: track_lang::to_639_2t(stored)
                .map_or_else(|| Cow::Owned(stored.to_string()), Cow::Borrowed),
            name: other_name(stored),
        });
    }
    out
}

fn is(pick: &LangPick, stored: &str) -> bool {
    match pick {
        LangPick::Auto | LangPick::Original => stored.is_empty(),
        LangPick::Code { code, .. } => track_lang::matches(code, stored),
    }
}

/// The option `stored` selects.
pub fn chosen(options: &[LangPick], stored: &str) -> Option<LangPick> {
    options.iter().find(|o| is(o, stored)).cloned()
}

/// The two option lists, rebuilt only when a stored code changed (a pick in the player writes
/// it too).
#[derive(Debug, Clone, Default)]
pub struct Lists {
    pub sub: Vec<LangPick>,
    pub audio: Vec<LangPick>,
    seen: (String, String),
}

impl Lists {
    pub fn follow(&mut self, video: &lucidra_core::settings::Video) {
        if self.sub.is_empty() || self.seen != (video.sub_lang.clone(), video.audio_lang.clone()) {
            self.sub = options(Track::Subtitle, &video.sub_lang);
            self.audio = options(Track::Audio, &video.audio_lang);
            self.seen = (video.sub_lang.clone(), video.audio_lang.clone());
        }
    }
}
