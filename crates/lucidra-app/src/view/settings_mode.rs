//! Settings › Appearance › Mode: the four modes' order, names and what they do to the Colour theme
//! section (AC-OLED-1, AC-OLED-2; spec `docs/specs/oled-mode.md`).

use lucidra_core::settings::ThemeMode;

use crate::i18n::Strings;

/// The mode cards in their order (AC-OLED-1): Light, Dark, OLED, Auto.
pub const MODE_ORDER: [ThemeMode; 4] = [
    ThemeMode::Light,
    ThemeMode::Dark,
    ThemeMode::Oled,
    ThemeMode::Auto,
];

/// A mode's name and its one quiet line, in the app's language.
pub fn mode_words(mode: ThemeMode, s: &'static Strings) -> (&'static str, &'static str) {
    match mode {
        ThemeMode::Light => (s.mode_light, s.mode_light_d),
        ThemeMode::Dark => (s.mode_dark, s.mode_dark_d),
        ThemeMode::Oled => (s.mode_oled, s.mode_oled_d),
        ThemeMode::Auto => (s.mode_auto, s.mode_auto_d),
    }
}

/// Whether the Colour theme section lists the themes in `mode` (AC-OLED-2): OLED has its own look
/// and says so in one line instead.
pub fn lists_colour_themes(mode: ThemeMode) -> bool {
    mode != ThemeMode::Oled
}
