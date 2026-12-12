// Search model ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/features/settings/search.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Settings search (ADR 0007, OpenCircle's behaviour): a fixed index of every page and every
//! setting (its title, description and keywords, in the app's language and in English), matched
//! case- and mark-insensitively (Arabic vowel marks and tatweel ignored, the alef forms, ta
//! marbuta and alef maqsura folded), every word of the query in the entry; title matches first,
//! then the index order. Hits list "title · page"; Enter or a click opens the page and marks the
//! row for a moment.
//!
//! Cost: the index is a `static` of field readers (no list to build, no file); a keystroke folds
//! on the fly while comparing (no folded copies) and refills the one reused hit list.
use crate::app::SettingsPage;
use crate::i18n::{self, Strings};

/// The most hits listed (the rest are counted).
pub const MAX_HITS: usize = 8;
/// How long an opened setting stays marked.
pub const MARK: std::time::Duration = std::time::Duration::from_millis(1500);

/// A string of the shell, read from a language's table.
pub type Words = fn(&Strings) -> &'static str;

/// Where on its page a hit lands: the page's top, or one of its rows (the row is marked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Page,
    Mode,
    Themes,
    Language,
    Motion,
    Glass,
    Density,
    InterfaceSize,
    /// The Sources page's servers, by their order there.
    Server(u8),
    /// Player › Video's and Audio's rows.
    Hwdec,
    Gapless,
    ReplayGain,
    Volume,
    Skip,
    /// Viewer's row.
    LoopEnds,
    /// Library's rows.
    LibraryFolders,
    SkipHidden,
    ThumbCache,
}

impl Spot {
    /// About where the row sits down its page, 0 (top) to 1 (bottom): the scroll to it.
    pub fn at(self) -> f32 {
        match self {
            Spot::Page
            | Spot::Mode
            | Spot::Server(_)
            | Spot::Hwdec
            | Spot::LibraryFolders
            | Spot::LoopEnds => 0.0,
            Spot::SkipHidden => 0.6,
            Spot::ThumbCache => 1.0,
            Spot::Gapless => 0.15,
            Spot::ReplayGain => 0.3,
            Spot::Volume => 0.6,
            Spot::Skip => 1.0,
            Spot::Themes => 0.2,
            Spot::Language => 0.72,
            // ponytail: eyeballed from the page's section heights (Glass sits between the
            // motion rows and Density, as in the dialog); measure the real offsets if a row ever
            // lands below the fold.
            Spot::Motion => 0.84,
            Spot::Glass => 0.92,
            Spot::Density => 0.98,
            Spot::InterfaceSize => 1.0,
        }
    }
}

/// One thing the search finds.
pub struct Entry {
    pub page: SettingsPage,
    pub spot: Spot,
    pub title: Words,
    desc: Words,
    keys: Words,
}

const fn page(page: SettingsPage, title: Words, desc: Words) -> Entry {
    Entry {
        page,
        spot: Spot::Page,
        title,
        desc,
        keys: |_| "",
    }
}

const fn row(page: SettingsPage, spot: Spot, title: Words, desc: Words, keys: Words) -> Entry {
    Entry {
        page,
        spot,
        title,
        desc,
        keys,
    }
}

use SettingsPage as P;

