// SPDX-License-Identifier: GPL-3.0-or-later
//! The only place producer events become model changes (ADR 0027 §1): the library's scan events,
//! the user's pause / stop, and the timer that takes "done" away. Progress is coalesced by the
//! library's own throttles (every 512 files); nothing here polls.
use std::time::{Duration, Instant};

use lucidra_library::{Catalog, Progress, RootState};

use super::eta;
use super::model::{Activity, Indexing, Run, StageKind, StageState};
use super::notices::{Action, Key, New, Severity, What};

/// How long "done" shows after a run that did work (ADR 0027 §6).
pub const DONE_FOR: Duration = lucidra_kit::motion::ACTIVITY_DONE_FOR;

impl Activity {
    /// A scan reported progress: the Files stage and the overall share follow it.
    pub fn on_progress(&mut self, p: &Progress, now: Instant) {
        if self.stopped {
            return;
        }
        let i = match &mut self.indexing {
            // (a run that had finished: this is a new one)
            Some(i) if !matches!(i.run, Run::Done { .. }) => i,
            slot => slot.insert(Indexing::new(now)),
        };
        let of = p.of.max(1);
        i.folders = ((p.done_roots + 1).min(of), of);
        i.worked |= p.changed > 0;
        // (the library says whether the scan waits at its hold: Saver mode's, as opposed to the
        // user's Pause; "Run now anyway" lifts it, and the run goes on)
        match (p.paused, i.run) {
            (true, Run::Running) if self.saver => i.run = Run::SaverPaused,
            (false, Run::SaverPaused) => i.run = Run::Running,
            _ => {}
        }
        let failed = matches!(i.run, Run::Failed { .. });
        let files = i.stage_mut(StageKind::Files);
        files.done = p.done;
        files.total = p.found.max(p.done);
        files.share = ((p.done_roots as f32 + p.share()) / of as f32).min(1.0);
        if !failed {
            files.state = StageState::Working;
        }
        i.refresh_share();
        i.eta = eta::remaining(now.saturating_duration_since(i.started), i.share);
    }

    /// Every queued scan is done (or was stopped).
    pub fn on_idle(&mut self, now: Instant) {
        self.stopped = false;
        self.checked = Some(now);
        let Some(i) = &mut self.indexing else { return };
        match i.run {
            // (the failure and its notice stay until the user answers it)
            Run::Failed { .. } => {}
            _ if i.worked => {
                for s in &mut i.stages {
                    s.state = StageState::Done;
                    s.share = 1.0;
                }
                i.share = 1.0;
                i.eta = None;
                i.run = Run::Done { at: now };
            }
            // (an unchanged rescan says nothing: no check every launch)
            _ => self.indexing = None,
        }
    }

    /// The sidecar pass reported progress (AC-TAG-14d): its stage follows, alone when no scan runs.
    pub fn on_sidecars(&mut self, done: u64, total: u64, now: Instant) {
        if self.stopped {
            return;
        }
        let i = match &mut self.indexing {
            Some(i) if !matches!(i.run, Run::Done { .. }) => i,
            slot => {
                // (no scan: the run is the sidecar pass alone)
                let mut fresh = Indexing::new(now);
                fresh.stages.clear();
                slot.insert(fresh)
            }
        };
        i.worked = true;
        let failed = matches!(i.run, Run::Failed { .. });
        let st = i.stage_mut(StageKind::Sidecars);
        st.done = done;
        st.total = total.max(done);
        st.share = match total {
            0 => 0.0,
            t => (done as f32 / t as f32).min(1.0),
        };
        if !failed {
            st.state = StageState::Working;
        }
        i.refresh_share();
        i.eta = eta::remaining(now.saturating_duration_since(i.started), i.share);
    }

    /// The sidecar pass is over: its stage is done, and a run that was only the pass is "done" too.
    pub fn on_sidecars_idle(&mut self, now: Instant) {
        let Some(i) = &mut self.indexing else { return };
        let Some(st) = i.stages.iter_mut().find(|s| s.kind == StageKind::Sidecars) else {
            return;
        };
        st.state = StageState::Done;
        st.share = 1.0;
        if i.stages.iter().all(|s| s.kind == StageKind::Sidecars) && i.run == Run::Running {
            i.share = 1.0;
            i.eta = None;
            i.run = Run::Done { at: now };
        }
    }

    /// Sidecars could not be written ("3 sidecars couldn't be written"): a toast and the history.
    pub fn on_sidecars_failed(&mut self, count: u64, now: Instant) {
        self.notices.notify(
            New {
                key: Some(Key::Sidecars),
                ..New::info(What::SidecarsFailed { count })
            },
            now,
        );
    }

