// SPDX-License-Identifier: GPL-3.0-or-later
//! The cards' words: every figure, size, version and percentage goes through [`ltr`] so it reads
//! left to right inside Arabic text (spec ACT, AC-ACT-7c, guard `ac_act_guard_ltr_numbers`).
use std::time::{Duration, Instant};

use crate::activity::notices::{Notice, What};
use crate::activity::{Indexing, Run};
use crate::i18n::{self, Strings};
use crate::view::library::group;

/// `text` as its own left-to-right run (U+2066 … U+2069, as `view/found.rs`).
pub fn ltr(text: impl std::fmt::Display) -> String {
    format!("\u{2066}{text}\u{2069}")
}

/// `i18n::fmt` with every value as its own left-to-right run: the one way these views fill a
/// template (the guard scans for any other).
pub fn fmt(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    let wrapped: Vec<String> = args.iter().map(ltr).collect();
    let refs: Vec<&dyn std::fmt::Display> = wrapped.iter().map(|w| w as _).collect();
    // (a `%` right after a number belongs to its run: "59%", never "%59" in Arabic)
    i18n::fmt(template, &refs).replace("\u{2069}%", "%\u{2069}")
}

/// `i18n::fmt` for values that carry their own words and reading order: sizes made by
/// `library::bytes` (Arabic: the figure first, then its unit word) and counted words ("2
/// problems"); they are not isolated again.
pub fn fmt_raw(template: &str, args: &[&dyn std::fmt::Display]) -> String {
    i18n::fmt(template, args)
}

/// `59%` as a number the pill and the card show (no space: the Arabic table writes it the same).
pub fn percent(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// "1 problem", "2 problems", "3 problems" (Arabic: one, two, a few, many).
pub fn problems(n: u32, s: &Strings) -> String {
    match n {
        1 => s.act_problems_one.to_string(),
        2 => s.act_problems_two.to_string(),
        3..=10 => fmt(s.act_problems_few, &[&group(u64::from(n))]),
        _ => fmt(s.act_problems_many, &[&group(u64::from(n))]),
    }
}

/// "2 min ago" for a notice raised at `at`.
pub fn ago(at: Instant, now: Instant, s: &Strings) -> String {
    let secs = now.saturating_duration_since(at).as_secs();
    match secs {
        0..=59 => s.act_ago_now.to_string(),
        60..=3599 => fmt(s.act_ago_min, &[&(secs / 60)]),
        _ => fmt(s.act_ago_hour, &[&(secs / 3600)]),
    }
}

/// "About 18 min left", or "Working" until there is an estimate.
pub fn eta(left: Option<Duration>, s: &Strings) -> String {
    match left {
        Some(d) => fmt(s.act_eta, &[&crate::activity::eta::minutes(d)]),
        None => s.act_working.to_string(),
    }
}

/// The section's title and its line, by the run.
pub fn section(i: &Indexing, s: &Strings) -> (String, String) {
    match i.run {
        Run::Paused => (
            s.act_paused_title.to_string(),
            fmt(s.act_paused_sub, &[&percent(i.share)]),
        ),
        // (finished: "Indexing done", no estimate to give)
        Run::Done { .. } => (s.act_done_pill.to_string(), String::new()),
        _ => (s.act_indexing.to_string(), eta(i.eta, s)),
    }
}

/// A notice's title (what the history and the banner say first).
pub fn title(n: &Notice, s: &Strings) -> String {
    match &n.what {
        What::DriveOffline { drive, .. } => fmt(s.act_drive_off, &[drive]),
        What::Unreadable { count } => unreadable(*count, s),
        What::IndexingStopped { .. } => stopped(s),
        What::SaverOn => s.act_saver_on.to_string(),
        What::Copied => s.m_copied.to_string(),
        What::PathCopied => s.act_path_copied.to_string(),
        What::PlaylistEmpty => s.p_list_empty.to_string(),
        What::ServerLeft => s.srv_left.to_string(),
        What::ReadOnly => s.srv_read_only.to_string(),
        What::HeartFailed => s.srv_heart_failed.to_string(),
        What::DriveKeeps => s.cd_stuck.to_string(),
        What::UpdateReady { version } => fmt(s.act_ready, &[version]),
        What::Updated { version } => fmt(s.upd_done, &[version]),
        What::UpdateFailed => s.act_update_failed.to_string(),
        What::SidecarsFailed { count } => fmt(s.xmp_failed, &[&group(*count)]),
    }
}

/// A notice's detail after the title (the banner's " · …"), if it has one.
pub fn detail(n: &Notice, s: &Strings) -> Option<String> {
    match &n.what {
        What::DriveOffline { photos, .. } => Some(fmt(s.act_drive_off_d, &[&group(*photos)])),
        _ => None,
    }
}

/// "Indexing stopped".
pub fn stopped(s: &Strings) -> String {
    // (the pill's wording without its count: the first words of `act_error_pill`)
    s.act_error_pill
        .split(" · ")
        .next()
        .unwrap_or(s.act_error_pill)
        .to_string()
}

/// "3 files couldn't be read".
pub fn unreadable(n: u64, s: &Strings) -> String {
    match n {
        1 => s.act_unreadable_one.to_string(),
        2 => s.act_unreadable_two.to_string(),
        3..=10 => fmt(s.act_unreadable_few, &[&group(n)]),
        _ => fmt(s.act_unreadable_many, &[&group(n)]),
    }
}
