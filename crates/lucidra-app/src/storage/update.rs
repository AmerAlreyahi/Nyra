// SPDX-License-Identifier: GPL-3.0-or-later
//! The Storage card's messages (what they do is in `app/activity.rs`).
use super::probe::Probe;

#[derive(Debug, Clone)]
pub enum Msg {
    /// The probe's answer (the generation it was asked in: an older one is ignored).
    Probed(u64, Probe),
    /// "Clear cache…": the card closes and the confirm opens.
    AskClear,
    /// "Manage in Settings › Library": the card closes, that page opens.
    Manage,
}
