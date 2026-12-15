// SPDX-License-Identifier: GPL-3.0-or-later
//! `Switch<K>`: the content for key `K` slides and fades out while the content for the next key
//! slides and fades in (screens, search results, tabs, pages, next / previous photo): direction
//! from navigation, mirrored in RTL, the old content kept (by key) until it has left. The old
//! content is gone in the first half of the move and the new one comes in during the second
//! (`fade::first_half`: never both on screen, no see-through double exposure of two pages).
use std::time::Instant;

use iced::widget::{Space, stack};
use iced::{Element, Fill, Vector};

use super::super::context_menu::inert;
use super::super::fade::{self, Shift};
use super::super::motion::{self, Moving, Pace, Spring};
use super::go;

/// One state field: `switch.go(key, forward, now)`; in the view
/// `switch.view(now, |key| element)`. At rest it is just `build(&key)` in a `Fill` stack.
#[derive(Debug, Clone)]
pub struct Switch<K> {
    cur: K,
    /// The place of the current content in the view's stack (see `SLOTS`).
    cur_slot: usize,
    /// +1: the new content comes from the end edge (forward), -1: from the start edge (back).
    sign: f32,
    shift: f32,
    pace: Pace,
    /// 0 = nothing of the current content yet, 1 = all of it, springing.
    k: Spring,
    /// The contents on their way out, each from the pose it had when it was left (a switch in
    /// the middle of another continues from what is shown, nothing jumps or vanishes).
    leaving: Vec<Leaving<K>>,
}

#[derive(Debug, Clone)]
struct Leaving<K> {
    key: K,
    /// The place it keeps in the stack while it leaves, so its widget state (a scroll offset)
    /// stays with it and it slides out exactly as it was.
    slot: usize,
    /// The opacity and the x offset (logical: positive toward the end edge) when it was left...
    alpha: f32,
    dx: f32,
    /// ...and the x offset it goes to.
    to_dx: f32,
    /// 0 = as left, 1 = gone, springing.
    k: Spring,
}

/// The places of the view's stack: the current content and up to two that are leaving. A new
/// content takes a free place, so a leaving one keeps its own.
const SLOTS: usize = 3;

impl<K: Clone + PartialEq> Switch<K> {
    /// A screen switch: `PAGE` (280 ms spring, 24 px).
    pub fn page(key: K, now: Instant) -> Switch<K> {
        Switch::with(key, motion::PAGE, motion::PAGE_SHIFT, now)
    }

    /// Next / previous: `SLIDE` (260 ms spring, 40 px).
    pub fn slide(key: K, now: Instant) -> Switch<K> {
        Switch::with(key, motion::SLIDE_PACE, motion::SLIDE_SHIFT, now)
    }

    pub fn with(key: K, pace: Pace, shift: f32, now: Instant) -> Switch<K> {
        Switch {
            cur: key,
            cur_slot: 0,
            sign: 1.0,
            shift,
            pace,
            k: Spring::at_rest(1.0, now),
            leaving: Vec::new(),
        }
    }

    /// Goes to `key` (`forward`: from the end edge); `false` when it is the current one. A switch
    /// during one in flight starts from what is shown now: the half-arrived content leaves from
    /// its pose, the one already leaving carries on.
    pub fn go(&mut self, key: K, forward: bool, now: Instant) -> bool {
        if key == self.cur {
            return false;
        }
        self.prune(now);
        let (alpha, dx) = self.current(now);
        let sign = if forward { 1.0 } else { -1.0 };
        let prev = std::mem::replace(&mut self.cur, key);
        if !fade::cpu() {
            let mut k = Spring::at_rest(0.0, now);
            go(&mut k, 1.0, self.pace.open, now);
            let slot = self.cur_slot;
            // (a free place; with all taken, the oldest leaving one gives its place up)
            if self.leaving.len() + 1 >= SLOTS {
                self.leaving.remove(0);
            }
            self.cur_slot = (0..SLOTS)
                .find(|&i| i != slot && self.leaving.iter().all(|l| l.slot != i))
                .unwrap_or(0);
            self.leaving.push(Leaving {
                key: prev,
                slot,
                alpha,
                dx,
                to_dx: -sign * self.shift,
                k,
            });
        }
        self.sign = sign;
        self.k = Spring::at_rest(0.0, now);
        go(&mut self.k, 1.0, self.pace.open, now);
        true
    }

