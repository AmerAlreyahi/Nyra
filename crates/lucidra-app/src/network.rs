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

/// ponytail: empty because no network feature is built yet (the update check, map tiles, online
/// video links and self-hosted sources are on the board `SettingsModal-Privacy` and arrive with
/// their features, each as one entry here plus a switch row in the page).
pub const FEATURES: [Feature; 0] = [];

#[cfg(test)]
#[path = "network_tests.rs"]
pub(crate) mod tests;
