// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's free zoom, pan and size preset on `Video` (docs/specs/video-zoom.md): keys, the
//! wheel, the drag, Esc, and the view `sync` tells the engine. The math is `zoom`.

use super::zoom::{self, Pose};
use super::*;

/// One Alt+arrow pans this share of the stage (mpv's own step is a tenth).
const PAN_STEP: f32 = 0.1;

impl Video {
    /// The picture is zoomed in (the pill shows).
    pub fn zoomed(&self) -> bool {
        self.zoom.zoomed()
    }

    /// The zoom pill shows: zoomed, and no volume note (one toast at a time).
    pub fn zoom_pill_shown(&self) -> bool {
        self.covers() && self.zoomed() && self.volume_note.is_none()
    }

    /// A glide runs: the frame clock is wanted.
    pub fn zoom_gliding(&self) -> bool {
        self.covers() && self.zoom.gliding()
    }

    /// Device px per logical px (the surface's size over the stage's; 1 before it has drawn).
    fn device_scale(&self) -> f32 {
        let physical = self.frames.as_ref().map_or(0, |f| f.target().0) as f32;
        match (physical > 0.0, self.viewport.width > 0.0) {
            (true, true) => physical / self.viewport.width,
            _ => 1.0,
        }
    }

    /// The film's rotation flag in quarter turns (0 with no film).
    fn turns(&self) -> u8 {
        self.frames.as_ref().map_or(0, |f| f.turns())
    }

    /// The film's size on the stage before zoom, with the size preset.
    pub fn picture(&self) -> Size {
        // (as shown: a film flagged as turned has its width and height swapped)
        let video = self.frames.as_ref().map_or((0, 0), |f| f.display());
        zoom::picture(self.size, video, self.viewport, self.device_scale())
    }

    /// A pointer position (window px) as px from the stage's centre.
    fn centre_offset(&self, at: Point) -> (f32, f32) {
        (
            at.x - self.viewport.width / 2.0,
            at.y - self.viewport.height / 2.0,
        )
    }

    /// Zooms to `to` about `at` (the pointer; `None`: the stage's centre).
    fn zoom_to(&mut self, to: f32, at: Option<Point>) {
        let at = at.map_or((0.0, 0.0), |p| self.centre_offset(p));
        let pose = match to <= zoom::MIN + 1e-3 {
            // fit: the pan is gone too (the picture is back in its place)
            true => Pose::REST,
            false => zoom::about(self.zoom.target(), to, at, self.picture(), self.viewport),
        };
        self.zoom.go(pose, Instant::now(), true);
    }

    /// `notches` steps (positive in) about the pointer or the centre.
    pub(super) fn zoom_notches(&mut self, notches: i32, pointer: bool) {
        let at = pointer.then_some(self.last_at).flatten();
        self.zoom_to(zoom::step(self.zoom.target().z, notches), at);
    }

    /// Ctrl + wheel: `lines` notches (fractional for a touchpad; positive in) about the pointer,
    /// whatever else is on: no mode (AC-VZ-1). Only while the Player covers the window.
    pub(super) fn zoom_wheel(&mut self, lines: f32) {
        if self.covers() && lines != 0.0 {
            self.zoom_to(zoom::scale(self.zoom.target().z, lines), self.last_at);
            // one toast at a time: the zoom pill replaces the volume note
            self.volume_note = None;
        }
    }

    /// Moves the picture by `by` px (clamped); at once when `glide` is false (a drag).
    pub(super) fn zoom_pan(&mut self, by: (f32, f32), glide: bool) {
        if !self.zoom.zoomed() {
            return;
        }
        let p = self.zoom.target();
        let pose = zoom::clamp(
            Pose {
                x: p.x + by.0,
                y: p.y + by.1,
                ..p
            },
            self.picture(),
            self.viewport,
        );
        self.zoom.go(pose, Instant::now(), glide);
    }

    /// Back to 100 % (Esc, a double click, a new film).
    pub(super) fn exit_zoom(&mut self) {
        self.zoom.go(Pose::REST, Instant::now(), true);
    }