    /// Rows of a scan could not be written: the run stops and says so (an Error notice).
    pub fn on_write_failed(&mut self, now: Instant) {
        let i = self.indexing.get_or_insert_with(|| Indexing::new(now));
        i.run = Run::Failed { problems: 1 };
        for s in &mut i.stages {
            s.state = StageState::Stopped;
        }
        let done = i.stage_mut(StageKind::Files).done;
        self.raise_stopped(done, now);
    }

    fn raise_stopped(&mut self, done: u64, now: Instant) {
        self.notices.notify(
            New {
                what: What::IndexingStopped { done },
                severity: Severity::Error,
                key: Some(Key::Indexing),
                action: Some(Action::TryAgain),
                paths: Vec::new(),
            },
            now,
        );
    }

    /// A root finished scanning: files it could not read (0 clears the notice).
    pub fn on_unreadable(
        &mut self,
        root: i64,
        count: u64,
        sample: Vec<std::path::PathBuf>,
        now: Instant,
    ) {
        match count {
            0 => self.notices.resolve(Key::Unreadable(root)),
            count => {
                self.notices.notify(
                    New {
                        what: What::Unreadable { count },
                        severity: Severity::Warning,
                        key: Some(Key::Unreadable(root)),
                        action: Some(Action::Details),
                        paths: sample,
                    },
                    now,
                );
            }
        }
    }

    /// The roots' states or the catalog changed: a drive that is offline raises its notice (with
    /// its photo count), one that is back removes it. Safe to call again: the same state
    /// changes nothing.
    pub fn sync_roots(
        &mut self,
        states: &[(i64, RootState)],
        catalog: Option<&Catalog>,
        now: Instant,
    ) {
        for &(id, state) in states {
            let key = Key::DriveOffline(id);
            if state != RootState::Offline {
                self.notices.resolve(key);
                continue;
            }
            let at = catalog.and_then(|c| c.roots.iter().position(|r| r.id == id).map(|i| (c, i)));
            let (drive, photos) = match at {
                Some((c, i)) => (
                    drive_name(&c.roots[i].path),
                    u64::from(c.dirs[c.root_dirs[i] as usize].total),
                ),
                // (the catalog is not here yet: the next call fills the count in)
                None => (String::new(), 0),
            };
            self.notices.notify(
                New {
                    what: What::DriveOffline { drive, photos },
                    severity: Severity::Warning,
                    key: Some(key),
                    action: Some(Action::Show(id)),
                    paths: Vec::new(),
                },
                now,
            );
        }
    }

    /// The user pressed Pause (the section turns grey) or Resume.
    pub fn pause(&mut self, on: bool) {
        if let Some(i) = &mut self.indexing {
            match (i.run, on) {
                (Run::Running, true) => i.run = Run::Paused,
                (Run::Paused | Run::SaverPaused, false) => i.run = Run::Running,
                _ => {}
            }
        }
    }

    /// The user pressed Stop: the section goes, finished work is kept; the scan's last events
    /// are ignored until it reports idle.
    pub fn stop(&mut self) {
        self.indexing = None;
        self.stopped = true;
        self.notices.resolve(Key::Indexing);
    }

    /// Saver mode turned on or off (SAVER's message). It holds a running run and lets it go.
    pub fn set_saver(&mut self, on: bool) {
        self.saver = on;
        if let Some(i) = &mut self.indexing {
            match (i.run, on) {
                (Run::Running, true) => i.run = Run::SaverPaused,
                (Run::SaverPaused, false) => i.run = Run::Running,
                _ => {}
            }
        }
    }

    /// Closing the card on a finished run clears it (nothing left to announce).
    pub fn acknowledge(&mut self) {
        if matches!(
            self.indexing.as_ref().map(|i| i.run),
            Some(Run::Done { .. })
        ) {
            self.indexing = None;
        }
    }

    /// Whether a timer is wanted: a finished run that will leave, or a toast that will.
    pub fn needs_beat(&self) -> bool {
        self.notices.toast_expires()
            || self.update.moving()
            || matches!(
                self.indexing.as_ref().map(|i| i.run),
                Some(Run::Done { .. })
            )
    }

    /// The timer's beat: "done" and the toast leave when their time is up.
    pub fn tick(&mut self, now: Instant) {
        self.notices.expire(now);
        if let Some(Indexing {
            run: Run::Done { at },
            ..
        }) = &self.indexing
            && now.saturating_duration_since(*at) >= DONE_FOR
        {
            self.indexing = None;
        }
    }
}

/// How a drive is named in "Drive D: disconnected": its letter or share (Windows, from the path
/// alone), else the root folder's own name. No OS call: this runs on the UI thread.
fn drive_name(path: &std::path::Path) -> String {
    use lucidra_platform::disk::{Label, prefix_label};
    match prefix_label(path) {
        Some(Label::Letter(l)) => l.trim_end_matches(':').to_string(),
        Some(Label::Share(s)) => s,
        _ => path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        ),
    }
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