/// Every page, then every setting, in the dialog's order.
pub static INDEX: [Entry; 29] = [
    page(P::General, |s| s.settings_general, |s| s.page_general),
    page(
        P::Appearance,
        |s| s.settings_appearance,
        |s| s.page_appearance,
    ),
    page(P::Library, |s| s.settings_library, |s| s.page_library),
    page(P::Sources, |s| s.settings_sources, |s| s.page_sources),
    page(P::Viewer, |s| s.settings_viewer, |s| s.page_viewer),
    page(P::Player, |s| s.settings_player, |s| s.page_player),
    page(P::Shortcuts, |s| s.settings_shortcuts, |s| s.page_shortcuts),
    page(P::Network, |s| s.settings_network, |s| s.page_network),
    page(P::About, |s| s.settings_about, |s| s.page_about),
    row(
        P::Appearance,
        Spot::Mode,
        |s| s.mode,
        |s| s.mode_d,
        |s| s.kw_mode,
    ),
    row(
        P::Appearance,
        Spot::Themes,
        |s| s.colour_theme,
        |s| s.colour_theme_d,
        |s| s.kw_theme,
    ),
    row(
        P::Appearance,
        Spot::Language,
        |s| s.app_language,
        |s| s.app_language_d,
        |s| s.kw_language,
    ),
    row(
        P::Appearance,
        Spot::Motion,
        |s| s.reduce_motion,
        |s| s.reduce_motion_d,
        |s| s.kw_motion,
    ),
    row(
        P::Appearance,
        Spot::Motion,
        |s| s.reduce_transparency,
        |s| s.reduce_transparency_d,
        |s| s.kw_transparency,
    ),
    row(
        P::Appearance,
        Spot::Glass,
        |s| s.glass,
        |s| s.glass_d,
        |s| s.kw_glass,
    ),
    row(
        P::Appearance,
        Spot::Density,
        |s| s.density,
        |s| s.density_d,
        |s| s.kw_density,
    ),
    row(
        P::Appearance,
        Spot::InterfaceSize,
        |s| s.interface_size,
        |s| s.interface_size_d,
        |s| s.kw_interface_size,
    ),
    row(
        P::Viewer,
        Spot::LoopEnds,
        |s| s.loop_ends,
        |s| s.loop_ends_d,
        |s| s.kw_loop_ends,
    ),
    row(
        P::Library,
        Spot::LibraryFolders,
        |s| s.sec_library_folders,
        |s| s.l_no_folders,
        |s| s.kw_library_folders,
    ),
    row(
        P::Library,
        Spot::SkipHidden,
        |s| s.skip_hidden,
        |s| s.skip_hidden_d,
        |s| s.kw_skip_hidden,
    ),
    row(
        P::Library,
        Spot::ThumbCache,
        |s| s.thumb_cache,
        |s| s.thumb_cache,
        |s| s.kw_thumb_cache,
    ),
    row(
        P::Sources,
        Spot::Server(0),
        |_| SERVERS[0],
        |s| s.not_connected,
        |s| s.kw_server,
    ),
    row(
        P::Sources,
        Spot::Server(1),
        |_| SERVERS[1],
        |s| s.not_connected,
        |s| s.kw_server,
    ),
    row(
        P::Sources,
        Spot::Server(2),
        |_| SERVERS[2],
        |s| s.not_connected,
        |s| s.kw_server,
    ),
    row(
        P::Player,
        Spot::Hwdec,
        |s| s.hwdec,
        |s| s.hwdec_d,
        |s| s.kw_hwdec,
    ),
    row(
        P::Player,
        Spot::Gapless,
        |s| s.gapless,
        |s| s.gapless_d,
        |s| s.kw_gapless,
    ),
    row(
        P::Player,
        Spot::ReplayGain,
        |s| s.replaygain,
        |s| s.replaygain_d,
        |s| s.kw_replaygain,
    ),
    row(
        P::Player,
        Spot::Volume,
        |s| s.default_volume,
        |s| s.default_volume_d,
        |s| s.kw_volume,
    ),
    row(
        P::Player,
        Spot::Skip,
        |s| s.skip_interval,
        |s| s.skip_interval_d,
        |s| s.kw_skip,
    ),
];

/// The servers the Sources page lists (product names: never translated).
pub const SERVERS: [&str; 3] = ["Immich", "Navidrome · OpenSubsonic", "Jellyfin"];

/// The search's state: the query, its hits (indexes into [`INDEX`], title matches first) and the
/// one Enter opens.
#[derive(Debug)]
pub struct Find {
    pub query: String,
    hits: Vec<u8>,
    pub at: usize,
}

impl Default for Find {
    fn default() -> Find {
        Find {
            query: String::new(),
            // room for every entry once: a keystroke never grows it
            hits: Vec::with_capacity(INDEX.len()),
            at: 0,
        }
    }
}

impl Find {
    /// The query changed: the hits anew, the first one chosen. The hit list's buffer is reused.
    pub fn typed(&mut self, query: String) {
        self.query = query;
        self.at = 0;
        self.refresh();
    }

    /// The hits again (the language changed).
    pub fn refresh(&mut self) {
        find(
            &self.query,
            i18n::s(),
            i18n::LANGUAGES[0].strings,
            &mut self.hits,
        );
    }

