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
use crate::view::shortcuts::SHEET;

/// The most hits listed (the rest are counted).
pub const MAX_HITS: usize = 8;
/// How long an opened setting stays marked.
pub const MARK: std::time::Duration = lucidra_kit::motion::MARK;

/// A string of the shell, read from a language's table.
pub type Words = fn(&Strings) -> &'static str;

/// Where on its page a hit lands: the page's top, or one of its rows (the row is marked).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Settings › Player: what the Player's own menus set too (docs/specs/player-features.md AC-PF-13).
    Smooth,
    KeepLinks,
    SubSize,
    SubColour,
    SubBehind,
    SubPlace,
    Equaliser,
    Output,
    Page,
    Mode,
    Themes,
    Language,
    Motion,
    Glass,
    InterfaceSize,
    /// The Sources page's servers, by their order there.
    Server(u8),
    /// Player › Video's and Audio's rows.
    Hwdec,
    AutoNext,
    Gapless,
    ReplayGain,
    Volume,
    Skip,
    MediaKeys,
    BarStyle,
    ResumeMode,
    KeepAwake,
    SubLang,
    AudioLang,
    /// Viewer's rows.
    LoopEnds,
    KeepZoom,
    OpeningSize,
    SlideshowInterval,
    SlideshowShuffle,
    SlideshowTransition,
    /// Library's rows.
    LibraryFolders,
    SkipHidden,
    /// The Smart categories section (its status row).
    Smart,
    SmartXmp,
    ThumbCache,
    TrashDays,
    /// General's rows.
    StartPage,
    OpenAtLogin,
    CloseWindow,
    OpenIn,
    AskTrash,
    Updates,
    Saver,
    OpenShortcuts,
    ShowWelcome,
    Reset,
    /// Network & privacy's kept-here rows.
    Resume,
    /// About's licence and credits.
    Licence,
    Credits,
    /// A row of Settings › Shortcuts, by its place in `view::shortcuts::SHEET`.
    Shortcut(u8),
}

