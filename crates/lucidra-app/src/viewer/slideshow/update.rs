// SPDX-License-Identifier: GPL-3.0-or-later
//! Slideshow messages and transitions on `Viewer` (`docs/specs/slideshow.md`).

use std::time::Instant;

use iced::Task;
use lucidra_core::settings;
use lucidra_kit::anim::Crossfade;

use super::{Order, SlideFrame, Slideshow};
use crate::viewer::{Effects, Key, Msg as ViewerMsg, Viewer, zoom};

/// Messages handled by the Viewer's slideshow module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    Start,
    Stop,
    Toggle,
    PauseToggle,
    Next,
    Previous,
    SetInterval(u8),
    SetShuffle(bool),
    SetTransition(settings::SlideshowTransition),
    ToggleShuffle,
    IntervalMenu,
    IntervalMenuClose,
    /// One-shot interval timer fired for generation `0` at `1`.
    Timer(u64, Instant),
}

impl Slideshow {
    /// Maps a Viewer key press while the slideshow is running (AC-SS-1, AC-SS-2).
    pub(crate) fn map_key(key: Key, rtl: bool) -> Option<Msg> {
        Some(match key {
            Key::Slideshow => Msg::Stop,
            Key::NextPhoto => Msg::PauseToggle,
            Key::Left => match rtl {
                true => Msg::Next,
                false => Msg::Previous,
            },
            Key::Right => match rtl {
                true => Msg::Previous,
                false => Msg::Next,
            },
            _ => return None,
        })
    }
}

impl Viewer {
    /// Current time: `self.clock` in tests (no sleeps), wall clock in production.
    pub(crate) fn now(&self) -> Instant {
        self.clock.unwrap_or_else(Instant::now)
    }

    pub(crate) fn slideshow_msg(
        &mut self,
        msg: Msg,
        settings: &mut settings::Viewer,
        fx: &mut Effects,
    ) -> Task<ViewerMsg> {
        let now = self.now();
        match msg {
            Msg::Start => self.slideshow_start(settings),
            Msg::Stop => self.slideshow_stop(),
            Msg::Toggle => match self.slideshow.active {
                true => self.slideshow_stop(),
                false => self.slideshow_start(settings),
            },
            Msg::PauseToggle => {
                if !self.slideshow.active {
                    return Task::none();
                }
                self.slideshow.paused = !self.slideshow.paused;
                self.slideshow.sync_awake();
                if self.slideshow.paused {
                    self.slideshow.armed_at = None;
                } else {
                    self.slideshow.arm_timer(now);
                }
                Task::none()
            }
            Msg::Next => self.slideshow_step(true, settings),
            Msg::Previous => self.slideshow_step(false, settings),
            Msg::SetInterval(secs) => self.set_slideshow_interval(secs, settings, fx),
            Msg::SetShuffle(on) => self.set_slideshow_shuffle(on, settings, fx),
            Msg::SetTransition(t) => {
                settings.slideshow_transition = t;
                fx.save = true;
                Task::none()
            }
            Msg::ToggleShuffle => {
                self.set_slideshow_shuffle(!settings.slideshow_shuffle, settings, fx)
            }
            Msg::IntervalMenu => {
                if self.slideshow.active {
                    self.slideshow.interval_menu = !self.slideshow.interval_menu;
                    self.slideshow.controls = true;
                    self.last_move = now;
                }
                Task::none()
            }
            Msg::IntervalMenuClose => {
                self.slideshow.interval_menu = false;
                Task::none()
            }
            Msg::Timer(generation, _at) => {
                if !self.slideshow.active
                    || self.slideshow.paused
                    || self.slideshow.pending.is_some()
                    || generation != self.slideshow.timer_gen
                {
                    return Task::none();
                }
                self.slideshow_step(true, settings)
            }
        }
    }

    /// Single click on the stage while the slideshow runs: closes the interval menu, else stops.
    pub(crate) fn slideshow_click(&mut self) -> Task<ViewerMsg> {
        self.before_click = None;
        if self.slideshow.interval_menu {
            self.slideshow.interval_menu = false;
            Task::none()
        } else {
            self.slideshow.suppress_double_click = true;
            self.slideshow_stop()
        }
    }

    /// Esc while the slideshow runs: closes the interval menu first, then stops (AC-SS-1).
    pub(crate) fn slideshow_escape(&mut self) -> Task<ViewerMsg> {
        if self.slideshow.interval_menu {
            self.slideshow.interval_menu = false;
            return Task::none();
        }
        self.slideshow_stop()
    }

