// SPDX-License-Identifier: GPL-3.0-or-later
//! The upload scheduler (docs/specs/open-lag.md, AC-OL-1, AC-OL-2, AC-OL-5): when a decoded
//! level reaches the GPU, and whether it should.
//!
//! The cost: iced uploads a picture of 2 MB or more on a worker that holds the device until each
//! one has landed, so every frame drawn meanwhile waits (measured: 8.7 ms frames became 35 ms for
//! 175 ms with five screen-sized levels, 60-70 ms for 380 ms at 4K). The Viewer asks for five
//! decodes at once (the photo and ±2 neighbours) and they land during the 340 ms open grow.
//!
//! So a level that arrives while a page grows in or a photo slides is **held**, and let go when
//! the motion settles: the photo on screen first, then one neighbour per frame. The cover or the
//! preview keeps showing meanwhile. This module is the only one that uploads (`send`; `clippy.toml`
//! forbids `iced_runtime::image::allocate` and `Handle::from_rgba` elsewhere).
use super::*;
use iced_runtime::image::{Error as UploadError, allocate};

/// Uploads `handle` to the GPU: the one call of `allocate` in the app (AC-OL-2).
#[allow(
    clippy::disallowed_methods,
    reason = "the scheduler's own upload (AC-OL-2)"
)]
pub(crate) fn send(handle: Handle) -> Task<Result<Allocation, UploadError>> {
    crate::trace::sent();
    allocate(handle)
}

/// The levels held while something moves.
#[derive(Debug, Default)]
pub(super) struct Hold {
    /// A page grows in or a photo slides (set by the app each update and frame).
    moving: bool,
    /// Decoded levels waiting, the best one per photo.
    parked: Vec<Done>,
}

/// `level` may replace `shown` on screen (what `allocated` does with it, asked before the
/// upload): never one with fewer pixels than the one shown for the same photo (AC-OL-5: a 160 px
/// embedded preview does not replace the 640 px thumbnail the grid had, and the picture does not
/// go sharp, blurry, sharp during the grow), and never a lower stage. A screen or full level is
/// sized to the window, so it always replaces what is smaller than the stage.
pub(super) fn better(shown: Option<&Level>, level: &Level, want_flip: bool) -> bool {
    let Some(shown) = shown else {
        return true;
    };
    let pixels = |l: &Level| u64::from(l.width) * u64::from(l.height);
    level.flipped == want_flip
        && (shown.flipped != want_flip
            || (level.stage >= shown.stage
                && (level.stage >= Stage::Screen || pixels(level) >= pixels(shown))))
}

impl Viewer {
    /// The app says whether a page grows in or a photo slides (every update, and each frame).
    pub fn set_moving(&mut self, moving: bool) {
        self.hold.moving = moving;
    }

    /// Levels are held, so the frame clock is wanted to let them go.
    pub fn holding(&self) -> bool {
        !self.hold.parked.is_empty()
    }

    /// Lets go of what is held, if the motion allows: the photo on screen first, else one
    /// neighbour per call (a frame). A photo on screen with nothing to show yet does not wait
    /// for the motion.
    pub fn pump(&mut self, moving: bool) -> Task<Msg> {
        self.hold.moving = moving;
        if self.hold.parked.is_empty() {
            return Task::none();
        }
        let order = self.window();
        // (what left the ±2 window is let go of: its pixels are no use)
        self.hold.parked.retain(
            |d| matches!(d, Done::Level { path, .. } if order.iter().any(|(p, _)| p == path)),
        );
        let blank = self.slot().is_some_and(|s| s.level.is_none());
        let first = order.iter().find_map(|(p, prio)| {
            let parked = self
                .hold
                .parked
                .iter()
                .position(|d| matches!(d, Done::Level { path, .. } if path == p))?;
            // (the photo on screen: as soon as the motion is over, or at once when it is blank)
            (!moving || (*prio == 0 && blank)).then_some(parked)
        });
        match first {
            Some(i) => {
                let held = self.hold.parked.remove(i);
                self.done(held)
            }
            None => Task::none(),
        }
    }

    /// A decoded level of `path`: uploaded now, held while motion runs, or dropped when the
    /// photo shows a sharper one already (AC-OL-1, AC-OL-5).
    pub(super) fn upload(&mut self, path: PathBuf, generation: u64, level: Level) -> Task<Msg> {
        let want_flip = self.turns.get(&path).is_some_and(|t| t.flip);
        let shown = self.images.peek(&path).and_then(|s| s.level.as_ref());
        if !better(shown, &level, want_flip) {
            return Task::none();
        }
        let blank = shown.is_none();
        if !self.hold.moving || (blank && self.current() == Some(&path)) {
            return send_level(path, generation, level);
        }
        // a better level of the same photo replaces the one held (its upload is saved)
        let same = |d: &Done| matches!(d, Done::Level { path: p, .. } if *p == path);
        if let Some(i) = self.hold.parked.iter().position(same) {
            let Done::Level { level: held, .. } = &self.hold.parked[i] else {
                unreachable!("only levels are held");
            };
            if level.stage < held.stage {
                return Task::none();
            }
            self.hold.parked.remove(i);
        }
        self.hold.parked.push(Done::Level {
            path,
            generation,
            level,
            alpha: None,
            histogram: None,
        });
        Task::none()
    }

    /// Nothing is held any more (the Viewer closed).
    pub(super) fn drop_held(&mut self) {
        self.hold.parked.clear();
    }
}

/// `level` on its way to the GPU; `Msg::Allocated` when it is there.
fn send_level(path: PathBuf, generation: u64, level: Level) -> Task<Msg> {
    send(level.handle.clone()).map(move |result| {
        crate::trace::back();
        let mut level = level.clone();
        match result {
            Ok(a) => level.alloc = Some(a),
            Err(e) => eprintln!("nyra: uploading an image: {e}"),
        }
        Msg::Allocated(path.clone(), generation, level)
    })
}

#[cfg(test)]
#[path = "upload_tests.rs"]
mod tests;