impl Spot {
    /// About where the row sits down its page, 0 (top) to 1 (bottom): the scroll to it.
    pub fn at(self) -> f32 {
        // (General, Player and Viewer: from the page's own ordered list, so a row cannot drift)
        if let Some(f) = crate::settings_order::along(self) {
            return f;
        }
        match self {
            Spot::Page | Spot::Mode | Spot::Server(_) | Spot::LibraryFolders => 0.0,
            // ponytail: About's panels open below the card as the hit lands, so the scroll goes to
            // the page's end (the last panel); measure the real offset if a panel hides under the fold.
            Spot::Resume | Spot::Licence | Spot::Credits => 1.0,
            Spot::Shortcut(i) => i as f32 / (SHEET.len() - 1) as f32,
            Spot::SkipHidden => 0.5,
            Spot::Smart => 0.55,
            Spot::SmartXmp => 0.78,
            Spot::ThumbCache | Spot::TrashDays => 1.0,
            Spot::Themes => 0.2,
            // ponytail: eyeballed from the page's section heights (Glass sits between the
            // motion rows and the size, as in the dialog); measure the real offsets if a row ever
            // lands below the fold.
            Spot::Motion => 0.84,
            Spot::Glass => 0.92,
            Spot::InterfaceSize => 1.0,
            // (the three pages' rows: `along` found them)
            _ => 0.0,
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
pub static INDEX: [Entry; 63] = [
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
        P::General,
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
        P::Viewer,
        Spot::KeepZoom,
        |s| s.keep_zoom,
        |s| s.keep_zoom_d,
        |s| s.kw_keep_zoom,
    ),
    row(
        P::Viewer,
        Spot::OpeningSize,
        |s| s.opening_size,
        |s| s.opening_size_d,
        |s| s.kw_opening_size,
    ),
    row(
        P::Viewer,
        Spot::SlideshowInterval,
        |s| s.ss_interval,
        |s| s.ss_interval_d,
        |s| s.kw_ss_interval,
    ),
    row(
        P::Viewer,
        Spot::SlideshowShuffle,
        |s| s.ss_shuffle,
        |s| s.ss_shuffle_d,
        |s| s.kw_ss_shuffle,
    ),
    row(
        P::Viewer,
        Spot::SlideshowTransition,
        |s| s.ss_transition,
        |s| s.ss_transition_d,
        |s| s.kw_ss_transition,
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
        Spot::SmartXmp,
        |s| s.smart_xmp,
        |s| s.smart_xmp_d,
        |s| s.kw_smart_xmp,
    ),
    row(
        P::Library,
        Spot::ThumbCache,
        |s| s.thumb_cache,
        |s| s.thumb_cache,
        |s| s.kw_thumb_cache,
    ),
    row(
        P::Library,
        Spot::TrashDays,
        |s| s.trash_keeps,
        |s| s.trash_keeps_d,
        |s| s.kw_trash_days,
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
        Spot::BarStyle,
        |s| s.bar_style,
        |s| s.bar_style_d,
        |s| s.kw_bar_style,
    ),
    row(
        P::Player,
        Spot::AutoNext,
        |s| s.nv_auto,
        |s| s.nv_auto_d,
        |s| s.kw_nv_auto,
    ),
    row(
        P::Player,
        Spot::ResumeMode,
        |s| s.resume_mode,
        |s| s.resume_mode_d,
        |s| s.kw_resume_mode,
    ),
    row(
        P::Player,
        Spot::KeepAwake,
        |s| s.keep_awake,
        |s| s.keep_awake_d,
        |s| s.kw_keep_awake,
    ),
    row(
        P::Player,
        Spot::SubLang,
        |s| s.sub_lang,
        |s| s.sub_lang_d,
        |s| s.kw_sub_lang,
    ),
    row(
        P::Player,
        Spot::AudioLang,
        |s| s.audio_lang,
        |s| s.audio_lang_d,
        |s| s.kw_audio_lang,
    ),
    row(
        P::Player,
        Spot::KeepLinks,
        |s| s.lk_remember,
        |s| s.lk_remember_d,
        |s| s.kw_links,
    ),
    row(
        P::Player,
        Spot::Smooth,
        |s| s.p_smooth,
        |s| s.p_smooth_d,
        |s| s.kw_smooth,
    ),
    row(
        P::Player,
        Spot::SubSize,
        |s| s.st_sub_size,
        |s| s.st_sub_size_d,
        |s| s.kw_sub_style,
    ),
    row(
        P::Player,
        Spot::SubColour,
        |s| s.st_sub_colour,
        |s| s.st_sub_colour_d,
        |s| s.kw_sub_style,
    ),
    row(
        P::Player,
        Spot::SubBehind,
        |s| s.st_sub_behind,
        |s| s.st_sub_behind_d,
        |s| s.kw_sub_style,
    ),
    row(
        P::Player,
        Spot::SubPlace,
        |s| s.st_sub_place,
        |s| s.st_sub_place_d,
        |s| s.kw_sub_style,
    ),
    row(
        P::Player,
        Spot::Equaliser,
        |s| s.p_equaliser,
        |s| s.st_eq_d,
        |s| s.kw_equaliser,
    ),
    row(
        P::Player,
        Spot::Output,
        |s| s.p_play_on,
        |s| s.st_out_d,
        |s| s.kw_output,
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
    row(
        P::Player,
        Spot::MediaKeys,
        |s| s.media_keys,
        |s| s.media_keys_d,
        |s| s.kw_media_keys,
    ),
    row(
        P::General,
        Spot::StartPage,
        |s| s.start_page,
        |s| s.start_page_d,
        |s| s.kw_start_page,
    ),
    row(
        P::General,
        Spot::OpenAtLogin,
        |s| s.login,
        |s| s.login_d,
        |s| s.kw_login,
    ),
    row(
        P::General,
        Spot::CloseWindow,
        |s| s.close_choice,
        |s| s.close_choice_d,
        |s| s.kw_close,
    ),
    row(
        P::General,
        Spot::OpenIn,
        |s| s.open_in,
        |s| s.open_in_d,
        |s| s.kw_open_in,
    ),
    row(
        P::General,
        Spot::AskTrash,
        |s| s.ask_trash,
        |s| s.ask_trash_d,
        |s| s.kw_ask_trash,
    ),
    row(
        P::General,
        Spot::Updates,
        |s| s.upd_switch,
        |s| s.upd_switch_d,
        |s| s.kw_updates,
    ),
    row(
        P::General,
        Spot::Saver,
        |s| s.saver_mode,
        |s| s.saver_mode_d,
        |s| s.kw_saver,
    ),
    row(
        P::General,
        Spot::OpenShortcuts,
        |s| s.shortcuts_title,
        |s| s.open_shortcuts_d,
        |s| s.kw_shortcuts,
    ),
    row(
        P::General,
        Spot::ShowWelcome,
        |s| s.guide_again,
        |s| s.guide_again_d,
        |s| s.kw_guide_again,
    ),
    row(
        P::General,
        Spot::Reset,
        |s| s.reset_all,
        |s| s.reset_all_d,
        |s| s.kw_reset,
    ),
    row(
        P::Network,
        Spot::Resume,
        |s| s.resume_positions,
        |s| s.resume_positions_d,
        |s| s.kw_resume,
    ),
    row(
        P::About,
        Spot::Licence,
        |s| s.about_licence_link,
        |s| s.licence_d,
        |s| s.kw_licence,
    ),
    row(
        P::About,
        Spot::Credits,
        |s| s.about_credits,
        |s| s.made_by_others_d,
        |s| s.kw_credits,
    ),
];

// (hits are `u8`)
const _: () = assert!(INDEX.len() + SHEET.len() <= 256);

/// Every shortcut of the sheet as a search entry, built from the sheet itself (no second list).
pub static SHORTCUTS: [Entry; SHEET.len()] = shortcut_entries();

const fn shortcut_entries() -> [Entry; SHEET.len()] {
    const BLANK: Entry = page(P::Shortcuts, |s| s.settings_shortcuts, |s| s.page_shortcuts);
    let mut out = [BLANK; SHEET.len()];
    let mut i = 0;
    while i < SHEET.len() {
        out[i] = row(
            P::Shortcuts,
            Spot::Shortcut(i as u8),
            SHEET[i].label,
            |_| "",
            |_| "",
        );
        i += 1;
    }
    out
}

/// Every entry: the index, then the shortcuts. A hit is a position in this order.
fn all() -> impl Iterator<Item = &'static Entry> {
    INDEX.iter().chain(SHORTCUTS.iter())
}

/// The entry at position `i` of [`all`].
pub fn entry(i: usize) -> &'static Entry {
    INDEX.get(i).unwrap_or_else(|| &SHORTCUTS[i - INDEX.len()])
}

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
            hits: Vec::with_capacity(INDEX.len() + SHORTCUTS.len()),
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
        self.hits.iter().take(MAX_HITS).map(|i| entry(*i as usize))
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
    for (i, e) in all().enumerate() {
        if in_title(e) {
            out.push(i as u8);
        }
    }
    let titled = out.len();
    for (i, e) in all().enumerate() {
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
#[path = "settings_search_tests.rs"]
mod tests;
