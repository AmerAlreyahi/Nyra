// SPDX-License-Identifier: GPL-3.0-or-later
//! Automatic updates in the shell (ADR 0026, spec `docs/specs/updates.md`): what the window knows
//! about the updater and when it asks it. All work (the request, the files, the signature checks)
//! is `lucidra-update`'s and runs on a short-lived thread of its own (`jobs::blocking`): nothing
//! here touches the network or the disk, and nothing runs while the app idles.
//!
//! - a check after the first frame, and when a window gains the focus once the last one is 24 h
//!   old (no timers; the `Instant` gate below only saves a thread, the updater decides from its
//!   saved state);
//! - the download reports its bytes and can be paused (`job::Shared`, AC-ACT-4a); what the card,
//!   the pill and Settings say is `phase`, copied into the activity model by the shell;
//! - the staged update installs when Nyra closes (`Updates::on_quit`) or on "Restart now";
//! - the notices to raise (once per version "ready", "Updated to…", "Update failed") wait in
//!   `raise` for the shell, which raises them through `State::notify` (AC-ACT-4c).
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Task;
use lucidra_core::settings::Settings;
use lucidra_update::{Config, Status, Trigger, Updater};

use crate::activity::notices::{Action, Key, New, Severity, What};
use crate::activity::upd::{Update, Why};
use crate::app::Message;

pub mod job;

pub use job::{Job, Shared};

#[derive(Debug, Clone)]
pub enum Msg {
    /// A job ended.
    Checked(Box<Outcome>),
    /// The update was applied (or not) as Nyra closed; the app exits next.
    Applied,
    /// "Restart now": what the apply did.
    Restarted(Restart),
}

/// How "Restart now" ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    /// The new files are in place: this copy starts them and exits.
    Swapped,
    /// An installer was started: it relaunches, Nyra exits at once.
    Handed,
    Failed,
}

/// What a job on its thread found.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub status: Status,
    /// This start runs another version than the last one.
    pub updated: bool,
    /// When the last good check was, Unix seconds (0: never).
    pub checked: u64,
}

#[derive(Debug, Default)]
pub struct Updates {
    /// `<cache>/updates`; `None` = no updater in this run (goldens, tests, `--no-settings`).
    dir: Option<PathBuf>,
    busy: bool,
    /// No focus check before this (24 h after a good check, 1 h after a failed one).
    not_before: Option<Instant>,
    /// The version staged for the next quit.
    ready: Option<String>,
    /// What the card, the pill and Settings say (the shell copies it into the model).
    pub phase: Update,
    /// Notices to raise, taken by the shell after each message.
    pub raise: Vec<New>,
    shared: Arc<Shared>,
    /// The offer found and not downloaded yet, or paused: "Download" and "Resume" start it.
    offer: Option<lucidra_update::feed::Offer>,
    /// The download's pace: when we first saw it and how much it had then.
    pace: Option<(Instant, u64)>,
    /// A "Check now" is running.
    manual: bool,
}

impl Updates {
    /// The updater of a real run, its files in `<cache>/updates`.
    pub fn new(cache: Option<PathBuf>) -> Updates {
        Updates {
            dir: cache.map(|c| c.join("updates")),
            ..Updates::default()
        }
    }

    /// The check after the first frame.
    pub fn start(&mut self, settings: &Settings) -> Task<Message> {
        self.job(
            Job::Check(Trigger::Start),
            settings,
            lucidra_kit::motion::WARM_AFTER,
        )
    }

    /// A window gained the focus.
    pub fn on_focus(&mut self, settings: &Settings, now: Instant) -> Task<Message> {
        match self.not_before {
            Some(t) if now < t => Task::none(),
            _ => self.job(Job::Check(Trigger::Focus), settings, Duration::ZERO),
        }
    }

    /// "Check now" (works with the switch off) and "Retry".
    pub fn check_now(&mut self, settings: &Settings) -> Task<Message> {
        self.manual = true;
        if !self.busy && self.dir.is_some() {
            self.phase = Update::Checking;
        }
        self.job(Job::Check(Trigger::Manual), settings, Duration::ZERO)
    }

    /// "Download" (an update that was held back) and "Resume": the offer found, downloaded.
    pub fn download(&mut self, settings: &Settings) -> Task<Message> {
        let Some(offer) = self.offer.clone() else {
            return Task::none();
        };
        if self.busy {
            return Task::none();
        }
        self.phase = Update::Downloading {
            version: offer.version.clone(),
            got: 0,
            total: offer.asset.size,
            paused: false,
            eta: None,
        };
        self.pace = None;
        self.job(Job::Download(offer), settings, Duration::ZERO)
    }

