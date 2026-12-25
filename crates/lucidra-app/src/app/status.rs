// SPDX-License-Identifier: GPL-3.0-or-later
//! The shell's side of the activity model (spec ACT): the library's events become model changes
//! (`activity::feed`), the pill's and cards' messages act on the library and Settings, and the
//! Storage probe runs off the UI thread. Nothing here draws; nothing polls.
use std::time::Instant;

use iced::Task;
use lucidra_library::{Cmd, Event};

use super::*;
use crate::activity::{self, Action, Card, Key, New, Notice, Run};
use crate::jobs;
use crate::storage::{self, probe};

impl State {
    /// Raises a notice (the one entry: guard `ac_act_guard_one_notify`).
    pub fn notify(&mut self, n: New) {
        self.activity.notices.notify(n, Instant::now());
    }

    /// A server's first sync is a long run: the pill shows it as it shows a folder's, unless a folder is
    /// being read, which has the place. `None`: a sync ended.
    pub(crate) fn feed_sync(&mut self, step: Option<lucidra_library::remote::Step>) {
        if self.library.progress.is_some() {
            return;
        }
        match step {
            Some(step) => {
                let p = lucidra_library::Progress {
                    root: 0,
                    of: 1,
                    done_roots: 0,
                    found: step.of,
                    done: step.done.min(step.of),
                    changed: step.done,
                    walked: true,
                    paused: false,
                };
                self.activity.on_progress(&p, self.now);
            }
            None => self.activity.on_idle(self.now),
        }
        let share = self.activity.indexing.as_ref().map_or(0.0, |i| i.share);
        self.index_share.set([share], self.now);
    }

    /// Follows a library event: the pill, the notices and the Storage figures (after the library
    /// itself took it, so the catalog and the roots' states are current).
    pub(super) fn feed_library(&mut self, e: Event) -> Task<Message> {
        let now = self.now;
        let mut look = Task::none();
        match e {
            Event::Progress(p) => self.activity.on_progress(&p, now),
            Event::Idle => {
                self.activity.on_idle(now);
                look = self.servers_look();
            }
            Event::WriteFailed(_) => self.activity.on_write_failed(now),
            Event::Unreadable {
                root,
                count,
                sample,
            } => self.activity.on_unreadable(root, count, sample, now),
            Event::SidecarProgress { done, total } => self.activity.on_sidecars(done, total, now),
            Event::SidecarIdle => self.activity.on_sidecars_idle(now),
            Event::SidecarFailed { count, .. } => self.activity.on_sidecars_failed(count, now),
            Event::Roots(_) | Event::Catalog(_) => {
                let states: Vec<_> = self.library.states.iter().map(|(i, s)| (*i, *s)).collect();
                self.activity
                    .sync_roots(&states, self.library.catalog.as_deref(), now);
                // (the first catalog, or the folders changed: the drives' capacity, once)
                if matches!(e, Event::Catalog(_)) {
                    let probe = match self.wants_probe() {
                        true => self.ask_probe(false),
                        false => Task::none(),
                    };
                    // (while a scan runs, its end is what counts)
                    let rests = self.library.progress.is_none();
                    let look = if rests {
                        self.servers_look()
                    } else {
                        Task::none()
                    };
                    return Task::batch([probe, look]);
                }
            }
            _ => return Task::none(),
        }
        let share = self.activity.indexing.as_ref().map_or(0.0, |i| i.share);
        self.index_share.set([share], now);
        look
    }

    fn roots(&self) -> Vec<std::path::PathBuf> {
        (self.library.catalog.as_ref())
            .map(|c| c.roots.iter().map(|r| r.path.clone()).collect())
            .unwrap_or_default()
    }

    fn wants_probe(&self) -> bool {
        self.library.data.is_some() && self.storage.wants(&self.roots())
    }

    /// Reads the drives and the catalog's size on a thread. `card`: asked by opening the card, so
    /// its answer is the fresh one the card shows.
    fn ask_probe(&mut self, card: bool) -> Task<Message> {
        let Some(data) = self.library.data.clone() else {
            return Task::none();
        };
        let roots = self.roots();
        self.storage.generation += 1;
        let generation = self.storage.generation;
        self.storage.asked = roots.clone();
        if card {
            self.storage.fresh_generation = generation;
        }
        Task::perform(
            jobs::blocking("lucidra-storage-probe", move || probe::read(&roots, &data)),
            move |p| Message::Storage(storage::Msg::Probed(generation, p.unwrap_or_default())),
        )
    }

