// SPDX-License-Identifier: GPL-3.0-or-later
//! The updater as the app uses it: [`Updater::run`] is one blocking check-and-stage (called on a
//! short-lived thread, [`Updater::spawn`]); [`Updater::apply`] installs what is staged when Nyra
//! quits. All time and conditions come in as arguments (a clock, the switch, metered, Saver).
use std::path::{Path, PathBuf};
use std::sync::Arc;

use minisign_verify::PublicKey;

use crate::apply::{self, Applied, Live};
use crate::channel::{self, Channel};
use crate::download::{self, Hooks};
use crate::error::Error;
use crate::feed::{self, Found, Offer};
use crate::net::{Http, Net};
use crate::policy::{self, Trigger};
use crate::state::{self, Staged, State};
use crate::{keys, verify, version};

/// What the user's settings and the connection say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Settings › Network & privacy › the update check.
    pub enabled: bool,
    /// The connection is metered (Windows cost, NetworkManager): check, do not download.
    pub metered: bool,
    /// Saver mode (ADR 0025): the same.
    pub saver: bool,
}

/// What a run ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// The switch is off (and "Check now" was not pressed): nothing was called.
    Disabled,
    UpToDate,
    /// Downloaded, verified, installs when Nyra quits. `announce`: show the toast (once per version).
    Ready {
        version: String,
        notes: String,
        announce: bool,
    },
    /// Found, not downloaded (metered / Saver / switch off): "Download (N MB)".
    Available(Offer),
    /// Found, but Nyra was not installed by an installer: "Updates come from your package manager".
    Unmanaged {
        version: String,
    },
    /// The Store updates this copy.
    Store,
    Offline,
    /// The user paused the download; the `.part` waits for "Resume".
    Paused,
    /// Refused or failed; the string names the check.
    Failed(&'static str),
}

pub struct Updater {
    net: Arc<dyn Net>,
    releases: String,
    keys: Vec<PublicKey>,
    dir: PathBuf,
    running: String,
    channel: Channel,
}

impl Updater {
    /// The real updater: GitHub Releases, the built-in keys, the channel of the binary at `exe`.
    /// `dir` is `<cache>/updates`. With the `update-e2e` feature the feed, an extra key and the
    /// reported version can be overridden from the environment (CI's N to N+1 job only).
    pub fn production(dir: PathBuf, exe: &Path, running: &str) -> Updater {
        #[cfg(feature = "update-e2e")]
        if let Ok(feed) = std::env::var("NYRA_UPDATE_FEED") {
            let mut keys = keys::builtin();
            keys.extend(
                std::env::var("NYRA_UPDATE_KEY")
                    .ok()
                    .and_then(|k| PublicKey::from_base64(&k).ok()),
            );
            let running = std::env::var("NYRA_UPDATE_VERSION").unwrap_or_else(|_| running.into());
            return Updater::with(
                Arc::new(Http::insecure()),
                feed,
                keys,
                dir,
                &running,
                channel::detect(exe),
            );
        }
        Updater::with(
            Arc::new(Http::new()),
            crate::RELEASES.into(),
            keys::builtin(),
            dir,
            running,
            channel::detect(exe),
        )
    }

    pub fn with(
        net: Arc<dyn Net>,
        releases: String,
        keys: Vec<PublicKey>,
        dir: PathBuf,
        running: &str,
        channel: Channel,
    ) -> Updater {
        Updater {
            net,
            releases,
            keys,
            dir,
            running: running.into(),
            channel,
        }
    }

