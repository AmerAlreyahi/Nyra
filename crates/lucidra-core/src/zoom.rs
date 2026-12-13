// SPDX-License-Identifier: GPL-3.0-or-later
//! The Timeline's zoom levels (docs/specs/timeline-zoom.md AC-TZ-2, AC-TZ-5): how big the tiles
//! are, or whether the page groups by month or by year. Stored per page in `[library]`
//! (`timeline_zoom`, `videos_zoom`); the sizes each level means live in the app's `zoom` folder.
use serde::{Deserialize, Serialize};

/// A zoom level, from the biggest tiles to the widest overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Zoom {
    Large,
    #[default]
    Medium,
    Small,
    Tiny,
    Months,
    Years,
}

impl Zoom {
    /// Every level, biggest tiles first.
    pub const ALL: [Zoom; 6] = [
        Zoom::Large,
        Zoom::Medium,
        Zoom::Small,
        Zoom::Tiny,
        Zoom::Months,
        Zoom::Years,
    ];

    fn at(self) -> usize {
        Zoom::ALL.iter().position(|z| *z == self).unwrap_or(1)
    }

    /// One step toward bigger tiles (pinch out, Ctrl + wheel up, Ctrl `=`); the biggest stays.
    pub fn bigger(self) -> Zoom {
        Zoom::ALL[self.at().saturating_sub(1)]
    }

    /// One step toward the overview (pinch in, Ctrl + wheel down, Ctrl `-`); the last stays.
    pub fn smaller(self) -> Zoom {
        Zoom::ALL[(self.at() + 1).min(Zoom::ALL.len() - 1)]
    }

    /// Whether the level groups by month or year (no day headings, no justified rows).
    pub fn is_overview(self) -> bool {
        matches!(self, Zoom::Months | Zoom::Years)
    }
}
