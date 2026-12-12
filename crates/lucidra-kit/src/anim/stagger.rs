// SPDX-License-Identifier: GPL-3.0-or-later
//! `Stagger`: the items of a grid or list enter one after another (30 ms apart, the first 12
//! only, so the whole entrance is over within 360 ms + one item's spring): each scales 0.9 -> 1,
//! rises 10 px and fades. Started by a screen enter or a filter change, never by scrolling.
use std::time::Instant;

use iced::Element;

use super::super::fade;
use super::super::motion::{self, Moving, Shown};
use super::shift_of;

/// One state field: `stagger.restart(now)` on a screen enter / filter change; in the view
/// `stagger.view(now, index, || element)` for each item (`index`: its place on screen).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stagger {
    start: Option<Instant>,
}

impl Stagger {
    /// Nothing entering (every item is where it is).
    pub fn new() -> Stagger {
        Stagger { start: None }
    }

    /// The items enter again from now (nothing on the CPU renderer or under reduced motion).
    pub fn restart(&mut self, now: Instant) {
        self.start = (!fade::cpu() && !motion::reduced()).then_some(now);
    }

    /// When item `index` starts, after the first `STAGGER_MAX` items all start with the last.
    fn delay(index: usize) -> std::time::Duration {
        motion::STAGGER_STEP * (index as u32).min(motion::STAGGER_MAX)
    }

    /// Item `index` at `now`: as it is when it has arrived, else at its pose.
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        index: usize,
        build: impl FnOnce() -> Element<'a, M>,
    ) -> Element<'a, M> {
        let Some(start) = self.start else {
            return build();
        };
        let at = start + Self::delay(index);
        let shown = Shown::opening(motion::LIST, at);
        // (the wrapper stays once it has arrived: a tile whose tree changed would lose its hover)
        let alpha = shown.alpha(now);
        let pose = shown.pose(now, motion::STAGGER_ENTER);
        fade::fade(alpha, shift_of(pose, None), build)
    }
}

impl Default for Stagger {
    fn default() -> Self {
        Stagger::new()
    }
}

impl Moving for Stagger {
    fn moving(&self, now: Instant) -> bool {
        self.start.is_some_and(|s| {
            !motion::reduced()
                && now < s + Self::delay(motion::STAGGER_MAX as usize) + motion::LIST_OPEN
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::super::fade;
    use super::*;

    /// AC-ML-1: item i starts 30 ms after item i-1, the first 12 only (the rest start with the
    /// last), so the whole entrance ends within 360 ms plus one item's spring.
    #[test]
    fn ac_ml_1_stagger_delays_by_index_and_caps_at_twelve() {
        assert_eq!(Stagger::delay(0), Duration::ZERO);
        assert_eq!(Stagger::delay(1), Duration::from_millis(30));
        assert_eq!(Stagger::delay(12), Duration::from_millis(360));
        assert_eq!(Stagger::delay(500), Duration::from_millis(360));
    }

    /// AC-ML-1: it moves from `restart` until the last item has come in, and not at all before
    /// one or after.
    #[test]
    fn ac_ml_1_stagger_moves_only_between_restart_and_the_last_item() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut s = Stagger::new();
        assert!(!s.moving(t0), "nothing entering until asked");
        s.restart(t0);
        assert!(s.moving(t0) && s.moving(t0 + Duration::from_millis(300)));
        assert!(!s.moving(t0 + Duration::from_millis(360) + motion::LIST_OPEN));
    }

    /// Review (low): a tile has the same widget tree entering and at rest (its hover lift lives in
    /// it), and it is drawn as it is once it has arrived.
    #[test]
    fn ac_ml_1_a_tile_keeps_its_tree_from_entering_to_rest() {
        use iced::advanced::widget::Tree;
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut s = Stagger::new();
        s.restart(t0);
        let shape = |now| {
            let el: Element<'_, ()> = s.view(now, 3, || iced::widget::Space::new().into());
            let t = Tree::new(&el);
            (t.tag, t.children.len(), t.children.first().map(|c| c.tag))
        };
        let mid = shape(t0 + Duration::from_millis(50));
        assert_eq!(mid, shape(t0 + Duration::from_secs(5)), "the tree changed");
    }

    /// AC-ML-8: reduced motion and the CPU renderer: nothing enters.
    #[test]
    fn ac_ml_8_stagger_is_instant_when_reduced_or_on_the_cpu() {
        let t0 = Instant::now();
        fade::set_cpu(false);
        motion::set_reduced(true);
        let mut s = Stagger::new();
        s.restart(t0);
        assert!(!s.moving(t0));
        // (turned on after the restart: nothing moves either)
        motion::set_reduced(false);
        s.restart(t0);
        assert!(s.moving(t0));
        motion::set_reduced(true);
        assert!(!s.moving(t0), "reduced motion stops a running entrance");
        motion::set_reduced(false);
        fade::set_cpu(true);
        s.restart(t0);
        assert!(!s.moving(t0));
        fade::set_cpu(false);
    }
}