    pub fn channel(&self) -> Channel {
        self.channel
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A short-lived thread for [`Updater::run`]; it ends when the check does (0 threads at idle).
    pub fn spawn(
        self: Arc<Self>,
        trigger: Trigger,
        cfg: Config,
        now: u64,
        done: impl FnOnce(Status) + Send + 'static,
    ) -> std::io::Result<std::thread::JoinHandle<()>> {
        std::thread::Builder::new()
            .name("nyra-update".into())
            .spawn(move || done(self.run(trigger, cfg, now)))
    }

    /// One check-and-stage for `trigger` at Unix time `now`. Blocking: never call it from the UI
    /// thread. With the switch off (and not "Check now") no request is made, and anything staged
    /// is deleted.
    pub fn run(&self, trigger: Trigger, cfg: Config, now: u64) -> Status {
        self.run_with(trigger, cfg, now, &Hooks::none())
    }

    /// [`Updater::run`] with the download's progress and cancel (AC-ACT-4a).
    pub fn run_with(&self, trigger: Trigger, cfg: Config, now: u64, hooks: &Hooks) -> Status {
        let mut st = state::load(&self.dir);
        // (a staged update this version already is, or that no longer verifies, is dead weight)
        if st
            .staged
            .as_ref()
            .is_some_and(|s| !version::is_newer(&self.running, &s.version))
        {
            st.staged = None;
            download::discard(&self.dir);
        }
        if !cfg.enabled && trigger != Trigger::Manual {
            st.staged = None;
            download::discard(&self.dir);
            let _ = state::save(&self.dir, &st);
            return Status::Disabled;
        }
        if self.channel == Channel::Store {
            return Status::Store;
        }
        if !policy::should_check(cfg.enabled, trigger, &st, now) {
            return ready_or(&mut st, UpToDate);
        }
        let found = feed::check(
            &*self.net,
            &self.releases,
            &self.running,
            self.channel,
            &self.keys,
        );
        let status = match found {
            Err(e) => {
                st.last_fail = now;
                failed(e)
            }
            Ok(Found::UpToDate) => {
                st.last_ok = now;
                st.staged = None;
                download::discard(&self.dir);
                Status::UpToDate
            }
            Ok(Found::Newer(offer)) => {
                st.last_ok = now;
                self.found(&mut st, offer, cfg, trigger, hooks)
            }
        };
        let _ = state::save(&self.dir, &st);
        status
    }

    fn found(
        &self,
        st: &mut State,
        offer: Offer,
        cfg: Config,
        trigger: Trigger,
        hooks: &Hooks,
    ) -> Status {
        if !self.channel.self_updates() {
            return Status::Unmanaged {
                version: offer.version,
            };
        }
        let held_back = cfg.metered || cfg.saver || (!cfg.enabled && trigger == Trigger::Manual);
        if held_back {
            return Status::Available(offer);
        }
        self.stage(st, offer, hooks)
    }

    /// Downloads `offer` (the user pressed "Download"), then stages it.
    pub fn install_offer(&self, offer: Offer) -> Status {
        self.install_offer_with(offer, &Hooks::none())
    }

    /// [`Updater::install_offer`] with progress and cancel ("Download", "Resume").
    pub fn install_offer_with(&self, offer: Offer, hooks: &Hooks) -> Status {
        let mut st = state::load(&self.dir);
        let status = self.stage(&mut st, offer, hooks);
        let _ = state::save(&self.dir, &st);
        status
    }

    fn stage(&self, st: &mut State, offer: Offer, hooks: &Hooks) -> Status {
        match download::fetch(&*self.net, &self.dir, &offer, &self.keys, hooks) {
            Err(e) => failed(e),
            Ok(file) => {
                let announce = st.toasted.as_deref() != Some(&offer.version);
                st.toasted = Some(offer.version.clone());
                st.apply_failures = 0;
                st.staged = Some(Staged {
                    version: offer.version.clone(),
                    file,
                    notes: offer.notes.clone(),
                    sha256: offer.asset.sha256.clone(),
                });
                Status::Ready {
                    version: offer.version,
                    notes: offer.notes,
                    announce,
                }
            }
        }
    }

    /// The update waiting for the next quit, if any.
    pub fn staged(&self) -> Option<Staged> {
        state::load(&self.dir).staged
    }

    /// Whether this start runs a different version than the last one ("Updated to X").
    pub fn just_updated(&self) -> bool {
        let mut st = state::load(&self.dir);
        let was = st.last_version.replace(self.running.clone());
        let changed = was.as_deref().is_some_and(|w| w != self.running);
        if was.as_deref() != Some(&self.running) {
            let _ = state::save(&self.dir, &st);
        }
        changed
    }

    /// Installs the staged update (Nyra is quitting). `auto`: the quit-time attempt, which gives
    /// up after one retry; "Restart now" and "Retry" pass `false`. The file is checked against its
    /// signature again first. `Handed` means an installer was started: exit at once.
    pub fn apply(&self, live: &Live, relaunch: bool, auto: bool) -> Result<Applied, Error> {
        self.apply_gated(live, relaunch, auto, &mut || Ok(()))
    }

    pub fn apply_gated(
        &self,
        live: &Live,
        relaunch: bool,
        auto: bool,
        gate: apply::swap::Gate,
    ) -> Result<Applied, Error> {
        let mut st = state::load(&self.dir);
        let staged = st.staged.clone().ok_or(Error::Refused("nothing-staged"))?;
        if auto && st.apply_failures >= 2 {
            return Err(Error::Refused("failed-twice"));
        }
        if !version::is_newer(&self.running, &staged.version) {
            return Err(Error::Refused("not-newer"));
        }
        let outcome = std::fs::read_to_string(download::sig_path(&staged.file))
            .map_err(|_| Error::Refused("signature"))
            .and_then(|sig| verify::file(&self.keys, &staged.file, &staged.sha256, &sig))
            .and_then(|()| {
                apply::run(
                    self.channel,
                    &staged.file,
                    &staged.version,
                    live,
                    &self.dir,
                    relaunch,
                    gate,
                )
            });
        match &outcome {
            Ok(Applied::Swapped) => {
                st.staged = None;
                st.apply_failures = 0;
                download::discard(&self.dir);
            }
            Ok(Applied::Handed) => {}
            Err(Error::Refused(_)) => {
                // (it no longer verifies: gone, and checked for again at the next due check)
                st.staged = None;
                download::discard(&self.dir);
            }
            Err(_) => st.apply_failures += 1,
        }
        let _ = state::save(&self.dir, &st);
        outcome
    }

    /// `nyra --self-test-update`: check, download, verify and apply as on quit, in one go.
    pub fn self_test(&self, live: &Live, now: u64) -> Result<(), Error> {
        let cfg = Config {
            enabled: true,
            metered: false,
            saver: false,
        };
        match self.run(Trigger::Manual, cfg, now) {
            Status::Ready { .. } => self.apply(live, false, false).map(drop),
            Status::UpToDate => Err(Error::Refused("not-newer")),
            Status::Failed(c) => Err(Error::Refused(c)),
            Status::Offline => Err(Error::Offline("the feed is not reachable".into())),
            Status::Unmanaged { .. } => {
                Err(Error::Unsupported("unmanaged copy: nothing downloaded"))
            }
            _ => Err(Error::Unsupported("nothing to apply")),
        }
    }
}

use Status::UpToDate;

fn ready_or(st: &mut State, otherwise: Status) -> Status {
    match &st.staged {
        Some(s) => Status::Ready {
            version: s.version.clone(),
            notes: s.notes.clone(),
            announce: false,
        },
        None => otherwise,
    }
}

fn failed(e: Error) -> Status {
    match e {
        Error::Cancelled => Status::Paused,
        Error::Offline(_) => Status::Offline,
        e => Status::Failed(e.check()),
    }
}

#[cfg(test)]
#[path = "updater_tests.rs"]
mod tests;

/// A `.tar.gz` of `files`, for the other modules' tests.
#[cfg(test)]
pub(crate) fn tests_targz(files: &[(&str, &str)]) -> Vec<u8> {
    tests::targz(files)
}
