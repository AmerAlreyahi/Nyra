// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::i18n::{LANGUAGES, Lang};

#[test]
fn civil_dates_round_trip() {
    for day in [-1000i64, 0, 59, 10_957, 20_428, 30_000] {
        let (y, m, d) = civil(day);
        assert_eq!(
            lucidra_media::image::probe::days_from_civil(y, i64::from(m), i64::from(d)),
            day
        );
    }
    assert_eq!(civil(0), (1970, 1, 1));
    assert_eq!(weekday(0), 4, "1970-01-01 was a Thursday");
    let day = lucidra_media::image::probe::days_from_civil(2026, 12, 6);
    assert_eq!(weekday(day), 0, "6 December 2026 is a Sunday");
}

#[test]
fn ac_lib_10_section_words_in_both_languages() {
    let today = lucidra_media::image::probe::days_from_civil(2026, 12, 7);
    i18n::set(Lang::EN);
    let s = i18n::s();
    assert_eq!(section_words(today, today, 7, s).0, "Today");
    assert_eq!(
        section_words(today - 1, today, 7, s),
        ("Yesterday".into(), "Sunday 6 December · 7 items".into())
    );
    assert_eq!(section_words(today - 3, today, 4, s).0, "Friday");
    assert_eq!(
        section_words(today - 30, today, 12, s),
        ("7 November".into(), "12 items".into())
    );
    assert_eq!(section_words(today - 400, today, 1, s).1, "1 item");
    assert!(section_words(today - 400, today, 1, s).0.ends_with("2025"));
    let ar = LANGUAGES[1].strings;
    assert_eq!(
        section_words(today, today, 2, ar).1,
        "الاثنين 7 ديسمبر · عنصران"
    );
    assert_eq!(items(7, ar), "7 عناصر");
    assert_eq!(items(12_480, ar), "12,480 عنصرًا");
}

#[test]
fn numbers_sizes_and_durations() {
    assert_eq!(group(12_480), "12,480");
    assert_eq!(group(3), "3");
    assert_eq!(group(1_234_567), "1,234,567");
    i18n::set(Lang::EN);
    assert_eq!(bytes(1_503_238_553, i18n::s()), "1.4 GB");
    assert_eq!(bytes(412 << 20, i18n::s()), "412 MB");
    // (ACT, AC-ACT-6a: a terabyte, and a round figure without its ".0")
    assert_eq!(bytes(1 << 40, i18n::s()), "1 TB");
    assert_eq!(bytes(1_503_238_553_600, i18n::s()), "1.4 TB");
    assert_eq!(bytes(412 << 20, LANGUAGES[1].strings), "412 ميغابايت");
    assert_eq!(duration(42_000), "0:42");
    assert_eq!(duration(728_000), "12:08");
    assert_eq!(duration(3_723_000), "1:02:03");
}
