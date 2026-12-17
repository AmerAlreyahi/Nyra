use super::*;

const BIDI: [char; 11] = [
    '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}',
    '\u{2067}', '\u{2068}', '\u{2069}',
];

/// Every listed language has every string (none empty, none left in English where English
/// has words), with the same `{}` values, and no bidi control of its own.
#[test]
fn every_language_has_every_string() {
    let en = LANGUAGES[0].strings.all();
    for lang in &LANGUAGES {
        let all = lang.strings.all();
        assert_eq!(all.len(), en.len());
        for ((key, s), (_, e)) in all.iter().zip(&en) {
            assert!(!s.trim().is_empty(), "{}: {key} is empty", lang.code);
            assert_eq!(
                s.matches("{}").count(),
                e.matches("{}").count(),
                "{}: {key} has other values than English",
                lang.code
            );
            assert!(
                !s.contains(BIDI),
                "{}: {key} holds a bidi control",
                lang.code
            );
            // ("OLED" is the mode's name in Latin letters in every language; the guide's "n / 6 · Step" is
            // numbers and the step's own name)
            if lang.rtl && !matches!(*key, "mode_oled" | "ob_step") {
                assert!(
                    s.chars().any(lucidra_kit::dir::rtl_letter),
                    "{}: {key} is not translated: {s:?}",
                    lang.code
                );
            }
        }
    }
}

/// Every string is used by the shell (a dead string is deleted, not kept).
#[test]
fn every_string_is_used() {
    // every file under src/, whatever folder a feature's parts live in (ADR 0019)
    fn read_all(dir: &std::path::Path, src: &mut String) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                // (the string tables themselves are not uses)
                if p.file_name().is_none_or(|n| n != "i18n") {
                    read_all(&p, src);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                src.push_str(&std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    let mut src = String::new();
    read_all(std::path::Path::new("src"), &mut src);
    let unused: Vec<_> = (LANGUAGES[0].strings.all().into_iter())
        .map(|(k, _)| k)
        // ponytail: the picker shows each language by its own name only, so these two names
        // are unread; they stay because the owner's translated files carry them. Delete them
        // from every table and JSON when the owner agrees.
        .filter(|k| !matches!(*k, "lang_english" | "lang_arabic"))
        .filter(|k| !src.contains(&format!("s.{k}")) && !src.contains(&format!("s().{k}")))
        .collect();
    assert!(unused.is_empty(), "unused strings: {unused:?}");
}

#[test]
fn codes_pick_a_language_and_unknown_ones_fall_back_to_english() {
    assert_eq!(Lang::of("ar").code(), "ar");
    assert_eq!(Lang::of("ar-SA").code(), "ar");
    assert_eq!(Lang::of("EN_gb").code(), "en");
    assert_eq!(Lang::of("xx").code(), "en");
    assert_eq!(Lang::of("").code(), "en");
    assert!(Lang::of("ar").rtl());
    set(Lang::of("ar"));
    assert_eq!(s().settings, "الإعدادات");
    set(Lang::EN);
    assert_eq!(s().settings, "Settings");
    assert_eq!(fmt("{} themes", &[&9]), "9 themes");
    assert_eq!(Lang::of("ar").to_string(), "العربية");
}

/// AC-RENAME-A-1: the app is called Nyra (نيرا in Arabic): no user-visible string in any
/// language still says Lucidra, in Latin letters or in Arabic, and each names the app by the
/// language's own spelling.
#[test]
fn ac_rename_a_1_no_string_says_lucidra() {
    for lang in &LANGUAGES {
        for (key, s) in lang.strings.all() {
            let low = s.to_lowercase();
            assert!(
                !low.contains("lucidra") && !s.contains("لوسيدرا"),
                "{}: {key} still names the old app: {s:?}",
                lang.code
            );
        }
        let all = lang.strings.all();
        let named = if lang.rtl { "نيرا" } else { "Nyra" };
        assert!(
            all.iter()
                .any(|(k, s)| *k == "tray_show" && s.contains(named)),
            "{}: tray_show does not say {named}",
            lang.code
        );
    }
}
