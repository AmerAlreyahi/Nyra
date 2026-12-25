use super::*;
use crate::i18n::{LANGUAGES, Lang};

fn titles(query: &str, lang: usize) -> Vec<&'static str> {
    let mut out = Vec::new();
    let s = LANGUAGES[lang].strings;
    find(query, s, LANGUAGES[0].strings, &mut out);
    out.iter().map(|i| (entry(*i as usize).title)(s)).collect()
}

#[test]
fn titles_match_first_then_the_rest_case_ignored() {
    assert_eq!(
        titles("LANGUAGE", 0),
        [
            "App language",
            "Preferred subtitle language",
            "Preferred audio language",
            "General"
        ]
    );
    assert_eq!(titles("  ", 0), Vec::<&str>::new());
    assert_eq!(titles("zzz", 0), Vec::<&str>::new());
    // every word, anywhere in the entry
    assert_eq!(titles("reduce anim", 0), ["Reduce motion"]);
    // keywords: a theme's name finds the colour themes
    assert_eq!(titles("sapphire", 0), ["Colour theme"]);
    // a server by its name, and by what it is
    assert_eq!(titles("jelly", 0), ["Jellyfin"]);
    assert!(titles("your own servers", 0).contains(&"Sources"));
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