    pub fn key(&self) -> &K {
        &self.cur
    }

    /// Drops the contents that have left (call on a frame; optional, it only frees memory).
    pub fn prune(&mut self, now: Instant) {
        self.leaving.retain(|l| l.k.moving(now));
    }

    /// The element at `now`: the current content in a `Fill` stack above the leaving ones (an
    /// empty `Space` at rest). **The shape of the tree never changes**, so what the current
    /// content holds (focus, a scroll offset, a text being typed) survives the start and the
    /// end of a switch. The stack fills its parent: give it a size by wrapping it. The slide is
    /// clipped to the stack's own bounds (a switch inside a pane does not bleed over the rest).
    pub fn view<'a, M: 'a>(
        &self,
        now: Instant,
        build: impl Fn(&K) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let mirror = match super::super::dir::rtl() {
            true => -1.0,
            false => 1.0,
        };
        let mut slots: Vec<Element<'a, M>> = (0..SLOTS).map(|_| Space::new().into()).collect();
        for l in self.leaving.iter().filter(|l| l.k.moving(now)) {
            let (alpha, dx) = self.leave(l, now);
            let shift = Shift::by(Vector::new(dx * mirror, 0.0)).clipped();
            slots[l.slot] = inert(fade::fade(alpha, shift, || build(&l.key)));
        }
        slots[self.cur_slot] = match self.k.moving(now) {
            false => build(&self.cur),
            true => {
                let (a, dx) = self.current(now);
                let shift = Shift::by(Vector::new(dx * mirror, 0.0)).clipped();
                fade::fade(a, shift, || build(&self.cur))
            }
        };
        stack(slots).width(Fill).height(Fill).into()
    }

    /// (the current content's opacity, its x offset) at `now`, the offset logical (positive
    /// toward the end edge: forward comes from there).
    fn current(&self, now: Instant) -> (f32, f32) {
        let k = self.k.at(now);
        let a = fade::second_half(k);
        (a, self.sign * (1.0 - k) * self.shift)
    }

    /// (opacity, x offset) of a leaving content at `now`.
    fn leave(&self, l: &Leaving<K>, now: Instant) -> (f32, f32) {
        let k = l.k.at(now);
        let gone = fade::first_half(k);
        (l.alpha * (1.0 - gone), motion::lerp(l.dx, l.to_dx, k))
    }

    /// The x offset of the content coming in at `now` on screen (positive: to the right): forward
    /// starts toward the end edge, back toward the start edge; 0 at rest.
    pub fn offset(&self, now: Instant) -> f32 {
        let mirror = if super::super::dir::rtl() { -1.0 } else { 1.0 };
        self.current(now).1 * mirror
    }

    /// (the new content's opacity, its x offset, the offset of the latest content that left) at
    /// `now`, in the screen's direction: forward comes from the end edge (the right in LTR, the
    /// left in RTL).
    #[cfg(test)]
    pub(crate) fn pose(&self, now: Instant) -> (f32, f32, f32) {
        let mirror = match super::super::dir::rtl() {
            true => -1.0,
            false => 1.0,
        };
        let (a, dx) = self.current(now);
        let old = self.leaving.last().map_or(0.0, |l| self.leave(l, now).1);
        (a, dx * mirror, old * mirror)
    }
}

impl<K> Moving for Switch<K> {
    fn moving(&self, now: Instant) -> bool {
        self.k.moving(now) || self.leaving.iter().any(|l| l.k.moving(now))
    }
}

#[cfg(test)]
#[path = "switch_tests.rs"]
mod tests;
