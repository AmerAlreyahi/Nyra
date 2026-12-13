//! AC-OLED-1 and AC-OLED-2 (spec `docs/specs/oled-mode.md`): the four mode cards and the Colour
//! theme section.

use lucidra_app::app::{Message, State};
use lucidra_core::settings::{Settings, ThemeMode};

fn state() -> State {
    State::new(Settings::default())
}

/// AC-OLED-1: Settings › Appearance › Mode offers Light · Dark · OLED · Auto in that order, named in
/// English and Arabic (فاتح · داكن · OLED · تلقائي); choosing a card sets that mode.
#[test]
fn ac_oled_1_four_mode_cards_in_order_in_both_languages() {
    use lucidra_app::view::settings::{MODE_ORDER, mode_words};
    assert_eq!(
        MODE_ORDER,
        [
            ThemeMode::Light,
            ThemeMode::Dark,
            ThemeMode::Oled,
            ThemeMode::Auto
        ]
    );
    for (lang, want) in [
        (
            lucidra_app::i18n::Lang::EN,
            ["Light", "Dark", "OLED", "Auto"],
        ),
        (
            lucidra_app::i18n::Lang::of("ar"),
            ["فاتح", "داكن", "OLED", "تلقائي"],
        ),
    ] {
        lucidra_app::i18n::set(lang);
        let got = MODE_ORDER.map(|m| mode_words(m, lucidra_app::i18n::s()).0);
        assert_eq!(got, want, "{lang:?}");
    }
    lucidra_app::i18n::set(lucidra_app::i18n::Lang::EN);
    let mut s = state();
    for mode in MODE_ORDER {
        let _ = s.update(Message::Mode(mode));
        assert_eq!(s.settings.appearance.mode, mode);
    }
    // the mode picks the theme: OLED ignores the colour picks
    let _ = s.update(Message::DarkTheme("emerald"));
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    assert_eq!(s.theme().id, "oled");
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    assert_eq!(s.theme().id, "emerald");
}

/// AC-OLED-2: the Colour theme section lists the themes for Light, Dark and Auto and, with OLED,
/// says the mode has its own look (one line) instead; the lists hold six dark and two light themes.
#[test]
fn ac_oled_2_colour_themes_hide_in_oled() {
    use lucidra_app::view::settings::lists_colour_themes;
    for mode in [ThemeMode::Light, ThemeMode::Dark, ThemeMode::Auto] {
        assert!(lists_colour_themes(mode), "{mode:?}");
    }
    assert!(!lists_colour_themes(ThemeMode::Oled));
    let themes = lucidra_kit::themes::THEMES;
    assert_eq!(themes.iter().filter(|t| !t.light).count(), 6);
    assert_eq!(themes.iter().filter(|t| t.light).count(), 2);
    assert!(themes.iter().all(|t| t.id != "midnight" && t.id != "oled"));
    for lang in [
        lucidra_app::i18n::Lang::EN,
        lucidra_app::i18n::Lang::of("ar"),
    ] {
        lucidra_app::i18n::set(lang);
        assert!(!lucidra_app::i18n::s().colour_theme_oled.is_empty());
    }
    lucidra_app::i18n::set(lucidra_app::i18n::Lang::EN);
}
