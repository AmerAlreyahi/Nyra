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
    /// (one message per setting, however many places show it: AC-SET2-4). `None`: it has no
    /// setting (a download the user asks for each time).
    pub set: Option<fn(bool) -> Message>,
    /// On in a fresh profile. Only the update check (owner exception to rule 4, 2026-12-17: ADR
    /// 0026); every other feature is off until the user turns it on.
    pub default_on: bool,
}

/// The update check (ADR 0026, `lucidra-update`): one request about once a day, at start-up and
/// when a window gains the focus, switch `general.update_check`; and the model download of Smart
/// categories (ADR 0022 §9): one request for one file, made only when the user presses a button
/// that names its size (AC-TAG-7a). It never runs on its own, so it is never "on" and has no
/// switch.
///
/// ponytail: map tiles (board
/// `SettingsModal-Privacy`) join with their feature, each as one entry here (its `set` message
/// included: the page draws the switch from it).
pub const FEATURES: [Feature; 7] = [
    Feature {
        name: |s| s.net_update_name,
        what: |s| s.net_update_what,
        whither: |s| s.net_update_whither,
        on: |s| s.general.update_check,
        set: Some(Message::UpdateCheck),
        default_on: true,
    },
    Feature {
        name: |s| s.net_model_name,
        what: |s| s.net_model_what,
        whither: |s| s.net_model_whither,
        on: |_| false,
        set: None,
        default_on: false,
    },
    // the user's own servers (docs/specs/immich.md): connected and disconnected in Settings › Sources
    Feature {
        name: |s| s.net_srv_name,
        what: |s| s.net_srv_what,
        whither: |s| s.net_srv_whither,
        on: |s| !s.servers.is_empty(),
        set: None,
        default_on: false,
    },
    // "Open a link" (docs/specs/player-features.md AC-PF-9): Open, or the link's row, is the consent
    Feature {
        name: |s| s.net_link_name,
        what: |s| s.net_link_what,
        whither: |s| s.net_link_whither,
        on: |_| false,
        set: None,
        default_on: false,
    },
    // the faces pack (docs/specs/people.md AC-PEOPLE-1b): the opt-in card's action is the consent
    Feature {
        name: |s| s.net_faces_name,
        what: |s| s.net_faces_what,
        whither: |s| s.net_faces_whither,
        on: |_| false,
        set: None,
        default_on: false,
    },
    // an audio CD's song names (docs/specs/audio-cds.md AC-CD-6): the dialog's Find is the consent
    Feature {
        name: |s| s.net_cd_name,
        what: |s| s.net_cd_what,
        whither: |s| s.net_cd_whither,
        on: |_| false,
        set: None,
        default_on: false,
    },
    // a film on a TV (docs/specs/cast.md AC-CAST-12): the page looks while it is open, pressing a TV is the consent
    Feature {
        name: |s| s.net_tv_name,
        what: |s| s.net_tv_what,
        whither: |s| s.net_tv_whither,
        on: |_| false,
        set: None,
        default_on: false,
    },
];

#[cfg(test)]
#[path = "network_tests.rs"]
pub(crate) mod tests;
