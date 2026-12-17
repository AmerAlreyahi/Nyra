// SPDX-License-Identifier: GPL-3.0-or-later
//! What the status surfaces know about the updater (ADR 0027 §5, AC-ACT-4): plain data written by
//! the shell's `updates` glue from the updater's answers; the pill, the card and Settings ›
//! Updates read it. No `lucidra_update` type is in it (guard `ac_act_guard_one_model`).
use std::time::Duration;

/// The updater's last word.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Update {
    /// Nothing known or nothing to say (no check yet, the switch is off, a Store copy).
    #[default]
    None,
    Checking,

    UpToDate {
        at: i64,
    },
    Downloading {
        version: String,
        got: u64,
        total: u64,
        /// The user pressed Pause: the `.part` waits for Resume.
        paused: bool,
        eta: Option<Duration>,
    },
    /// Downloaded and checked; installs on restart or quit.
    Ready {
        version: String,
    },
    /// Found, not downloaded (the switch is off, a metered connection, Saver): "Download (90 MB)".
    Available {
        version: String,
        mb: u32,
        why: Why,
    },
    Offline,
    /// Nyra was not installed by an installer: the package manager updates it.
    Unmanaged {
        version: String,
    },
    /// The update could not be verified or installed.
    Failed,
}

/// Why an available update was not downloaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Saver,
    Metered,
    SwitchOff,
}

impl Update {
    /// How much of the download is done (0..=1); 0 when nothing downloads.
    pub fn share(&self) -> f32 {
        match self {
            Update::Downloading { got, total, .. } if *total > 0 => {
                (*got as f32 / *total as f32).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    /// A download is moving (the card wants the 250 ms beat for its figures).
    pub fn moving(&self) -> bool {
        matches!(self, Update::Downloading { paused: false, .. })
    }

    /// The card has a section for it (a download or a restart), as opposed to a plain line.
    pub fn has_section(&self) -> bool {
        matches!(self, Update::Downloading { .. } | Update::Ready { .. })
    }
}

/// A button of the updates section or line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Pause,
    Resume,
    /// "Restart now": the card and the toast.
    Restart,
    /// "Later" on the ready section and the toast.
    Later,
    /// "Check now" (works with the switch off), and "Retry".
    Check,
    Download,
    /// "Release notes": the page of the version on its way (the browser).
    Notes,
    WhatsNew,
}