    pub fn clear(&mut self) {
        self.query.clear();
        self.hits.clear();
        self.at = 0;
    }

    /// The results show in the left card (something is typed).
    pub fn open(&self) -> bool {
        self.query.chars().any(|c| !c.is_whitespace())
    }

    /// Every hit (how many: the count line).
    pub fn total(&self) -> usize {
        self.hits.len()
    }

    /// The hits listed.
    pub fn shown(&self) -> impl Iterator<Item = &'static Entry> + '_ {
        self.hits.iter().take(MAX_HITS).map(|i| &INDEX[*i as usize])
    }

    /// The `i`th hit listed.
    pub fn hit(&self, i: usize) -> Option<&'static Entry> {
        self.shown().nth(i)
    }

    /// Up (-1) or down (+1) the list, stopping at its ends.
    pub fn step(&mut self, by: i32) {
        let last = self.hits.len().min(MAX_HITS).saturating_sub(1) as i32;
        self.at = (self.at as i32 + by).clamp(0, last) as usize;
    }
}

/// Fills `out` with the entries every word of `query` is in: those with every word in their
/// title first, then the rest, each in index order. `s` is the app's language, `en` English.
pub fn find(query: &str, s: &Strings, en: &Strings, out: &mut Vec<u8>) {
    out.clear();
    let words = || {
        query
            .split_whitespace()
            .filter(|w| folded(w).next().is_some())
    };
    if words().next().is_none() {
        return;
    }
    let in_title = |e: &Entry| words().all(|w| has((e.title)(s), w) || has((e.title)(en), w));
    let anywhere = |e: &Entry| {
        words().all(|w| {
            [s, en].into_iter().any(|t| {
                [e.title, e.desc, e.keys, page_name(e.page)]
                    .into_iter()
                    .any(|f| has(f(t), w))
            })
        })
    };
    for (i, e) in INDEX.iter().enumerate() {
        if in_title(e) {
            out.push(i as u8);
        }
    }
    let titled = out.len();
    for (i, e) in INDEX.iter().enumerate() {
        if !out[..titled].contains(&(i as u8)) && anywhere(e) {
            out.push(i as u8);
        }
    }
}

/// A page's name in a language.
pub fn page_name(page: SettingsPage) -> Words {
    match page {
        P::General => |s| s.settings_general,
        P::Appearance => |s| s.settings_appearance,
        P::Library => |s| s.settings_library,
        P::Sources => |s| s.settings_sources,
        P::Viewer => |s| s.settings_viewer,
        P::Player => |s| s.settings_player,
        P::Shortcuts => |s| s.settings_shortcuts,
        P::Network => |s| s.settings_network,
        P::About => |s| s.settings_about,
    }
}

/// What search ignores: Arabic vowel marks and the tatweel.
fn ignored(c: char) -> bool {
    matches!(c, '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}')
}

/// One character as search compares it: alef forms, ta marbuta and alef maqsura as their plain
/// letters, then lower case.
fn fold(c: char) -> std::char::ToLowercase {
    match c {
        'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
        'ة' => 'ه',
        'ى' => 'ي',
        c => c,
    }
    .to_lowercase()
}

/// `s` as search compares it (lazily: nothing is copied).
fn folded(s: &str) -> impl Iterator<Item = char> + Clone + '_ {
    s.chars().filter(|c| !ignored(*c)).flat_map(fold)
}

/// How many bytes of `hay`'s start `word` matches (folded), if it does.
fn match_at(hay: &str, word: &str) -> Option<usize> {
    let mut need = folded(word).peekable();
    let mut used = 0;
    for ch in hay.chars() {
        if need.peek().is_none() {
            break;
        }
        if !ignored(ch) {
            for f in fold(ch) {
                match need.peek() {
                    Some(&n) if n == f => {
                        need.next();
                    }
                    None => break,
                    Some(_) => return None,
                }
            }
        }
        used += ch.len_utf8();
    }
    need.peek().is_none().then_some(used)
}

/// The places a match may start (not on a mark).
fn starts(hay: &str) -> impl Iterator<Item = usize> + '_ {
    hay.char_indices()
        .filter(|(_, c)| !ignored(*c))
        .map(|(i, _)| i)
}

