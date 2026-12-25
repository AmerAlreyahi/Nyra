//! The eight Latin-script languages (docs/specs: latin-langs, owner 2026-12-16): AC-LL-1..5.
use super::*;

/// The code of every table made by `scripts/i18n/import.py`.
const IMPORTED: [&str; 8] = ["de", "es", "fr", "id", "it", "ms", "pt-BR", "tr"];

fn language(code: &str) -> &'static Language {
    LANGUAGES.iter().find(|l| l.code == code).unwrap()
}

/// AC-LL-1: a table is exactly its JSON (what the import script wrote), key for key, in order,
/// and Settings lists the language under its own name.
#[test]
fn ac_ll_1_tables_match_their_json() {
    for code in IMPORTED {
        let path = format!("../../docs/translations/nyra-strings-{code}.json");
        let json: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let all = language(code).strings.all();
        assert_eq!(all.len(), json.len(), "{code}: other number of strings");
        // (the map is sorted; the import script keeps English's order)
        for (key, s) in all {
            assert_eq!(
                json.get(key).and_then(|v| v.as_str()),
                Some(s),
                "{code}: {key}"
            );
        }
    }
}

/// AC-LL-1: the names the language list shows.
#[test]
fn ac_ll_1_each_language_has_its_own_name() {
    let names: Vec<_> = CHOICES.iter().map(ToString::to_string).collect();
    assert_eq!(
        names,
        [
            "English",
            "العربية",
            "Deutsch",
            "Español",
            "Français",
            "Bahasa Indonesia",
            "Italiano",
            "Bahasa Melayu",
            "Português (Brasil)",
            "Türkçe"
        ]
    );
}

/// AC-LL-2: every value has as many `{}` as English, and `v_months` has 12 words.
#[test]
fn ac_ll_2_slots_match_english() {
    let en = LANGUAGES[0].strings.all();
    for lang in &LANGUAGES {
        for ((key, s), (_, e)) in lang.strings.all().iter().zip(&en) {
            assert_eq!(
                s.matches("{}").count(),
                e.matches("{}").count(),
                "{}: {key}",
                lang.code
            );
            if *key == "v_months" {
                assert_eq!(s.split(' ').count(), 12, "{}: v_months", lang.code);
            }
        }
    }
}

/// AC-LL-4: every character of every table is drawn by a bundled font: the Latin tables by
/// Inter, Arabic by Noto Sans Arabic (or Inter), the mono face for the rest.
#[test]
fn ac_ll_4_the_bundled_fonts_draw_every_letter() {
    let faces: Vec<_> = lucidra_kit::text::FONTS
        .iter()
        .skip(1)
        .map(|b| ttf_parser::Face::parse(b, 0).unwrap())
        .collect();
    let [inter, arabic, mono] = [&faces[0], &faces[1], &faces[2]];
    for lang in &LANGUAGES {
        for (key, s) in lang.strings.all() {
            for ch in s.chars().filter(|c| !c.is_control() && *c != ' ') {
                let own = match lang.rtl {
                    true => inter.glyph_index(ch).or(arabic.glyph_index(ch)),
                    false => inter.glyph_index(ch),
                };
                assert!(
                    own.or(mono.glyph_index(ch)).is_some(),
                    "{}: {key} has {ch:?} (U+{:04X}), which no bundled font draws",
                    lang.code,
                    ch as u32
                );
            }
        }
    }
}

/// AC-LL-5: a stored code gives its language, and a code of an old or newer file that the shell
/// does not have gives English.
#[test]
fn ac_ll_5_codes_round_trip_and_unknown_ones_fall_back() {
    for lang in &LANGUAGES {
        assert_eq!(Lang::of(lang.code).code(), lang.code);
    }
    assert_eq!(Lang::of("pt-BR").code(), "pt-BR");
    assert_eq!(Lang::of("pt_PT").code(), "pt-BR");
    assert_eq!(Lang::of("de-AT").code(), "de");
    assert_eq!(Lang::of("TR").code(), "tr");
    for unknown in ["", "xx", "klingon", "zh-CN", "-"] {
        assert_eq!(Lang::of(unknown), Lang::EN, "{unknown:?}");
    }
    assert!(!Lang::of("de").rtl());
}

/// AC-LL-5: the setting is saved as the language's code and read back; a file with a code the
/// shell lacks (a newer or hand-edited one) opens in English.
#[test]
fn ac_ll_5_the_setting_round_trips_through_the_file() {
    use lucidra_core::settings::{Settings, load, save};
    let dir = std::env::temp_dir().join(format!("nyra-ll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("settings.toml");
    for lang in &LANGUAGES {
        let mut s = Settings::default();
        s.appearance.language = Lang::of(lang.code).code().into();
        save(&path, &s).unwrap();
        let (back, _) = load(&path);
        assert_eq!(back.appearance.language, lang.code);
        assert_eq!(Lang::of(&back.appearance.language).code(), lang.code);
    }
    std::fs::write(&path, "[appearance]\nlanguage = \"xx\"\n").unwrap();
    let (old, _) = load(&path);
    assert_eq!(Lang::of(&old.appearance.language), Lang::EN);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Player review 6: the skip interval drives music only, and the row says so in every language.
#[test]
fn review_the_skip_interval_says_music_only() {
    let words = [
        ("en", "in music only"),
        ("ar", "في الموسيقى فقط"),
        ("de", "nur bei Musik"),
        ("es", "solo en música"),
        ("fr", "pour la musique seulement"),
        ("id", "hanya untuk musik"),
        ("it", "solo per la musica"),
        ("ms", "untuk muzik sahaja"),
        ("pt-BR", "somente em músicas"),
        ("tr", "yalnızca müzikte"),
    ];
    assert_eq!(words.len(), LANGUAGES.len());
    for (code, only) in words {
        let line = language(code).strings.skip_interval_d;
        assert!(line.ends_with(only), "{code}: {line}");
    }
}
