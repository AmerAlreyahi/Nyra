// SPDX-License-Identifier: GPL-3.0-or-later
//! Automatic updates in the shell (ADR 0026, spec `docs/specs/updates.md`): what the window knows
//! about the updater and when it asks it. All work (the request, the files, the signature checks)
//! is `lucidra-update`'s and runs on a short-lived thread of its own (`jobs::blocking`): nothing
//! here touches the network or the disk, and nothing runs while the app idles.
//!
//! - a check after the first frame, and when a window gains the focus once the last one is 24 h
//!   old (no timers; the `Instant` gate below only saves a thread, the updater decides from its
//!   saved state);
//! - the staged update installs when Nyra closes (`Updates::on_quit`);
//! - one quiet toast per version ("Nyra 0.3.0 is ready…") and one after an update ("Updated to…").
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Task;
use lucidra_core::settings::Settings;
use lucidra_update::{Config, Status, Trigger, Updater};

use crate::app::Message;

pub mod view;

#[derive(Debug, Clone)]
pub enum Msg {
    /// A check ended.
    Checked(Box<Outcome>),
    /// The toast's Dismiss.
    Dismiss,
    /// The update was applied (or not) as Nyra closed; the app exits next.
    Applied,
}

/// What a check on its thread found.
#[derive(Debug, Clone)]
pub struct Outcome {
    pub status: Status,
    /// This start runs another version than the last one.
    pub updated: bool,
}

/// The one notice at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice {
    /// "Nyra X is ready. It installs when you close Nyra."
    Ready(String),
    /// "Updated to Nyra X".
    Updated(String),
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
    pub notice: Option<Notice>,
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
        self.check(
            Trigger::Start,
            settings,
            lucidra_kit::motion::WARM_AFTER,
            Instant::now(),
        )
    }

    /// A window gained the focus.
    pub fn on_focus(&mut self, settings: &Settings, now: Instant) -> Task<Message> {
        match self.not_before {
            Some(t) if now < t => Task::none(),
            _ => self.check(Trigger::Focus, settings, Duration::ZERO, now),
        }
    }

    fn check(
        &mut self,
        trigger: Trigger,
        settings: &Settings,
        wait: Duration,
        _now: Instant,
    ) -> Task<Message> {
        let Some(dir) = self.dir.clone().filter(|_| !self.busy) else {
            return Task::none();
        };
        self.busy = true;
        let cfg = config(settings);
        Task::perform(
            crate::jobs::blocking("nyra-update", move || {
                std::thread::sleep(wait);
                run(&dir, trigger, cfg)
            }),
            |o| match o {
                Some(o) => Message::Updates(Msg::Checked(Box::new(o))),
                None => Message::Updates(Msg::Dismiss),
            },
        )
    }

    pub fn update(&mut self, msg: Msg, now: Instant) {
        match msg {
            Msg::Dismiss => self.notice = None,
            Msg::Applied => {}
            Msg::Checked(o) => {
                self.busy = false;
                self.not_before = Some(now + lucidra_update::policy::wait_after(&o.status));
                self.ready = None;
                if o.updated {
                    self.notice = Some(Notice::Updated(env!("CARGO_PKG_VERSION").into()));
                }
                if let Status::Ready {
                    version, announce, ..
                } = o.status
                {
                    if announce && !o.updated {
                        self.notice = Some(Notice::Ready(version.clone()));
                    }
                    self.ready = Some(version);
                }
            }
        }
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
                // it says nothing here (the Updates row that shows "Update failed · Retry" is
                // not approved yet).
                let _ = u.apply(&lucidra_update::apply::Live::current(), false, true);
            }),
            |_| Message::Updates(Msg::Applied),
        ))
    }
}

fn exe() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

fn config(settings: &Settings) -> Config {
    Config {
        enabled: settings.general.update_check,
        // ponytail: no metered-connection or Saver-mode source yet (ADR 0026 §6 reads Windows'
        // connection cost and NetworkManager's `Metered`; ADR 0025's Saver is not built): the
        // updater takes both as inputs, so wiring them later is these two lines.
        metered: false,
        saver: false,
    }
}

/// One check, on its own thread: the new version's first good start clears the swap's `.old`
/// copies, "Updated to" is noticed, and the updater decides whether to call the network.
fn run(dir: &std::path::Path, trigger: Trigger, cfg: Config) -> Outcome {
    if trigger == Trigger::Start {
        lucidra_update::apply::pending::confirm(dir);
    }
    let u = Updater::production(dir.to_path_buf(), &exe(), env!("CARGO_PKG_VERSION"));
    let updated = trigger == Trigger::Start && u.just_updated();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Outcome {
        status: u.run(trigger, cfg, now),
        updated,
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
