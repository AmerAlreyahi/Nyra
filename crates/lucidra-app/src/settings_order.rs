// SPDX-License-Identifier: GPL-3.0-or-later
//! The rows of General, Player and Viewer, section by section, in the order the pages draw them
//! (AC-SET2-7). One list per page: the page is built from it, and a search hit scrolls to a row
//! by its place in it, so neither can drift from the other.
use crate::settings_search::{Spot, Words};

/// A section of a page: its heading and its rows.
pub struct Sect {
    pub head: Words,
    pub rows: &'static [Spot],
}

/// General.
pub const GENERAL: &[Sect] = &[
    Sect {
        head: |s| s.sec_startup,
        rows: &[Spot::StartPage, Spot::OpenAtLogin, Spot::CloseWindow],
    },
    Sect {
        head: |s| s.sec_language,
        rows: &[Spot::Language],
    },
    Sect {
        head: |s| s.sec_files,
        rows: &[Spot::OpenIn, Spot::AskTrash],
    },
    Sect {
        head: |s| s.sec_updates,
        rows: &[Spot::Updates],
    },
    Sect {
        head: |s| s.sec_battery,
        rows: &[Spot::Saver],
    },
    Sect {
        head: |s| s.sec_help,
        rows: &[Spot::OpenShortcuts, Spot::ShowWelcome],
    },
    Sect {
        head: |s| s.sec_reset,
        rows: &[Spot::Reset],
    },
];

pub const PLAYER: &[Sect] = &[
    Sect {
        head: |s| s.sec_playback,
        rows: &[Spot::Volume, Spot::Skip, Spot::MediaKeys],
    },
    Sect {
        head: |s| s.sec_video,
        rows: &[
            Spot::BarStyle,
            Spot::Hwdec,
            Spot::AutoNext,
            Spot::ResumeMode,
            Spot::KeepAwake,
            Spot::Smooth,
            Spot::KeepLinks,
        ],
    },
    Sect {
        head: |s| s.sec_tracks,
        rows: &[
            Spot::SubLang,
            Spot::AudioLang,
            Spot::SubSize,
            Spot::SubColour,
            Spot::SubBehind,
            Spot::SubPlace,
        ],
    },
    Sect {
        head: |s| s.p_sound,
        rows: &[Spot::Equaliser, Spot::Output],
    },
    Sect {
        head: |s| s.music,
        rows: &[Spot::Gapless, Spot::ReplayGain],
    },
];

pub const VIEWER: &[Sect] = &[
    Sect {
        head: |s| s.sec_browsing,
        rows: &[Spot::LoopEnds, Spot::KeepZoom, Spot::OpeningSize],
    },
    Sect {
        head: |s| s.v_slideshow,
        rows: &[
            Spot::SlideshowInterval,
            Spot::SlideshowShuffle,
            Spot::SlideshowTransition,
        ],
    },
];

/// Every row of `page`, top to bottom.
pub fn rows(page: &'static [Sect]) -> impl Iterator<Item = Spot> {
    page.iter().flat_map(|s| s.rows.iter().copied())
}

/// How far down its page `spot` sits, 0 (first row) to 1 (last), when it is on one of the three
/// pages (position ÷ (len − 1)).
pub fn along(spot: Spot) -> Option<f32> {
    [GENERAL, PLAYER, VIEWER].into_iter().find_map(|page| {
        let at = rows(page).position(|r| r == spot)?;
        Some(at as f32 / (rows(page).count() - 1) as f32)
    })
}
