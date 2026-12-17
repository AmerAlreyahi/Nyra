// SPDX-License-Identifier: GPL-3.0-or-later
//! Every feature that uses the network (PRIVACY.md, AGENTS.md rule 4): Settings › Network &
//! privacy lists exactly these, each with its switch, all off by default. A feature that talks to
//! the network is added HERE in the same change (its words, where it goes, its setting); a test
//! fails when a network crate joins the dependency tree while this list is empty.
use lucidra_core::settings::Settings;

use crate::app::Message;
use crate::settings_search::Words;

/// One network feature: its name, what leaves the computer, where it goes, whether it is on.
pub struct Feature {
    pub name: Words,
    pub what: Words,
    pub whither: Words,
    pub on: fn(&Settings) -> bool,
    /// The switch in the table's state column: the message that turns the feature `on` or off
    /// (one message per setting, however many places show it: AC-SET2-4).
    pub set: fn(bool) -> Message,
    /// On in a fresh profile. Only the update check (owner exception to rule 4, 2026-12-17: ADR
    /// 0026); every other feature is off until the user turns it on.
    pub default_on: bool,
}

/// The update check (ADR 0026, `lucidra-update`): one request about once a day, at start-up and
/// when a window gains the focus, switch `general.update_check`.
///
/// ponytail: map tiles, online video links and self-hosted sources (board
/// `SettingsModal-Privacy`) join with their features, each as one entry here (its `set` message
/// included: the page draws the switch from it).
pub const FEATURES: [Feature; 1] = [Feature {
    name: |s| s.net_update_name,
    what: |s| s.net_update_what,
    whither: |s| s.net_update_whither,
    on: |s| s.general.update_check,
    set: Message::UpdateCheck,
    default_on: true,
}];

#[cfg(test)]
#[path = "network_tests.rs"]
pub(crate) mod tests;