    /// Closes the open card and gives the focus back to what opened it.
    pub(super) fn close_card(&mut self) -> Task<Message> {
        let Some(card) = self.card.take() else {
            return Task::none();
        };
        if card == Card::Activity {
            self.activity.acknowledge();
        }
        iced::widget::operation::focus(card.opener())
    }

    pub(super) fn activity_msg(&mut self, m: activity::Msg) -> Task<Message> {
        use activity::Msg as M;
        let now = self.now;
        match m {
            M::Toggle(card) if self.card == Some(card) => return self.close_card(),
            M::Toggle(card) => {
                self.card = Some(card);
                if card == Card::Storage {
                    self.storage.fresh = false;
                    return self.ask_probe(true);
                }
            }
            M::Close => return self.close_card(),
            M::Pause => {
                self.activity.pause(true);
                self.library.send(Cmd::Pause);
            }
            M::Resume | M::RunAnyway => {
                self.activity.pause(false);
                self.library.send(Cmd::Resume);
                if matches!(m, M::RunAnyway) {
                    // (Saver mode's hold too: the banner's "Run now anyway"; it comes back with the
                    // next change of the saver)
                    self.library.send(Cmd::Hold(0));
                }
            }
            M::Stop => {
                self.activity.stop();
                self.index_share.set([0.0], now);
                self.library.send(Cmd::Cancel);
                self.stop_syncs();
            }
            M::TryAgain => self.index_again(),
            M::CloseDone => {
                self.activity.acknowledge();
                return self.close_card();
            }
            M::Details => self.activity.details = !self.activity.details,
            M::Act(id) => return self.notice_action(id),
            M::Dismiss(id) => self.activity.notices.dismiss(id),
            M::ClearAll => self.activity.notices.clear(),
            M::HideBanner(id) => self.activity.notices.hide_banner(id),
            M::Reveal(path) => {
                // (the file manager is a launch from a click: a failure is said as a menu's is)
                if lucidra_platform::reveal::show_in_folder(&path).is_err() {
                    self.ctx_failed = Some(context::Failed::copy());
                }
            }
            M::Update(act) => return self.update_act(act),
            M::Beat(at) => {
                self.activity.tick(at);
                self.pull_download(at);
            }
        }
        Task::none()
    }

    /// "Try again" / "Index again": the failure is answered and every folder is scanned again
    /// (unchanged files are only marked seen, so it continues where it stopped).
    fn index_again(&mut self) {
        self.activity.notices.resolve(Key::Indexing);
        self.activity.indexing = None;
        self.library.send(Cmd::Rescan(None));
    }

    /// A notice's own button.
    fn notice_action(&mut self, id: u64) -> Task<Message> {
        let Some(Notice { action, .. }) = self.activity.notices.get(id).cloned() else {
            return Task::none();
        };
        match action {
            Some(Action::Show(_)) => {
                self.card = None;
                let focus = self.remember_focus();
                self.modal = Modal::Settings(SettingsPage::Library);
                return focus;
            }
            Some(Action::Details) => {
                self.card = Some(Card::Activity);
                self.activity.notices.expanded = Some(id);
            }
            Some(Action::TryAgain) => self.index_again(),
            Some(Action::RetryUpdate) => return self.update_act(crate::activity::upd::Act::Check),
            None => {}
        }
        Task::none()
    }

    pub(super) fn storage_msg(&mut self, m: storage::Msg) -> Task<Message> {
        match m {
            storage::Msg::Probed(generation, probe) if generation == self.storage.generation => {
                self.storage.fresh = generation == self.storage.fresh_generation;
                self.storage.probe = Some(probe);
            }
            storage::Msg::Probed(..) => {}
            storage::Msg::AskClear => {
                self.card = None;
                let focus = self.remember_focus();
                self.modal = Modal::ClearCache;
                return focus;
            }
            storage::Msg::Manage => {
                self.card = None;
                let focus = self.remember_focus();
                self.modal = Modal::Settings(SettingsPage::Library);
                return focus;
            }
        }
        Task::none()
    }

    /// Whether a run shows in the pill's busy states (Saver, paused or going): what a search
    /// says "still indexing" by.
    pub fn indexing_now(&self) -> bool {
        self.activity
            .indexing
            .as_ref()
            .is_some_and(|i| !matches!(i.run, Run::Done { .. } | Run::Failed { .. }))
    }
}
