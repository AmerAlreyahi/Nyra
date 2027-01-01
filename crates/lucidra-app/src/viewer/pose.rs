// SPDX-License-Identifier: GPL-3.0-or-later
//! The Viewer's pose: the current slot, turn, zoom, the glide and slide it follows, chrome hiding.

use super::*;

impl Viewer {
    /// The current image's path.
    pub fn current(&self) -> Option<&PathBuf> {
        self.files.get(self.index)
    }

    /// A fingerprint of the photo as it is drawn: which one, its picture, its turn, its zoom and
    /// place (what the Undo toast's glass frosts over the Viewer; `view::current::frosted_foot`).
    pub(crate) fn look(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.current().hash(&mut h);
        if let Some(level) = self.slot().and_then(|s| s.level.as_ref()) {
            level.handle.id().hash(&mut h);
        }
        let t = self.turn();
        (t.quarters, t.flip).hash(&mut h);
        if let Some(image) = self.turned() {
            let (zoom, pan) = self.shown_view().pose(image, self.viewport, self.scale);
            [zoom, pan.x, pan.y].map(f32::to_bits).hash(&mut h);
        }
        h.finish()
    }

    /// The current image's slot.
    pub fn slot(&self) -> Option<&Slot> {
        self.images.peek(self.current()?)
    }

    /// The current image's turn.
    pub fn turn(&self) -> Turn {
        self.current()
            .and_then(|p| self.turns.get(p))
            .copied()
            .unwrap_or_default()
    }

    /// The current image's size as the view turns it (`None` until its header is read).
    pub fn turned(&self) -> Option<Size> {
        let h = self.slot()?.header?;
        let size = Size::new(h.width as f32, h.height as f32);
        Some(match self.turn().quarters % 2 {
            1 => Size::new(size.height, size.width),
            _ => size,
        })
    }

    /// The zoom shown (device px per image px), once the size is known (`None` over the error
    /// card: the zoom is dimmed there).
    pub fn zoom(&self) -> Option<f32> {
        let image = self.turned()?;
        let slot = self.slot()?;
        slot.level.as_ref()?;
        if slot.error.is_some() {
            return None;
        }
        Some(self.view.zoom(image, self.viewport, self.scale))
    }

    /// The view as drawn now: mid-glide, a frame of it; else the view itself.
    pub fn shown_view(&self) -> zoom::View {
        self.drawn.unwrap_or(self.view)
    }

    /// A zoom glide runs (the frame clock is wanted, only then).
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// How many quarter turns the drawn photo is still short of its turn at `now` (0 at rest).
    pub fn spin_at(&self, now: Instant) -> f32 {
        self.spin.get(0, now)
    }

    /// A quarter turn is gliding (the frame clock is wanted, only then).
    pub fn spinning(&self, now: Instant) -> bool {
        lucidra_kit::motion::Moving::moving(&self.spin, now)
    }

    /// A step between two photos is sliding (the frame clock is wanted, only then).
    pub fn sliding(&self, now: Instant) -> bool {
        self.ghost.is_some() && self.slide.moving(now)
    }

    /// Lets go of the leaving photo once its slide is over (a frame of the clock).
    pub fn prune_slide(&mut self, now: Instant) {
        if !self.slide.moving(now) {
            self.ghost = None;
        }
    }

    /// The photo on the stage as it is now, to be drawn as the leaving one by the next step.
    pub(super) fn ghost_now(&self) -> Option<Ghost> {
        let slot = self.slot()?;
        let level = slot.level.as_ref().filter(|_| slot.error.is_none())?;
        Some(Ghost {
            handle: level.handle.clone(),
            image: slot.image_size()?,
            view: self.shown_view(),
            turns: self.turn().quarters,
        })
    }

    /// The glide ends at its target: drawn is the view (a new image, a rotate, a menu choice).
    pub(super) fn snap(&mut self) {
        self.glide = None;
        self.drawn = None;
    }

