// SPDX-License-Identifier: GPL-3.0-or-later
//! General › Updates' status row (AC-SET2-4): what the updater last said, as the words and buttons
//! of the spec's table. Pure data and text: the view does no I/O.
use crate::i18n::{self, Strings};
use crate::view::library::{civil, nth};

pub use crate::activity::upd::{Act, Why};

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
    /// A download is running (the card has its figures).
    Downloading {
        version: String,
    },
    Failed,
    /// Automatic checks are off and none was run by hand.
    Disabled,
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
    /// What the row says for the model's update state.
    pub fn of(u: &crate::activity::Update) -> UpdateRow {
        use crate::activity::Update as U;
        match u.clone() {
            U::None => UpdateRow::Idle,
            U::Checking => UpdateRow::Checking,
            // (no check yet on record: the version alone)
            U::UpToDate { at: 0 } => UpdateRow::Idle,
            // ponytail: UTC; the row says "today 09:12" for the day and time the check ran, and
            // there is no local-time source in the tree yet.
            U::UpToDate { at } => UpdateRow::UpToDate {
                checked: at,
                now: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(at, |d| d.as_secs() as i64),
            },
            U::Downloading { version, .. } => UpdateRow::Downloading { version },
            U::Ready { version } => UpdateRow::Ready { version },
            U::Available { version, mb, why } => UpdateRow::Available { version, mb, why },
            U::Offline => UpdateRow::Offline,
            U::Unmanaged { version } => UpdateRow::Unmanaged { version },
            U::Failed => UpdateRow::Failed,
        }
    }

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
            UpdateRow::Downloading { version: v } => (
                version(current),
                Some(i18n::fmt(s.act_downloading, &[v])),
                vec![],
                true,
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
