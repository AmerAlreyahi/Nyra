// SPDX-License-Identifier: GPL-3.0-or-later
//! Slideshow state and pure transitions (`docs/specs/slideshow.md`).

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use lucidra_core::settings::{self, SlideshowTransition};
use lucidra_kit::anim::Crossfade;
use lucidra_kit::motion::Moving;
use lucidra_platform::awake::Awake;

use super::Order;
use crate::viewer::Ghost;

/// One frame held by [`Crossfade`] during a slideshow transition (AC-SS-4).
///
/// The current photo is drawn live from `Viewer::slot()` so progressive levels
/// (`Thumb → Preview → Screen → Full`) refine in place; only the outgoing photo is kept as a
/// frozen [`Ghost`] while the incoming photo fades in over it.
#[derive(Debug, Clone, PartialEq)]
pub enum SlideFrame {
    Live(PathBuf),
    Leaving(Ghost),
}

/// Viewer slideshow state.
pub struct Slideshow {
    pub active: bool,
    pub paused: bool,
    pub controls: bool,
    pub interval_menu: bool,
    pub order: Order,
    /// Target file path waiting to finish decoding before switching (AC-SS-4).
    /// Stored as a path (not an index) so `Msg::Listed` reordering `files` never jumps to the
    /// wrong photo.
    pub pending: Option<PathBuf>,
    pub pending_forward: bool,
    /// Paths that already failed during this run (noted once, skipped: AC-SS-6).
    pub failed: HashSet<PathBuf>,
    /// Outgoing → incoming photo crossfade (AC-SS-4).
    pub crossfade: Crossfade<Option<SlideFrame>>,
    pub was_fullscreen: bool,
    pub was_zen: bool,
    /// Set when a single click stops the show so a trailing DoubleClick does nothing extra.
    pub(crate) suppress_double_click: bool,
    /// Monotonic generation of the active one-shot interval timer (0 = none).
    pub timer_gen: u64,
    pub armed_at: Option<Instant>,
    awake: Option<Awake>,
    awake_refused: bool,
    seed: u64,
}

impl Default for Slideshow {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            active: false,
            paused: false,
            controls: false,
            interval_menu: false,
            order: Order::default(),
            pending: None,
            pending_forward: true,
            failed: HashSet::new(),
            crossfade: Crossfade::new(None, now),
            was_fullscreen: false,
            was_zen: false,
            suppress_double_click: false,
            timer_gen: 0,
            armed_at: None,
            awake: None,
            awake_refused: false,
            seed: 1,
        }
    }
}

impl Slideshow {
    /// Whether the crossfade is currently animating (wanted by the shared frame clock).
    pub fn fading(&self, now: Instant) -> bool {
        self.active && self.crossfade.moving(now)
    }

    /// Releases the old crossfade frame once the fade has settled.
    pub fn prune(&mut self, now: Instant) {
        self.crossfade.prune(now);
    }

    /// Whether a one-shot timer should be subscribed right now (AC-SS-5): running, not paused,
    /// not waiting for a decode, and more than 1 photo to step through.
    pub fn timer(&self, settings: &settings::Viewer) -> Option<(u64, Duration)> {
        if !self.active || self.paused || self.pending.is_some() || self.order.len() < 2 {
            return None;
        }
        (self.timer_gen > 0).then(|| (self.timer_gen, settings.slideshow_duration()))
    }

    /// Whether the OS sleep hold is currently held (exposed for AC-SS-5 tests).
    pub fn holding_awake(&self) -> bool {
        self.awake.is_some()
    }

    /// Whether the OS refused the sleep hold (exposed for AC-SS-5 tests).
    pub fn awake_refused(&self) -> bool {
        self.awake_refused
    }

    /// Whether the Viewer's chrome/controls fader should be visible right now.
    pub fn controls_visible(&self, viewer_chrome: bool, viewer_zen: bool) -> bool {
        match self.active {
            true => self.controls,
            false => viewer_chrome && !viewer_zen,
        }
    }

    /// Whether the Viewer's info panel may show (hidden while slideshow runs).
    pub fn allows_info(&self) -> bool {
        !self.active
    }

    /// Whether the slideshow's floating control bar may auto-hide after `IDLE`.
    pub fn may_hide(&self, shown: bool, over_any: bool, held: bool) -> bool {
        shown && self.controls && !over_any && !self.interval_menu && !held
    }

    /// Paths to preload in slideshow order: pending target at priority 0, ±`depth` neighbours.
    pub fn neighbours(&self, files: &[PathBuf], depth: usize) -> Vec<(PathBuf, u8)> {
        let mut out = Vec::new();
        let mut push = |p: &PathBuf, prio: u8| {
            if !out.iter().any(|(existing, _)| existing == p) {
                out.push((p.clone(), prio));
            }
        };
        if let Some(p) = &self.pending {
            push(p, 0);
        }
        for d in 1..=depth {
            for offset in [d as isize, -(d as isize)] {
                if let Some(i) = self.order.peek(offset)
                    && let Some(p) = files.get(i)
                {
                    push(p, d as u8);
                }
            }
        }
        out
    }

    pub(crate) fn sync_awake(&mut self) {
        let hold = self.active && !self.paused;
        match (hold, self.awake.is_some()) {
            (true, false) if !self.awake_refused => {
                self.awake = Awake::hold();
                self.awake_refused = self.awake.is_none();
            }
            (false, true) | (false, false) => {
                self.awake = None;
                self.awake_refused = false;
            }
            _ => {}
        }
    }

    pub(crate) fn next_seed(&mut self) -> u64 {
        use std::collections::hash_map::RandomState;
        use std::hash::{BuildHasher, Hasher};

        self.seed = self.seed.wrapping_add(1);
        let mut h = RandomState::new().build_hasher();
        h.write_u64(self.seed);
        h.finish()
    }

    pub(crate) fn arm_timer(&mut self, now: Instant) {
        if self.active && !self.paused && self.pending.is_none() && self.order.len() >= 2 {
            self.timer_gen = self.timer_gen.wrapping_add(1).max(1);
            self.armed_at = Some(now);
        } else {
            self.armed_at = None;
        }
    }

    /// The image handle currently drawn for the active slideshow frame (used in tests).
    #[cfg(test)]
    pub(crate) fn shown_handle<'a>(
        &'a self,
        viewer: &'a crate::viewer::Viewer,
    ) -> Option<&'a iced::widget::image::Handle> {
        match self.crossfade.value() {
            Some(SlideFrame::Live(_)) => viewer.slot()?.level.as_ref().map(|l| &l.handle),
            Some(SlideFrame::Leaving(g)) => Some(&g.handle),
            None => None,
        }
    }

    pub(crate) fn show_live(
        &mut self,
        outgoing: Option<Ghost>,
        incoming: PathBuf,
        transition: SlideshowTransition,
        now: Instant,
    ) {
        let target = Some(SlideFrame::Live(incoming));
        match (transition, outgoing) {
            (SlideshowTransition::Fade, Some(prev)) => {
                self.crossfade = Crossfade::new(Some(SlideFrame::Leaving(prev)), now);
                self.crossfade.show(target, now);
            }
            _ => {
                self.crossfade = Crossfade::new(target, now);
            }
        }
    }

    pub(crate) fn reset(&mut self, now: Instant) {
        self.active = false;
        self.paused = false;
        self.controls = false;
        self.interval_menu = false;
        self.pending = None;
        self.failed.clear();
        self.crossfade = Crossfade::new(None, now);
        self.armed_at = None;
        self.sync_awake();
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