    /// Shared interval setter used by both the control bar and Settings › Viewer.
    fn set_slideshow_interval(
        &mut self,
        secs: u8,
        settings: &mut settings::Viewer,
        fx: &mut Effects,
    ) -> Task<ViewerMsg> {
        if settings::valid_slideshow_interval(secs) {
            let now = self.now();
            settings.slideshow_interval = secs;
            fx.save = true;
            self.slideshow.interval_menu = false;
            if self.slideshow.active && !self.slideshow.paused {
                self.slideshow.arm_timer(now);
            }
        }
        Task::none()
    }

    /// Index in `self.files` that `slideshow.order` should be anchored at: the pending decode
    /// target if present, otherwise `self.index`.
    fn slideshow_anchor(&self) -> usize {
        self.slideshow
            .pending
            .as_ref()
            .and_then(|p| self.files.iter().position(|f| f == p))
            .unwrap_or(self.index)
    }

    /// Shared shuffle setter used by both the control bar and Settings › Viewer.
    fn set_slideshow_shuffle(
        &mut self,
        on: bool,
        settings: &mut settings::Viewer,
        fx: &mut Effects,
    ) -> Task<ViewerMsg> {
        settings.slideshow_shuffle = on;
        fx.save = true;
        if self.slideshow.active {
            let seed = self.slideshow.next_seed();
            let anchor = self.slideshow_anchor();
            self.slideshow.order = Order::new(self.files.len(), anchor, on, seed);
            return self.want();
        }
        Task::none()
    }

    pub(crate) fn slideshow_start(&mut self, settings: &settings::Viewer) -> Task<ViewerMsg> {
        if self.files.is_empty() || self.slideshow.active {
            return Task::none();
        }
        let now = self.now();
        self.anim.stop();
        let seed = self.slideshow.next_seed();
        self.slideshow.was_fullscreen = self.fullscreen;
        self.slideshow.was_zen = self.zen;
        self.slideshow.active = true;
        self.slideshow.paused = false;
        self.slideshow.controls = false;
        self.slideshow.interval_menu = false;
        self.slideshow.pending = None;
        self.slideshow.pending_forward = true;
        self.slideshow.failed.clear();
        self.slideshow.order = Order::new(
            self.files.len(),
            self.index,
            settings.slideshow_shuffle,
            seed,
        );

        // Hide chrome (as zen) and fit the photo (AC-SS-2).
        self.zen = true;
        self.chrome = false;
        self.menu = false;
        self.over.clear();
        self.ghost = None;
        self.view.set(zoom::Mode::Fit);
        self.snap();

        let current = self.current().cloned().map(SlideFrame::Live);
        self.slideshow.crossfade = Crossfade::new(current, now);
        self.slideshow.sync_awake();

        let fs = match self.fullscreen {
            false => self.set_fullscreen(true),
            true => Task::none(),
        };

        // Check current photo's state: ready, failed, or still decoding.
        let decode = if self.slot().is_some_and(|s| s.error.is_some()) {
            self.slideshow_on_decode(settings)
        } else if self.slot().is_some_and(|s| s.level.is_some()) {
            self.slideshow.arm_timer(now);
            self.want()
        } else {
            self.slideshow.pending = self.current().cloned();
            self.want()
        };
        Task::batch([fs, decode])
    }

    pub(crate) fn slideshow_stop(&mut self) -> Task<ViewerMsg> {
        if !self.slideshow.active {
            return Task::none();
        }
        let now = self.now();
        let was_fullscreen = self.slideshow.was_fullscreen;
        let was_zen = self.slideshow.was_zen;
        self.slideshow.reset(now);

        self.zen = was_zen;
        self.chrome = !was_zen;
        self.last_move = now;
        self.over.clear();
        self.anim_sync_current();

        let fs = match self.fullscreen != was_fullscreen {
            true => self.set_fullscreen(was_fullscreen),
            false => Task::none(),
        };
        Task::batch([fs, self.want()])
    }