    /// The stage changed under a glide (a resize, a scale change): a set zoom stays where it is
    /// drawn, so the picture does not jump; Fit and Fill are re-fitted to the new stage.
    pub(super) fn stage_changed(&mut self) {
        match self.view.mode {
            zoom::Mode::Scale(_) => self.take_over(),
            _ => self.snap(),
        }
    }

    /// The user takes over mid-glide (a drag, a trackpad pinch): the view is what is drawn now,
    /// nothing jumps.
    pub(super) fn take_over(&mut self) {
        if let Some(drawn) = self.drawn {
            self.view = drawn;
        }
        self.snap();
    }

    /// A zoom step: `change` moves `view` to its new target; the drawing glides there from
    /// where it is now over `ZOOM` (a step during a glide turns it from where it is; instant
    /// with reduced motion and on the CPU renderer).
    pub(super) fn glide_step(&mut self, change: impl FnOnce(&mut zoom::View, Size, Size, f32)) {
        let Some(image) = self.turned() else { return };
        let (stage, sf) = (self.viewport, self.scale);
        let now = self.now();
        let from = self.shown_view().pose(image, stage, sf);
        // ponytail: a step during a glide restarts from the drawn position only (the speed is
        // not carried over: `Glide` has one spring per step); carry it when a held key feels stepped.
        // (a step of the ladder is taken from the target: quick wheel notches add up)
        change(&mut self.view, image, stage, sf);
        let to = self.view.pose(image, stage, sf);
        self.glide = zoom::Glide::new(from, to, now);
        self.drawn = self.glide.map(|g| zoom::View::posed(g.at(now)));
    }

    /// Runs every Viewer zoom-step input (`+`/`−`, wheel, pinch) through [`zoom::View::apply_step`],
    /// gliding ladder steps and keeping continuous trackpad/pinch zoom direct.
    pub(super) fn zoom_step(&mut self, input: zoom::StepInput, at: Point) {
        let Some(image) = self.turned() else { return };
        let (stage, sf) = (self.viewport, self.scale);
        let now = self.now();
        let glide = matches!(input, zoom::StepInput::Ladder(_));
        if !glide && !self.zoom_snap.holding(input, now) {
            self.take_over();
        }
        let from = self.shown_view().pose(image, stage, sf);
        if !self
            .view
            .apply_step(input, &mut self.zoom_snap, at, image, stage, sf, now)
        {
            return;
        }
        if glide {
            let to = self.view.pose(image, stage, sf);
            self.glide = zoom::Glide::new(from, to, now);
            self.drawn = self.glide.map(|g| zoom::View::posed(g.at(now)));
        } else {
            self.snap();
        }
    }

    /// The pointer is hidden over the photo: only together with the controls (idle or zen), and
    /// never over a control. Movement wakes both (`moved`).
    pub fn pointer_hidden(&self) -> bool {
        let shown = match self.slideshow.active {
            true => self.slideshow.controls,
            false => self.chrome && !self.zen,
        };
        !shown && !self.over.any()
    }

    /// Something held the chrome and let go (a menu, a panel, a dialog closed): its idle clock
    /// starts again (AC-UXF-1).
    pub fn touch(&mut self) {
        self.last_move = Instant::now();
    }

    /// The chrome may hide by itself now (spec §9.2, AC-UXF-1): the pointer is over none of its
    /// regions, no menu / panel / dialog / focus holds it (`held`), no pan is going.
    pub fn may_hide(&self, held: bool) -> bool {
        if self.slideshow.active {
            return self.slideshow.may_hide(self.shown, self.over.any(), held);
        }
        self.shown
            && self.chrome
            && !self.zen
            && !self.over.any()
            && !self.panning
            && !self.menu
            && !held
            && self.slot().is_none_or(|s| s.error.is_none())
            && !self.files.is_empty()
    }

    /// The window opened: fullscreen and the scale factor act on it.
    pub fn opened_window(&mut self, id: window::Id) -> Task<Msg> {
        self.window = Some(id);
        window::scale_factor(id).map(Msg::Scale)
    }

    /// The pool's results, while the pool exists.
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        self.pool
            .is_some()
            .then(|| Subscription::run_with(self.channel, results).map(Msg::Done))
    }
}