    /// Pause: the download stops where it is and keeps its `.part`.
    // ponytail: a read that stalls on a dead connection ends at the network timeout, and a Resume
    // before that is ignored (`busy`); the card shows Resume at once.
    pub fn pause(&mut self) {
        self.shared
            .cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
        if let Update::Downloading { paused, eta, .. } = &mut self.phase {
            (*paused, *eta) = (true, None);
        }
    }

    fn job(&mut self, job: Job, settings: &Settings, wait: Duration) -> Task<Message> {
        let Some(dir) = self.dir.clone().filter(|_| !self.busy) else {
            return Task::none();
        };
        self.busy = true;
        self.shared.reset();
        let (cfg, shared) = (config(settings), self.shared.clone());
        Task::perform(
            crate::jobs::blocking("nyra-update", move || {
                std::thread::sleep(wait);
                job::run(&dir, job, cfg, &shared)
            }),
            |o| match o {
                Some(o) => Message::Updates(Msg::Checked(Box::new(o))),
                None => Message::Updates(Msg::Checked(Box::new(Outcome {
                    status: Status::Failed("thread"),
                    updated: false,
                    checked: 0,
                }))),
            },
        )
    }

    /// The card's beat while a download moves: the bytes so far and the time left.
    pub fn pull(&mut self, now: Instant) {
        if !self.busy {
            return;
        }
        let (got, total) = self.shared.progress();
        let Some(offer) = self.shared.offer().filter(|_| total > 0) else {
            return;
        };
        let (since, base) = *self.pace.get_or_insert((now, got));
        let paused = matches!(self.phase, Update::Downloading { paused: true, .. });
        // (the pace of this run so far, as indexing's estimate: none in its first seconds)
        let (moved, work) = (got.saturating_sub(base), total.saturating_sub(base));
        let eta = (!paused && work > 0)
            .then(|| {
                crate::activity::eta::remaining(
                    now.saturating_duration_since(since),
                    moved as f32 / work as f32,
                )
            })
            .flatten();
        self.phase = Update::Downloading {
            version: offer.version,
            got,
            total,
            paused,
            eta,
        };
    }

    pub fn update(&mut self, msg: Msg, now: Instant, settings: &Settings) {
        match msg {
            Msg::Applied | Msg::Restarted(Restart::Swapped | Restart::Handed) => {}
            Msg::Restarted(Restart::Failed) => self.failed(),
            Msg::Checked(o) => self.checked(*o, now, settings),
        }
    }

    fn checked(&mut self, o: Outcome, now: Instant, settings: &Settings) {
        self.busy = false;
        self.pace = None;
        let manual = std::mem::take(&mut self.manual);
        self.not_before = Some(now + lucidra_update::policy::wait_after(&o.status));
        self.ready = None;
        if o.updated {
            self.raise.push(New::info(What::Updated {
                version: env!("CARGO_PKG_VERSION").into(),
            }));
        }
        let (got, total) = self.shared.progress();
        self.phase = match o.status {
            Status::Ready {
                version, announce, ..
            } => {
                if announce && !o.updated {
                    self.raise.push(New::info(What::UpdateReady {
                        version: version.clone(),
                    }));
                }
                self.ready = Some(version.clone());
                self.offer = None;
                Update::Ready { version }
            }
            Status::Paused => Update::Downloading {
                // (an automatic download never set `self.offer`: Resume needs it)
                version: {
                    let offer = self.shared.offer();
                    self.offer = offer.clone().or(self.offer.take());
                    offer.map_or_else(String::new, |o| o.version)
                },
                got,
                total,
                paused: true,
                eta: None,
            },
            Status::UpToDate => Update::UpToDate {
                at: o.checked as i64,
            },
            Status::Available(offer) => {
                let (version, mb) = (offer.version.clone(), mb(offer.asset.size));
                self.offer = Some(offer);
                let why = match (settings.general.update_check, config(settings).saver) {
                    (false, _) => Why::SwitchOff,
                    (_, true) => Why::Saver,
                    _ => Why::Metered,
                };
                Update::Available { version, mb, why }
            }
            Status::Unmanaged { version } => Update::Unmanaged { version },
            Status::Offline => Update::Offline,
            // (a check that failed before anything was found says nothing, unless it was asked for)
            Status::Failed(_) if total == 0 && !manual => Update::None,
            Status::Failed(_) => {
                self.failed();
                return;
            }
            Status::Disabled | Status::Store => Update::None,
        };
    }