    pub(crate) fn slideshow_step(
        &mut self,
        forward: bool,
        settings: &settings::Viewer,
    ) -> Task<ViewerMsg> {
        if !self.slideshow.active || self.files.len() < 2 {
            return Task::none();
        }
        let now = self.now();
        let total = self.files.len();
        for _ in 0..total {
            let Some(idx) = self.slideshow.order.step(forward) else {
                break;
            };
            let Some(path) = self.files.get(idx).cloned() else {
                continue;
            };
            if self.slideshow.failed.contains(&path) {
                continue;
            }
            if let Some(slot) = self.images.peek(&path) {
                if let Some(err) = &slot.error {
                    if self.slideshow.failed.insert(path.clone()) {
                        eprintln!("lucidra: slideshow skipped {}: {err:?}", path.display());
                    }
                    continue;
                }
                if slot.level.is_some() {
                    let outgoing = self.ghost_now();
                    self.index = idx;
                    self.slideshow.pending = None;
                    self.view.set(zoom::Mode::Fit);
                    self.snap();
                    self.slideshow
                        .show_live(outgoing, path, settings.slideshow_transition, now);
                    self.slideshow.arm_timer(now);
                    return self.want();
                }
            }
            // Not decoded yet: wait on the current photo (never a blank or spinner frame, AC-SS-4).
            self.slideshow.pending = Some(path);
            self.slideshow.pending_forward = forward;
            self.slideshow.armed_at = None;
            return self.want();
        }
        // Every photo in the folder failed: stop and show the error card (AC-SS-6).
        self.slideshow_stop()
    }

    /// Called after a decode result (`Done` / `Allocated`) while the slideshow is running.
    pub(crate) fn slideshow_on_decode(&mut self, settings: &settings::Viewer) -> Task<ViewerMsg> {
        if !self.slideshow.active {
            return Task::none();
        }
        let now = self.now();
        let path = match self.slideshow.pending.as_ref() {
            Some(p) => p.clone(),
            None => match self.current() {
                Some(p) => p.clone(),
                None => return Task::none(),
            },
        };
        let Some(target) = self.files.iter().position(|f| f == &path) else {
            // Pending path disappeared from `files`: clear and advance.
            self.slideshow.pending = None;
            let forward = self.slideshow.pending_forward;
            return self.slideshow_step(forward, settings);
        };
        let (has_error, err_debug, has_level) = match self.images.peek(&path) {
            Some(slot) => (
                slot.error.is_some(),
                slot.error.as_ref().map(|e| format!("{e:?}")),
                slot.level.is_some(),
            ),
            None => (false, None, false),
        };
        if has_error {
            if self.slideshow.failed.insert(path.clone()) {
                eprintln!(
                    "lucidra: slideshow skipped {}: {}",
                    path.display(),
                    err_debug.unwrap_or_default()
                );
            }
            if self.slideshow.failed.len() >= self.files.len() {
                self.index = target;
                return self.slideshow_stop();
            }
            let forward = self.slideshow.pending_forward;
            return self.slideshow_step(forward, settings);
        }
        if has_level {
            if self.slideshow.pending.as_ref() == Some(&path) {
                let outgoing = (target != self.index).then(|| self.ghost_now()).flatten();
                self.index = target;
                self.slideshow.pending = None;
                self.view.set(zoom::Mode::Fit);
                self.snap();
                self.slideshow
                    .show_live(outgoing, path, settings.slideshow_transition, now);
                self.slideshow.arm_timer(now);
                return self.want();
            } else if self.slideshow.armed_at.is_none() && !self.slideshow.paused {
                self.slideshow.arm_timer(now);
            }
        }
        Task::none()
    }

    /// Rebuilds the slideshow order after `Msg::Listed` updates `self.files`.
    pub(crate) fn slideshow_on_listed(&mut self, settings: &settings::Viewer) {
        if !self.slideshow.active {
            return;
        }
        let now = self.now();
        self.anim.stop();
        let seed = self.slideshow.next_seed();
        let anchor = self.slideshow_anchor();
        self.slideshow.order =
            Order::new(self.files.len(), anchor, settings.slideshow_shuffle, seed);
        if self.slideshow.pending.is_none()
            && self.slideshow.armed_at.is_none()
            && !self.slideshow.paused
            && self.slot().is_some_and(|s| s.level.is_some())
        {
            self.slideshow.arm_timer(now);
        }
    }

    /// A trash, put-back or rename changed `files` mid-show: drop a pending photo that is gone,
    /// rebuild the order around where the show is (the folder may be shorter or longer now).
    pub(crate) fn slideshow_on_files_changed(
        &mut self,
        settings: &settings::Viewer,
    ) -> Task<ViewerMsg> {
        if !self.slideshow.active {
            return Task::none();
        }
        if self.files.is_empty() {
            return self.slideshow_stop();
        }
        if self
            .slideshow
            .pending
            .as_ref()
            .is_some_and(|p| !self.files.contains(p))
        {
            self.slideshow.pending = None;
        }
        self.slideshow_on_listed(settings);
        self.want()
    }
}

#[cfg(test)]
#[path = "update_tests.rs"]
mod tests;
