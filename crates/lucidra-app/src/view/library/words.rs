// SPDX-License-Identifier: GPL-3.0-or-later
//! Dates, sizes and counts as words (section names, tooltips, the status line).

use super::folders::root_name;
use super::*;
use crate::library::sort::{self, Grade, Head};

/// Days since 1970-01-01 as (year, month 1–12, day 1–31) (H. Hinnant's `civil_from_days`).
pub fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

/// The weekday of a day (0 = Sunday; 1970-01-01 was a Thursday).
pub fn weekday(day: i64) -> usize {
    (day + 4).rem_euclid(7) as usize
}

pub(crate) fn nth(list: &'static str, i: usize) -> &'static str {
    list.split(' ').nth(i).unwrap_or("")
}

/// A section's heading and its line (`Today` / `Saturday 6 December · 7 items`; older than a
/// week: `4 December 2025` / `12 items`).
pub fn section_words(day: i64, today: i64, n: usize, s: &Strings) -> (String, String) {
    let (y, mo, d) = civil(day);
    let wd = nth(s.l_weekdays, weekday(day));
    let month = nth(s.l_months, mo as usize - 1);
    let count = items(n, s);
    // (the same order in both languages: `Saturday 6 December`, `السبت 6 ديسمبر`)
    let date = format!("{wd} {d} {month}");
    let ago = today - day;
    let head = match ago {
        0 => s.l_today.to_string(),
        1 => s.l_yesterday.to_string(),
        2..=6 => wd.to_string(),
        _ if civil(today).0 == y => format!("{d} {month}"),
        _ => format!("{d} {month} {y}"),
    };
    let line = match ago {
        0..=6 => format!("{date} · {count}"),
        _ => count,
    };
    (head, line)
}

/// "N items" (Arabic counts one, two, a few and many apart).
pub fn items(n: usize, s: &Strings) -> String {
    plural(
        n,
        [s.l_items_one, s.l_items_two, s.l_items_few, s.l_items_many],
    )
}

/// "N photos", or "N items" when some of them are videos.
pub fn counted(n: usize, videos: bool, s: &Strings) -> String {
    match videos {
        true => items(n, s),
        false => plural(
            n,
            [
                s.cats_photos_one,
                s.cats_photos_two,
                s.cats_photos_few,
                s.cats_photos_many,
            ],
        ),
    }
}

/// Picks `[one, two, few, many]` for `n`. Few is Arabic's 3 to 10, also 103 to 110 and so on.
pub fn plural(n: usize, [one, two, few, many]: [&str; 4]) -> String {
    match n {
        1 => one.to_string(),
        2 => two.to_string(),
        _ if matches!(n % 100, 3..=10) => i18n::fmt(few, &[&group(n as u64)]),
        _ => i18n::fmt(many, &[&group(n as u64)]),
    }
}

/// `12,480` (the design's grouping, in both languages).
pub fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// `1.4 TB`, `412 GB`, `86 KB` (Arabic: its own unit words, so the figure stays before them in a
/// right-to-left line).
pub fn bytes(n: u64, s: &Strings) -> String {
    let units = [
        (s.u_tb, 1u64 << 40),
        (s.u_gb, 1 << 30),
        (s.u_mb, 1 << 20),
        (s.u_kb, 1 << 10),
    ];
    for (unit, size) in units {
        if n >= size {
            let v = n as f64 / size as f64;
            // ("1.0" is "1": a drive of 1 TB, as the Storage card's board says)
            let figure = match v < 10.0 {
                true => format!("{v:.1}").trim_end_matches(".0").to_string(),
                false => format!("{v:.0}"),
            };
            return i18n::fmt(unit, &[&figure]);
        }
    }
    i18n::fmt(s.u_b, &[&n])
}

/// `0:42`, `12:08`, `1:02:03`.
pub fn duration(ms: u32) -> String {
    let s = ms / 1000;
    match s >= 3600 {
        true => format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60),
        false => format!("{}:{:02}", s / 60, s % 60),
    }
}

/// A sorted page's heading (docs/specs/sorting.md): `Over 1 GB`, `B`, `1080p`, `JPEG`.
pub fn head_words(head: &Head, state: &State, s: &Strings) -> String {
    let under = |words: String| i18n::fmt(s.so_under, &[&words]);
    let over = |words: String| i18n::fmt(s.so_over, &[&words]);
    let range = |low: &str, high: &str| i18n::fmt(s.so_range, &[&low, &high]);
    match head {
        Head::Letter(c) => c.to_string(),
        Head::Figure => "0–9".into(),
        Head::Sign => "#".into(),
        Head::Size(0) => over(bytes(sort::SIZES[0], s)),
        Head::Size(n) => match sort::SIZES.get(*n) {
            None => under(bytes(sort::SIZES[n - 1], s)),
            // (one unit is said once: "16 to 100 MB", and "100 MB to 1 GB")
            Some(&low) => {
                let high = sort::SIZES[n - 1];
                match (low >> 20, high >> 20) {
                    (a, 0..1024) => range(&a.to_string(), &bytes(high, s)),
                    _ => range(&bytes(low, s), &bytes(high, s)),
                }
            }
        },
        Head::Pixels(n) => bands(&sort::PIXELS, *n, 1_000_000, s.so_mp, s),
        Head::Length(n) => bands(&sort::LENGTHS, *n, 60_000, s.minutes, s),
        Head::Grade(Grade::VeryHigh) => s.so_very_high.into(),
        Head::Grade(Grade::High) => s.so_high.into(),
        Head::Grade(Grade::Medium) => s.so_medium.into(),
        Head::Grade(Grade::Low) => s.so_low.into(),
        Head::Lines(0) => under("720p".into()),
        Head::Lines(4320) => "8K".into(),
        Head::Lines(2160) => "4K".into(),
        Head::Lines(n) => format!("{n}p"),
        Head::Type(t) => t.to_string(),
        Head::Folder(d) => {
            let Some(cat) = state.library.catalog.as_ref() else {
                return String::new();
            };
            match cat.dirs.get(*d as usize) {
                Some(x) if x.parent.is_some() => x.name.to_string_lossy().into_owned(),
                Some(x) => root_name(state, &cat.roots[x.root as usize].path),
                None => String::new(),
            }
        }
        Head::Unknown => s.so_unknown.into(),
    }
}

/// Band `n` of `all` (the highest first) in `each`, with the unit's words `unit`.
fn bands(all: &[u64], n: usize, each: u64, unit: &str, s: &Strings) -> String {
    let with = |v: u64| i18n::fmt(unit, &[&(v / each)]);
    match (n, all.get(n)) {
        (0, _) => i18n::fmt(s.so_over, &[&with(all[0])]),
        (_, None) => i18n::fmt(s.so_under, &[&with(all[all.len() - 1])]),
        (_, Some(low)) => i18n::fmt(s.so_range, &[&(low / each), &with(all[n - 1])]),
    }
}
