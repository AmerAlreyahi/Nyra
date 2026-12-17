// SPDX-License-Identifier: GPL-3.0-or-later
//! One updater job on its own thread, and what it shares with the window while it downloads: the
//! bytes so far, the offer, and the Pause flag (AC-ACT-4a). The window reads it on the card's
//! 250 ms beat while a download moves; nothing else polls.
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use lucidra_update::download::Hooks;
use lucidra_update::feed::Offer;
use lucidra_update::{Config, Trigger, Updater};

use super::Outcome;

/// What a download tells the window.
#[derive(Debug, Default)]
pub struct Shared {
    /// Pause: the download stops and keeps its `.part`.
    pub cancel: AtomicBool,
    pub got: AtomicU64,
    pub total: AtomicU64,
    /// The offer being downloaded (its version names the card; Resume needs it again).
    pub offer: Mutex<Option<Offer>>,
}

impl Shared {
    /// A new job starts: nothing known, not paused.
    pub fn reset(&self) {
        self.cancel.store(false, Ordering::Relaxed);
        self.got.store(0, Ordering::Relaxed);
        self.total.store(0, Ordering::Relaxed);
    }

    /// `(received, total)` so far.
    pub fn progress(&self) -> (u64, u64) {
        (
            self.got.load(Ordering::Relaxed),
            self.total.load(Ordering::Relaxed),
        )
    }

    pub fn offer(&self) -> Option<Offer> {
        self.offer.lock().ok()?.clone()
    }
}

/// What to do on the thread.
#[derive(Debug, Clone)]
pub enum Job {
    /// A check (and the download it finds, unless held back).
    Check(Trigger),
    /// "Download" / "Resume" of an offer already found.
    Download(Offer),
}

/// Runs `job` (blocking: the caller's thread is a short-lived one).
pub fn run(dir: &Path, job: Job, cfg: Config, shared: &Shared) -> Outcome {
    let trigger = match &job {
        Job::Check(t) => *t,
        Job::Download(_) => Trigger::Manual,
    };
    if trigger == Trigger::Start {
        lucidra_update::apply::pending::confirm(dir);
    }
    let u = Updater::production(dir.to_path_buf(), &super::exe(), env!("CARGO_PKG_VERSION"));
    let updated = trigger == Trigger::Start && u.just_updated();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let hooks = Hooks {
        on_offer: &|o| {
            if let Ok(mut slot) = shared.offer.lock() {
                *slot = Some(o.clone());
            }
            shared.total.store(o.asset.size, Ordering::Relaxed);
        },
        on_bytes: &|got, total| {
            shared.got.store(got, Ordering::Relaxed);
            shared.total.store(total, Ordering::Relaxed);
        },
        cancel: &shared.cancel,
    };
    let status = match job {
        Job::Check(t) => u.run_with(t, cfg, now, &hooks),
        Job::Download(offer) => {
            (hooks.on_offer)(&offer);
            u.install_offer_with(offer, &hooks)
        }
    };
    Outcome {
        status,
        updated,
        checked: lucidra_update::state::load(dir).last_ok,
    }
}
