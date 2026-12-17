// SPDX-License-Identifier: GPL-3.0-or-later
//! The guide's state: the step, the draft of each choice, the folder list. Nothing here touches the
//! disk or the settings; `apply.rs` turns a draft into settings, `app/guide.rs` drives it.
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use lucidra_core::folders::{Found, Standard};
use lucidra_core::settings::{Appearance, Settings, Smart};

use super::count::{Count, Kind};
use super::steps::Step;

/// The three choices of step 3 and the update switch of step 5, as the user has them now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Draft {
    pub categories: bool,
    pub background: bool,
    pub faces: bool,
    pub update_check: bool,
}

impl Draft {
    /// The first run: smart categories and background work drawn on, faces off, updates on
    /// (D10: the stored default for background work is off; only Next writes it on). A reopened
    /// or pre-filled guide shows what the settings say.
    pub fn of(settings: &Settings, first_run: bool) -> Draft {
        match first_run {
            true => Draft {
                categories: true,
                background: true,
                faces: false,
                update_check: true,
            },
            false => Draft {
                categories: settings.smart.categories,
                background: settings.smart.background,
                faces: settings.smart.faces,
                update_check: settings.general.update_check,
            },
        }
    }
}

/// What the settings file keeps while the guide is open (AC-ONBOARD-5, guard 1): the previews and
/// the drafts that Next commits live in memory only; whatever else is saved meanwhile (a window
/// move) writes these as they were when the guide opened. Start or Skip lets go of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    pub appearance: Appearance,
    pub smart: Smart,
    pub update_check: bool,
}

impl Kept {
    pub fn of(s: &Settings) -> Kept {
        Kept {
            appearance: s.appearance.clone(),
            smart: s.smart.clone(),
            update_check: s.general.update_check,
        }
    }

    /// `settings` as the file keeps them.
    pub fn put(&self, settings: &mut Settings) {
        settings.appearance = self.appearance.clone();
        settings.smart = self.smart.clone();
        settings.general.update_check = self.update_check;
    }
}

/// A folder row of step 2.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    /// The path as shown (`~/Pictures`).
    pub shown: String,
    pub kind: Kind,
    pub ticked: bool,
    /// A folder the library already has (a reopened guide): ticked, and managed in Settings.
    pub locked: bool,
    pub count: Count,
    /// Name of a standard folder (the others show their last path part).
    pub standard: Option<Standard>,
}

impl Row {
    pub fn detected(f: &Found) -> Row {
        Row {
            path: f.path.clone(),
            shown: f.shown.clone(),
            kind: match f.kind {
                Standard::Pictures => Kind::Photos,
                Standard::Videos => Kind::Videos,
                Standard::Music => Kind::Songs,
            },
            ticked: f.ticked,
            locked: false,
            count: Count::Pending,
            standard: Some(f.kind),
        }
    }

    pub fn added(path: PathBuf) -> Row {
        Row {
            shown: path.display().to_string(),
            path,
            kind: Kind::Items,
            ticked: true,
            locked: false,
            count: Count::Pending,
            standard: None,
        }
    }

    /// A folder of the library, shown ticked and locked (a reopened guide, D5).
    pub fn in_library(path: PathBuf) -> Row {
        Row {
            locked: true,
            ..Row::added(path)
        }
    }
}

/// The guide while it is open.
#[derive(Debug)]
pub struct Guide {
    pub step: Step,
    /// Opened from Settings (or by a pre-filled start): no coach mark at the end (AC-ONBOARD-8).
    pub reopened: bool,
    pub draft: Draft,
    /// The folder detection is still running (step 2 shows skeleton rows).
    pub detecting: bool,
    pub rows: Vec<Row>,
    /// Step 2 was on screen (its folders are added only then, AC-ONBOARD-7).
    pub saw_folders: bool,
    /// The faces confirm card is open (the switch flips only after it).
    pub confirm_faces: bool,
    /// What the settings file keeps until the guide closes.
    pub keep: Kept,
    /// Stops the folder walk in progress (set when the guide leaves step 2 or closes).
    pub stop: Option<Arc<AtomicBool>>,
    /// Which walk answers count (an older one's answer is ignored).
    pub walk: u64,
}

impl Guide {
    pub fn new(settings: &Settings, first_run: bool, reopened: bool) -> Guide {
        Guide {
            step: Step::Welcome,
            reopened,
            draft: Draft::of(settings, first_run),
            detecting: true,
            rows: Vec::new(),
            saw_folders: false,
            confirm_faces: false,
            keep: Kept::of(settings),
            stop: None,
            walk: 0,
        }
    }

    /// Ticked folders the library does not have yet (what Start adds).
    pub fn to_add(&self) -> Vec<PathBuf> {
        (self.rows.iter())
            .filter(|r| r.ticked && !r.locked)
            .map(|r| r.path.clone())
            .collect()
    }

    /// Ticked folders, locked ones too (the Ready step's "3 folders").
    pub fn ticked(&self) -> usize {
        self.rows.iter().filter(|r| r.ticked).count()
    }

    /// Detected folders the user unticked (the Timeline stops offering them).
    pub fn declined(&self) -> Vec<PathBuf> {
        (self.rows.iter())
            .filter(|r| !r.ticked && !r.locked && r.standard.is_some())
            .map(|r| r.path.clone())
            .collect()
    }

    /// Stops the folder walk (a stale answer is ignored after this).
    pub fn stop_counting(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.walk += 1;
    }
}