/// `word` is in `hay` (folded).
fn has(hay: &str, word: &str) -> bool {
    starts(hay).any(|i| match_at(&hay[i..], word).is_some())
}

/// The byte ranges of `title` the query's words match, merged and in order (the hit's title
/// draws them in the accent).
pub fn marks(title: &str, query: &str) -> Vec<(usize, usize)> {
    let mut found: Vec<(usize, usize)> = Vec::new();
    for word in query.split_whitespace() {
        if folded(word).next().is_none() {
            continue;
        }
        for i in starts(title) {
            if let Some(n) = match_at(&title[i..], word) {
                found.push((i, i + n));
            }
        }
    }
    found.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(found.len());
    for (a, b) in found {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// "N results" in a language (Arabic counts one, two, a few and many apart).
pub fn results(n: usize, s: &Strings) -> String {
    match n {
        1 => s.results_one.to_string(),
        2 => s.results_two.to_string(),
        3..=10 => i18n::fmt(s.results_few, &[&n]),
        _ => i18n::fmt(s.results_many, &[&n]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{LANGUAGES, Lang};

    fn titles(query: &str, lang: usize) -> Vec<&'static str> {
        let mut out = Vec::new();
        let s = LANGUAGES[lang].strings;
        find(query, s, LANGUAGES[0].strings, &mut out);
        out.iter().map(|i| (INDEX[*i as usize].title)(s)).collect()
    }

    #[test]
    fn titles_match_first_then_the_rest_case_ignored() {
        assert_eq!(titles("LANGUAGE", 0), ["App language", "Appearance"]);
        assert_eq!(titles("  ", 0), Vec::<&str>::new());
        assert_eq!(titles("zzz", 0), Vec::<&str>::new());
        // every word, anywhere in the entry
        assert_eq!(titles("reduce anim", 0), ["Reduce motion"]);
        // keywords: a theme's name finds the colour themes
        assert_eq!(titles("sapphire", 0), ["Colour theme"]);
        // a server by its name, and by what it is
        assert_eq!(titles("jelly", 0), ["Jellyfin", "Sources"]);
        assert!(titles("server", 0).len() >= 3);
    }

    #[test]
    fn arabic_ignores_marks_and_alef_forms_and_english_still_finds() {
        // "لغة" written with a ha for the ta marbuta and a vowel mark
        assert_eq!(titles("لغَه", 1)[0], "لغة التطبيق");
        assert!(titles("اللغة", 1).contains(&"لغة التطبيق"));
        // the Arabic window still answers English words
        assert_eq!(titles("language", 1)[0], "لغة التطبيق");
        assert_eq!(titles("الحركة", 1)[0], "تقليل الحركة");
    }

    #[test]
    fn marks_cover_the_matched_words_in_the_shown_title() {
        assert_eq!(marks("App language", "language"), [(4, 12)]);
        assert_eq!(marks("App language", "LANG app"), [(0, 3), (4, 8)]);
        assert_eq!(marks("Reduce motion", "on"), [(11, 13)]);
        let t = "لغة التطبيق";
        let m = marks(t, "لغه");
        assert_eq!(&t[m[0].0..m[0].1], "لغة");
    }

    #[test]
    fn the_hit_list_is_reused_and_steps_stop_at_its_ends() {
        crate::i18n::set(Lang::EN);
        let mut f = Find::default();
        f.typed("a".into());
        assert!(f.total() > MAX_HITS);
        assert_eq!(f.shown().count(), MAX_HITS);
        let cap = f.hits.capacity();
        for q in ["ap", "app", "appe", "s", "se"] {
            f.typed(q.into());
        }
        assert_eq!(f.hits.capacity(), cap, "no new buffer per keystroke");
        f.typed("a".into());
        f.step(-1);
        assert_eq!(f.at, 0);
        for _ in 0..20 {
            f.step(1);
        }
        assert_eq!(f.at, MAX_HITS - 1);
        f.clear();
        assert!(!f.open());
    }

    #[test]
    fn results_count_in_both_languages() {
        let (en, ar) = (LANGUAGES[0].strings, LANGUAGES[1].strings);
        assert_eq!(results(1, en), "1 result");
        assert_eq!(results(4, en), "4 results");
        assert_eq!(results(2, ar), "نتيجتان");
        assert_eq!(results(11, ar), "11 نتيجة");
    }
}
