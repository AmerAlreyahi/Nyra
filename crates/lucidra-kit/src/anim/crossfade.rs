// SPDX-License-Identifier: GPL-3.0-or-later
//! `Crossfade<T>`: the old content stays while the new fades in over it (album art, the
//! now-playing text, a slideshow, a placeholder turning into the photo). No dip in between.
use std::time::Instant;

use iced::widget::{Space, stack};
use iced::{Element, Fill};

use super::super::context_menu::inert;
use super::super::fade::{self, Shift};
use super::super::motion::{self, Moving, Spring};
use super::go;

/// One state field: `crossfade.show(value, now)`; in the view `crossfade.view(now, |v| element)`.
#[derive(Debug, Clone)]
pub struct Crossfade<T> {
    cur: T,
    prev: Option<T>,
    /// 0 = the old, 1 = the new.
    k: Spring,
}

impl<T: Clone + PartialEq> Crossfade<T> {
    pub fn new(value: T, now: Instant) -> Crossfade<T> {
        Crossfade {
            cur: value,
            prev: None,
            k: Spring::at_rest(1.0, now),
        }
    }

    /// Fades to `value` (`CROSSFADE`, 250 ms); `false` when it is the current one.
    pub fn show(&mut self, value: T, now: Instant) -> bool {
        if value == self.cur {
            return false;
        }
        self.prev = Some(std::mem::replace(&mut self.cur, value));
        self.k = Spring::at_rest(0.0, now);
        go(&mut self.k, 1.0, motion::CROSSFADE_PACE.open, now);
        true
    }

    pub fn value(&self) -> &T {
        &self.cur
    }

    /// Drops the old content once it has left (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        if !self.k.moving(now) {
            self.prev = None;
        }
    }

    /// The element at `now`: the new content in a `Fill` stack above the old one (an empty
    /// `Space` at rest); the shape of the tree never changes (see `Switch::view`).
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        build: impl Fn(&T) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let moving = self.k.moving(now);
        let Some(prev) = self.prev.as_ref().filter(|_| moving) else {
            return stack![Space::new(), build(&self.cur)]
                .width(Fill)
                .height(Fill)
                .into();
        };
        let new = fade::fade(self.k.at(now).clamp(0.0, 1.0), Shift::NONE, || {
            build(&self.cur)
        });
        stack![inert(build(prev)), new]
            .width(Fill)
            .height(Fill)
            .into()
    }
}

impl<T> Moving for Crossfade<T> {
    fn moving(&self, now: Instant) -> bool {
        self.prev.is_some() && self.k.moving(now)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::super::super::fade;
    use super::*;

    /// AC-ML-1: the old stays until the new has come in (250 ms), the same value is no change,
    /// and the clock stops when it is done.
    #[test]
    fn ac_ml_1_crossfade_runs_for_its_length_and_stops() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut x = Crossfade::new("a", t0);
        assert!(!x.moving(t0) && !x.show("a", t0));
        assert!(x.show("b", t0) && x.value() == &"b");
        assert!(x.moving(t0 + Duration::from_millis(100)));
        assert!(!x.moving(t0 + motion::CROSSFADE));
    }

    /// AC-ML-1 (review, low): the old content is dropped once it has left.
    #[test]
    fn ac_ml_1_crossfade_prunes_the_old_content() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let mut x = Crossfade::new("a", t0);
        x.show("b", t0);
        x.prune(t0 + Duration::from_millis(100));
        assert!(x.prev.is_some(), "still leaving");
        x.prune(t0 + motion::CROSSFADE);
        assert!(x.prev.is_none(), "gone");
    }

    /// AC-ML-1 (review 3): focus and scroll offset survive the start and the end of a crossfade.
    #[test]
    fn ac_ml_1_crossfade_keeps_the_content_state_across_the_motion() {
        fade::set_cpu(false);
        motion::set_reduced(false);
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut x = Crossfade::new(1, t0);
        x.show(2, t0);
        let view = |now| x.view(now, |_| super::super::stateful());
        assert_eq!(
            super::super::state_kept(view, ms(100), ms(500)),
            (true, 50.0)
        );
        let mut x = Crossfade::new(1, t0);
        x.show(2, ms(1000));
        let view = |now| x.view(now, |_| super::super::stateful());
        assert_eq!(
            super::super::state_kept(view, ms(990), ms(1100)),
            (true, 50.0)
        );
    }

    /// AC-ML-8: instant under reduced motion and on the CPU renderer.
    #[test]
    fn ac_ml_8_crossfade_is_instant_when_reduced_or_on_the_cpu() {
        let t0 = Instant::now();
        fade::set_cpu(false);
        motion::set_reduced(true);
        let mut x = Crossfade::new(1, t0);
        x.show(2, t0);
        assert!(!x.moving(t0));
        motion::set_reduced(false);
        fade::set_cpu(true);
        let mut x = Crossfade::new(1, t0);
        x.show(2, t0);
        assert!(!x.moving(t0));
        fade::set_cpu(false);
    }
}
