// SPDX-License-Identifier: GPL-3.0-or-later
//! General › Updates' status row (AC-SET2-4): what the updater last said, as the words and buttons
//! of the spec's table. Pure data and text: the view does no I/O.
use crate::i18n::{self, Strings};
use crate::view::library::{civil, nth};

/// Why an available update was not downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Saver,
    Metered,
    SwitchOff,
}

/// The updater's state as the row draws it.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum UpdateRow {
    /// Nothing is known (no updater yet): the version alone.
    #[default]
    Idle,
    Checking,
    /// `checked` and `now` are local-time seconds (the check's thread fills both).
    UpToDate {
        checked: i64,
        now: i64,
    },
    Ready {
        version: String,
    },
    Offline,
    Available {
        version: String,
        mb: u32,
        why: Why,
    },
    Unmanaged {
        version: String,
    },
    Failed,
    /// Automatic checks are off and none was run by hand.
    Disabled,
}

/// A button of the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// "Check now" / "Try again" (`Trigger::Manual`, works with the switch off).
    Check,
    Download,
    WhatsNew,
    /// "Restart to update": settings flushed, the staged update applied, relaunch.
    Restart,
}

/// What the row shows: the title, the line under it, and its buttons in reading order (the last
/// one is the main one). `enabled` is false for a button that cannot be pressed now.
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    pub title: String,
    pub line: Option<String>,
    pub buttons: Vec<(String, Act, bool)>,
    /// An indeterminate bar runs under the line (a check is running).
    pub busy: bool,
}

impl UpdateRow {
    /// The row's words for the running version `current`.
    pub fn words(&self, current: &str, s: &'static Strings) -> Words {
        let version = |v: &str| i18n::fmt(s.upd_version, &[&v]);
        let whats_new = || (s.upd_whats_new.to_string(), Act::WhatsNew, true);
        let check = |label: &str| (label.to_string(), Act::Check, true);
        let (title, line, buttons, busy) = match self {
            UpdateRow::Idle => (version(current), None, vec![whats_new()], false),
            UpdateRow::Checking => (
                version(current),
                Some(s.upd_checking.to_string()),
                vec![(s.upd_check_now.to_string(), Act::Check, false)],
                true,
            ),
            UpdateRow::UpToDate { checked, now } => (
                version(current),
                Some(i18n::fmt(s.upd_uptodate, &[&when(*checked, *now, s)])),
                vec![whats_new(), check(s.upd_check_now)],
                false,
            ),
            UpdateRow::Ready { version: v } => (
                i18n::fmt(s.upd_ready_t, &[v]),
                Some(s.upd_ready_d.to_string()),
                vec![whats_new(), (s.upd_restart.to_string(), Act::Restart, true)],
                false,
            ),
            UpdateRow::Offline => (
                s.upd_offline_t.to_string(),
                Some(s.upd_offline_d.to_string()),
                vec![check(s.try_again)],
                false,
            ),
            UpdateRow::Available {
                version: v,
                mb,
                why,
            } => (
                i18n::fmt(s.upd_available_t, &[v]),
                Some(
                    match why {
                        Why::Saver => s.upd_why_saver,
                        Why::Metered => s.upd_why_metered,
                        Why::SwitchOff => s.upd_why_off,
                    }
                    .to_string(),
                ),
                vec![
                    whats_new(),
                    (i18n::fmt(s.upd_download, &[mb]), Act::Download, true),
                ],
                false,
            ),
            UpdateRow::Unmanaged { version: v } => (
                i18n::fmt(s.upd_available_t, &[v]),
                Some(s.upd_unmanaged.to_string()),
                vec![whats_new()],
                false,
            ),
            UpdateRow::Failed => (
                s.upd_failed_t.to_string(),
                Some(s.upd_failed_d.to_string()),
                vec![check(s.try_again)],
                false,
            ),
            UpdateRow::Disabled => (
                version(current),
                Some(s.upd_off.to_string()),
                vec![check(s.upd_check_now)],
                false,
            ),
        };
        Words {
            title,
            line,
            buttons,
            busy,
        }
    }
}

/// "today 09:12", "yesterday 18:40", else "12 Dec" (local seconds; digits as they are).
pub fn when(checked: i64, now: i64, s: &Strings) -> String {
    let (day, today) = (checked.div_euclid(86_400), now.div_euclid(86_400));
    let secs = checked.rem_euclid(86_400);
    let time = format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60);
    match today - day {
        0 => i18n::fmt(s.upd_today, &[&time]),
        1 => i18n::fmt(s.upd_yesterday, &[&time]),
        _ => {
            let (_, month, d) = civil(day);
            format!("{d} {}", nth(s.v_months, month as usize - 1))
        }
    }
}
