// SPDX-License-Identifier: GPL-3.0-or-later
//! Dates, sizes and counts as words (section names, tooltips, the status line).

use super::*;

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