    /// The update could not be verified or installed: the card says so with Retry, and an Error
    /// notice puts it in the pill (AC-ACT-4f).
    fn failed(&mut self) {
        self.phase = Update::Failed;
        self.raise.push(New {
            what: What::UpdateFailed,
            severity: Severity::Error,
            key: Some(Key::Update),
            action: Some(Action::RetryUpdate),
            paths: Vec::new(),
        });
    }

    /// An update is staged: "Restart now" can install it.
    pub fn restartable(&self) -> bool {
        self.ready.is_some() && self.dir.is_some()
    }

    /// "Restart now": installs what is staged and relaunches (a thread; the answer is
    /// `Msg::Restarted`). `None` when nothing is staged or there is no updater.
    pub fn restart(&self) -> Option<Task<Message>> {
        let dir = self.dir.clone()?;
        self.ready.as_ref()?;
        Some(Task::perform(
            crate::jobs::blocking("nyra-apply", move || {
                let u = Updater::production(dir, &exe(), env!("CARGO_PKG_VERSION"));
                match u.apply(&lucidra_update::apply::Live::current(), true, false) {
                    Ok(lucidra_update::apply::Applied::Swapped) => Restart::Swapped,
                    Ok(lucidra_update::apply::Applied::Handed) => Restart::Handed,
                    Err(_) => Restart::Failed,
                }
            }),
            |r| Message::Updates(Msg::Restarted(r.unwrap_or(Restart::Failed))),
        ))
    }

    /// Nyra is closing: install what is staged (on a thread; the window is already gone). `None`
    /// when nothing is staged or the switch is off.
    pub fn on_quit(&self, settings: &Settings) -> Option<Task<Message>> {
        let dir = self.dir.clone()?;
        self.ready.as_ref()?;
        if !settings.general.update_check {
            return None;
        }
        Some(Task::perform(
            crate::jobs::blocking("nyra-apply", move || {
                let u = Updater::production(dir, &exe(), env!("CARGO_PKG_VERSION"));
                // ponytail: an apply that fails is retried once at the next quit by the updater;
                // the window is gone by now, so it says nothing (R3).
                let _ = u.apply(&lucidra_update::apply::Live::current(), false, true);
            }),
            |_| Message::Updates(Msg::Applied),
        ))
    }
}

/// Whole megabytes, at least 1 ("Download (90 MB)").
fn mb(bytes: u64) -> u32 {
    (bytes.div_ceil(1_000_000)).clamp(1, u64::from(u32::MAX)) as u32
}

pub(crate) fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

pub(crate) fn config(settings: &Settings) -> Config {
    Config {
        enabled: settings.general.update_check,
        // ponytail: no metered-connection source yet (ADR 0026 §6 reads Windows' connection cost
        // and NetworkManager's `Metered`): the updater takes it as an input, so wiring it later is
        // that one line. Saver mode is the app's one flag (`saver::active`).
        metered: false,
        saver: crate::saver::active(),
    }
}

/// `nyra --self-test-update`: the whole path once, applied as on quit (CI's N to N+1 job).
#[cfg(feature = "update-e2e")]
pub fn self_test() -> Result<(), lucidra_update::Error> {
    let dir = lucidra_core::paths::cache_dir()
        .ok_or(lucidra_update::Error::NotWritable)?
        .join("updates");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Updater::production(dir, &exe(), env!("CARGO_PKG_VERSION"))
        .self_test(&lucidra_update::apply::Live::current(), now)
}

/// Called first thing in `run`: a new version that never started well is put back by the updater
/// (two starts without the window opening); `true` = the old files are back and Nyra started
/// again from them, so this process should exit.
pub fn boot(cache: Option<PathBuf>) -> bool {
    use lucidra_update::apply::pending::{Start, on_start};
    let Some(dir) = cache.map(|c| c.join("updates")) else {
        return false;
    };
    match on_start(&dir) {
        Start::RolledBack => std::process::Command::new(exe())
            .args(std::env::args_os().skip(1))
            .spawn()
            .is_ok(),
        _ => false,
    }
}

#[cfg(test)]
#[path = "updates_tests.rs"]
mod tests;
