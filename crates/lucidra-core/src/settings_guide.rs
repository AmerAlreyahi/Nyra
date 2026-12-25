// SPDX-License-Identifier: GPL-3.0-or-later
//! What the welcome guide records and sets (docs/specs/onboarding.md, "Settings keys"): the
//! `[onboarding]` section (frozen once released, SEC-06) and the `[smart]` switches step 3 writes
//! (docs/specs/tagging.md). Reads are `lenient`: a wrong type is the key's default.
use serde::{Deserialize, Deserializer, Serialize};

use crate::settings::{lenient, lenient_true};

/// `[onboarding]`: the guide's own record. "Reset all settings" keeps all four (SET2).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Onboarding {
    /// The guide was finished or skipped: it never shows by itself again.
    #[serde(deserialize_with = "lenient")]
    pub done: bool,
    /// The coach mark or the tour was closed.
    #[serde(deserialize_with = "lenient")]
    pub coach_seen: bool,
    /// Detected folders the user unticked (the Timeline's folder offer stops listing them).
    #[serde(deserialize_with = "lenient_texts")]
    pub declined: Vec<String>,
    /// The version that was running when the guide or What's new was last closed.
    #[serde(deserialize_with = "lenient")]
    pub last_seen_version: String,
}

/// `[smart]`: what step 3 of the guide sets. The tagging work adds its other keys here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Smart {
    /// Smart categories (the model's, one 32 MB download).
    #[serde(deserialize_with = "lenient_true")]
    pub categories: bool,
    /// Group photos by face (off until the user turns it on and confirms).
    #[serde(deserialize_with = "lenient")]
    pub faces: bool,
    /// Keep working in the background when the window is closed.
    #[serde(deserialize_with = "lenient")]
    pub background: bool,
    /// What to index: photos, videos (Settings › Library › Smart categories).
    #[serde(deserialize_with = "lenient_true")]
    pub photos: bool,
    #[serde(deserialize_with = "lenient_true")]
    pub videos: bool,
    /// Write tags to XMP sidecars next to each photo (Settings › Library; AC-TAG-13; off by default).
    #[serde(deserialize_with = "lenient")]
    pub xmp: bool,
}

impl Default for Smart {
    fn default() -> Smart {
        Smart {
            categories: true,
            faces: false,
            background: false,
            photos: true,
            videos: true,
            xmp: false,
        }
    }
}

/// A list of texts: entries that are not text are dropped; anything else is empty.
fn lenient_texts<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(match toml::Value::deserialize(d)? {
        toml::Value::Array(items) => items
            .into_iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        _ => Vec::new(),
    })
}

#[cfg(test)]
#[path = "settings_guide_tests.rs"]
mod tests;
