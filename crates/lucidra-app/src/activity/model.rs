// SPDX-License-Identifier: GPL-3.0-or-later
//! The activity model (ADR 0027): plain data, no iced, no I/O. Producers write it through
//! `feed`; the pill, the card, the banner and the toasts read it. Nothing here decides what is
//! shown first: that is `headline`.
use std::time::{Duration, Instant};

use super::notices::Notices;

/// The jobs of an indexing run, in drawing order (ADR 0027 §3). A stage exists only while its job
/// does: before the tagging helper lands the list is `[Files]` and every surface still works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum StageKind {
    Files,
    Thumbnails,
    Categories,
    Faces,
    /// Writing and reading XMP sidecars (AC-TAG-14d): a job of its own, not part of "organised".
    Sidecars,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageState {
    Waiting,
    Working,
    Done,
    Stopped,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    pub kind: StageKind,
    pub done: u64,
    pub total: u64,
    /// How far along it is (0..=1). Files counts across every folder of the round, so it is not
    /// `done / total` of the folder being walked.
    pub share: f32,
    pub state: StageState,
}

impl Stage {
    pub fn new(kind: StageKind) -> Stage {
        Stage {
            kind,
            done: 0,
            total: 0,
            share: 0.0,
            state: StageState::Waiting,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Run {
    Running,
    /// The user paused it.
    Paused,
    /// Saver mode holds it (ADR 0025).
    SaverPaused,
    Failed {
        problems: u32,
    },
    /// Finished having done work: shown for 5 s, then gone.
    Done {
        at: Instant,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Indexing {
    pub run: Run,
    pub stages: Vec<Stage>,
    /// The folder being scanned and how many there are in this round (`2 of 3 folders`).
    pub folders: (usize, usize),
    pub eta: Option<Duration>,
    /// The overall share, never lower than it has been in this run (ADR 0027 §4).
    pub share: f32,
    pub started: Instant,
    /// New or changed files were written: a finished run is announced only then.
    pub worked: bool,
}

impl Indexing {
    pub fn new(now: Instant) -> Indexing {
        Indexing {
            run: Run::Running,
            stages: vec![Stage::new(StageKind::Files)],
            folders: (1, 1),
            eta: None,
            share: 0.0,
            started: now,
            worked: false,
        }
    }

    /// The plain average of the shown stages' shares, raised into `share` (never lowered).
    // ponytail: a later root that finds more files makes the rest look shorter, which beats a
    // bar that jumps backwards (ADR 0027 §4).
    pub fn refresh_share(&mut self) {
        if self.stages.is_empty() {
            return;
        }
        let sum: f32 = self.stages.iter().map(|s| s.share).sum();
        self.share = self.share.max(sum / self.stages.len() as f32).min(1.0);
    }

    /// "N of M photos organised": the smallest `done` of the stages over the Files total (an item
    /// is organised when every stage is done for it; the stages run in order).
    pub fn organised(&self) -> (u64, u64) {
        let total = (self.stages.iter())
            .find(|s| s.kind == StageKind::Files)
            .map_or(0, |s| s.total);
        let done = (self.stages.iter())
            .filter(|s| s.kind != StageKind::Sidecars)
            .map(|s| s.done)
            .min()
            .unwrap_or(0);
        (done.min(total), total)
    }

    /// The stage of `kind`, made in drawing order when it is not there yet.
    pub fn stage_mut(&mut self, kind: StageKind) -> &mut Stage {
        let at = match self.stages.iter().position(|s| s.kind >= kind) {
            Some(i) if self.stages[i].kind == kind => i,
            Some(i) => {
                self.stages.insert(i, Stage::new(kind));
                i
            }
            None => {
                self.stages.push(Stage::new(kind));
                self.stages.len() - 1
            }
        };
        &mut self.stages[at]
    }

    pub fn percent(&self) -> u32 {
        (self.share.clamp(0.0, 1.0) * 100.0).round() as u32
    }
}

/// Everything the status surfaces read.
#[derive(Debug, Clone, Default)]
pub struct Activity {
    /// `None`: nothing ran this session, or "done" has cleared.
    pub indexing: Option<Indexing>,
    /// Saver mode is on (SAVER, `saver::active()`): the cards fall back to the flat face.
    pub saver: bool,
    pub notices: Notices,
    /// The updater's last word (written by `updates`; the pill and the card read it).
    pub update: super::upd::Update,
    /// The card's Details rows are open (remembered for the session).
    pub details: bool,
    /// The last scan that finished: the empty state's "last checked".
    pub checked: Option<Instant>,
    /// Stop was pressed: the scan's last in-flight progress must not bring the section back.
    pub stopped: bool,
}
