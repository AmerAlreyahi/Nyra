// SPDX-License-Identifier: GPL-3.0-or-later
//! Every feature that uses the network (PRIVACY.md, AGENTS.md rule 4): Settings › Network &
//! privacy lists exactly these, each with its switch, all off by default. A feature that talks to
//! the network is added HERE in the same change (its words, where it goes, its setting); a test
//! fails when a network crate joins the dependency tree while this list is empty.
use lucidra_core::settings::Settings;

use crate::settings_search::Words;

/// One network feature: its name, what leaves the computer, where it goes, whether it is on.
pub struct Feature {
    pub name: Words,
    pub what: Words,
    pub whither: Words,
    pub on: fn(&Settings) -> bool,
}

/// The model download of Smart categories (ADR 0022 §9): one request for one file, made only when
/// the user presses a button that names its size (AC-TAG-7a). It never runs on its own, so it is
/// never "on".
///
/// ponytail: the update check, map tiles, online video links and self-hosted sources (board
/// `SettingsModal-Privacy`) arrive with their features, each as one entry here plus a switch row.
pub const FEATURES: [Feature; 2] = [
    Feature {
        name: |s| s.net_model_name,
        what: |s| s.net_model_what,
        whither: |s| s.net_model_whither,
        on: |_| false,
    },
    // the faces pack (docs/specs/people.md AC-PEOPLE-1b): the opt-in card's action is the consent
    Feature {
        name: |s| s.net_faces_name,
        what: |s| s.net_faces_what,
        whither: |s| s.net_faces_whither,
        on: |_| false,
    },
];

#[cfg(test)]
#[path = "network_tests.rs"]
pub(crate) mod tests;