    /// The pose held inside its clamp again (the stage or the size preset changed).
    pub(super) fn reclamp(&mut self) {
        let pose = zoom::clamp(self.zoom.target(), self.picture(), self.viewport);
        self.zoom.go(pose, Instant::now(), false);
    }

    pub(super) fn zoom_key(&mut self, key: ZoomKey) {
        match key {
            ZoomKey::In => self.zoom_notches(1, false),
            ZoomKey::Out => self.zoom_notches(-1, false),
            // the free zoom only: the size preset stays (AC-VZ-6)
            ZoomKey::Reset => self.zoom.go(Pose::REST, Instant::now(), true),
            ZoomKey::Pan(dx, dy) => {
                let by = (
                    f32::from(dx) * self.viewport.width * PAN_STEP,
                    f32::from(dy) * self.viewport.height * PAN_STEP,
                );
                self.zoom_pan(by, true);
            }
        }
    }

    /// Sets the size preset (Fit, Fill, Stretch, 100 %): the zoom stays on top of it.
    pub(super) fn set_size(&mut self, size: VideoSize) {
        self.size = size;
        self.reclamp();
    }

    /// The press on a zoomed stage starts a drag; its release without one is the click.
    pub(super) fn stage_press(&mut self) -> Task<Msg> {
        match self.zoomed() {
            true => {
                self.pressed = Some((self.last_at.unwrap_or(Point::ORIGIN), false));
                Task::none()
            }
            false => self.stage_click(),
        }
    }

    pub(super) fn stage_release(&mut self) -> Task<Msg> {
        match self.pressed.take() {
            Some((_, false)) => self.stage_click(),
            _ => Task::none(),
        }
    }

    /// The pointer moved to `at` with a press down on a zoomed stage: a drag past the slop pans.
    pub(super) fn drag_to(&mut self, at: Point) {
        let Some((from, dragged)) = self.pressed else {
            return;
        };
        if !dragged && from.distance(at) <= MOVE_SLOP {
            return;
        }
        self.pressed = Some((at, true));
        self.zoom_pan((at.x - from.x, at.y - from.y), false);
    }

    /// The view the engine should have at `now`: the preset and the zoom while the Player covers
    /// the window; the plain picture in the floating player's card (AC-VZ-4).
    pub(super) fn view_at(&self, now: Instant) -> View {
        match self.covers() {
            true => zoom::view(self.size, self.zoom.at(now), self.picture(), self.turns()),
            false => View::default(),
        }
    }

    /// Tells the engine when the view changed (nothing per frame while it rests).
    pub(super) fn sync_view(&mut self) {
        let view = self.view_at(Instant::now());
        if view == self.sent {
            return;
        }
        if let Some(e) = &self.engine {
            self.sent = view;
            e.set_view(view);
        }
    }

    /// A press on the stage (AC-UXF-5): one click plays or pauses, two close together are full
    /// screen (the first click's toggle undone); the click that closes a menu does only that.
    fn stage_click(&mut self) -> Task<Msg> {
        let now = Instant::now();
        let double = self
            .last_press
            .is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE_CLICK);
        match (double, self.menu.take()) {
            (true, _) => {
                self.last_press = None;
                if let Some(e) = &self.engine
                    && self.playable()
                {
                    if let Some((ended, resume, at)) = self.before_press.take() {
                        (self.ended, self.resume, self.position) = (ended, resume, at);
                        e.seek(at, true);
                    }
                    e.set_paused(self.paused_before_press);
                }
                self.before_press = None;
                // zoomed in, a double click is "back to fit" (the picture's own gesture);
                // otherwise it is full screen
                if self.zoomed() {
                    self.exit_zoom();
                    return Task::none();
                }
                return self.set_fullscreen(!self.fullscreen);
            }
            (false, Some(_)) => self.last_press = None,
            (false, None) => {
                self.last_press = Some(now);
                self.paused_before_press = self.paused;
                self.before_press = (self.ended || self.resume.is_some()).then_some((
                    self.ended,
                    self.resume,
                    self.position,
                ));
                self.play_pause();
            }
        }
        Task::none()
    }
}
