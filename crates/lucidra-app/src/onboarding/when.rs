// SPDX-License-Identifier: GPL-3.0-or-later
//! What shows by itself at start-up (AC-ONBOARD-1): the guide, What's new, or nothing; never both.
use lucidra_core::settings::{Found, Settings};

/// What to open once the first frame is up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Show {
    Nothing,
    /// The welcome guide; `prefilled`: from a settings file that was already there (a user of the
    /// withdrawn first build, AC-ONBOARD-8's rule: the current settings, not the defaults).
    Guide {
        prefilled: bool,
    },
    /// What's new, after an update from this version.
    WhatsNew {
        from: String,
    },
}

/// `major.minor.patch` of `v` (a pre-release or build suffix is ignored; a part that is not a
/// number is 0).
pub fn parts(v: &str) -> [u32; 3] {
    let mut out = [0; 3];
    let core = v.split(['-', '+']).next().unwrap_or("");
    for (slot, part) in out.iter_mut().zip(core.split('.')) {
        *slot = part.trim().parse().unwrap_or(0);
    }
    out
}

/// What start-up shows, from what was read, the settings and the running `version`.
pub fn decide(found: &Found, settings: &Settings, version: &str) -> Show {
    let o = &settings.onboarding;
    match (o.done, o.last_seen_version.as_str()) {
        (false, _) => Show::Guide {
            prefilled: *found == Found::File,
        },
        (true, last) if !last.is_empty() && parts(last) < parts(version) => Show::WhatsNew {
            from: last.to_string(),
        },
        _ => Show::Nothing,
    }
}
