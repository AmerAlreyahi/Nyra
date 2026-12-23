// SPDX-License-Identifier: GPL-3.0-or-later
//! `step`: every message the Viewer answers, its keys, going to the next image and fullscreen.

use super::*;

/// How far an arrow moves a zoomed photo (of the window's side).
const PUSH: f32 = 0.12;

impl Viewer {
    /// The minimap is on screen: the image is larger than the stage and not turned a quarter (the
    /// map shows the image as stored).
    pub fn minimap_shown(&self) -> bool {
        let Some(image) = self.turned() else {
            return false;
        };
        self.turn().quarters.is_multiple_of(2)
            && self
                .shown_view()
                .overflows(image, self.viewport, self.scale)
            && self.slot().is_some_and(|s| s.level.is_some())
    }

    pub(super) fn step(
        &mut self,
        msg: Msg,
        settings: &mut settings::Viewer,
        rtl: bool,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Msg::Open(path) => return self.open(path, self.viewport),
            Msg::Listed(generation, result) => {
                if generation != self.opened {
                    return Task::none();
                }
                match result {
                    Ok(s) if !s.files.is_empty() => {
                        // keep the current image current (it may have been the only one so far)
                        let current = self.current().cloned();
                        self.index = current
                            .and_then(|c| s.files.iter().position(|f| *f == c))
                            .unwrap_or(s.index.min(s.files.len() - 1));
                        self.files = s.files;
                        self.slideshow_on_listed(settings);
                        return self.want();
                    }
                    // an empty folder: the empty state; an unreadable one keeps the single file
                    Ok(_) => {
                        if self.files.is_empty() {
                            self.index = 0;
                        }
                    }
                    Err(e) => eprintln!("nyra: listing the folder: {e}"),
                }
            }
            Msg::Done(done) => {
                let t = self.done(done);
                if self.slideshow.active {
                    let s = self.slideshow_on_decode(settings);
                    return Task::batch([t, s]);
                }
                return t;
            }
            Msg::Allocated(path, generation, level) => {
                self.allocated(&path, generation, level);
                if self.slideshow.active {
                    return self.slideshow_on_decode(settings);
                }
            }
            Msg::Go(go) if self.slideshow.active => {
                return match go {
                    Go::Next => self.slideshow_step(true, settings),
                    Go::Previous => self.slideshow_step(false, settings),
                    Go::First | Go::Last => Task::none(),
                };
            }
            Msg::Go(go) => return self.go(go, settings),
            Msg::Key(key) => return self.key(key, settings, rtl, fx),
            Msg::ZoomIn
            | Msg::ZoomOut
            | Msg::Zoom(_)
            | Msg::Wheel { .. }
            | Msg::Toggle(_)
            | Msg::Pan(_)
                if self.slideshow.active => {}
            Msg::ZoomIn | Msg::ZoomOut => {
                let up = matches!(msg, Msg::ZoomIn);
                let centre = Point::new(self.viewport.width / 2.0, self.viewport.height / 2.0);
                self.zoom_step(zoom::StepInput::Ladder(up), centre);
                self.menu = false;
                return self.want();
            }
            // (the choice opens the next photos too, until Nyra closes: only Settings › Viewer ›
            // Opening size is kept between runs, owner 2026-12-23)
            Msg::Zoom(mode) => {
                self.zoom_snap.reset();
                self.snap();
                match mode {
                    zoom::Mode::Scale(z) => {
                        if let Some(image) = self.turned() {
                            let centre =
                                Point::new(self.viewport.width / 2.0, self.viewport.height / 2.0);
                            self.view
                                .zoom_to(z, centre, image, self.viewport, self.scale);
                        }
                        if (z - 1.0).abs() < 1e-3 {
                            self.default_mode = zoom::Mode::Scale(1.0);
                        }
                    }
                    other => {
                        self.view.set(other);
                        self.default_mode = other;
                    }
                }
                self.menu = false;
                return self.want();
            }
            Msg::Menu => self.menu = !self.menu && self.zoom().is_some(),
            Msg::MenuClose => self.menu = false,
            Msg::Wheel { notches, at } => {
                // (a NaN or infinite delta would make the zoom NaN: ignored)
                if self.turned().is_some()
                    && notches.is_finite()
                    && notches != 0.0
                    && at.x.is_finite()
                    && at.y.is_finite()
                {
                    let input = match notches.abs() >= 1.0 {
                        true => zoom::StepInput::Ladder(notches > 0.0),
                        false => zoom::StepInput::Continuous(notches),
                    };
                    self.zoom_step(input, at);
                    return self.want();
                }
            }
            Msg::Toggle(at) => {
                if self.turned().is_some() {
                    self.zoom_snap.reset();
                    self.glide_step(|v, image, stage, sf| v.toggle(at, image, stage, sf));
                    return self.want();
                }
            }
            Msg::Frame(now) => {
                match self.glide {
                    Some(g) if !g.done(now) => self.drawn = Some(zoom::View::posed(g.at(now))),
                    _ => self.snap(),
                }
                self.anim_tick(now);
            }
            Msg::DoubleClick => {
                if self.slideshow.active
                    || std::mem::take(&mut self.slideshow.suppress_double_click)
                {
                    return Task::none();
                }
                return self.set_fullscreen(!self.fullscreen);
            }
            // the click that closes the zoom menu does only that (as in the Player)
            Msg::Click if self.slideshow.active => return self.slideshow_click(),
            Msg::Click if self.menu => {
                self.slideshow.suppress_double_click = false;
                self.menu = false;
                // (nothing of the controls changed: a double click has nothing to take back)
                self.before_click = None;
            }
            Msg::Click => {
                self.slideshow.suppress_double_click = false;
                self.before_click = Some((self.zen, self.chrome));
                // visible: hide on purpose; hidden (idle or zen): show
                let hide = self.chrome && !self.zen;
                self.zen = hide;
                self.chrome = !hide;
                self.by_hand.hid(self.last_at);
                self.menu = false;
                self.over.clear();
            }
            Msg::UndoClick => {
                if let Some((zen, chrome)) = self.before_click.take() {
                    (self.zen, self.chrome) = (zen, chrome);
                }
            }
            Msg::Pan(by) => {
                self.panning = true;
                self.zoom_snap.reset();
                self.take_over();
                if let Some(image) = self.turned() {
                    self.view.pan_by(by, image, self.viewport, self.scale);
                }
            }
            Msg::Viewport(size) => {
                if size != self.viewport && size.width > 0.0 && size.height > 0.0 {
                    self.zoom_snap.reset();
                    self.stage_changed();
                    self.viewport = size;
                    self.anim_on_room_changed();
                    return self.want();
                }
            }
            Msg::Scale(s) => {
                if s.is_finite() && s > 0.0 && s != self.scale {
                    self.zoom_snap.reset();
                    self.stage_changed();
                    self.scale = s;
                    self.anim_on_room_changed();
                    return self.want();
                }
            }
            Msg::Rotate(cw) => {
                if let Some(path) = self.current().cloned() {
                    self.zoom_snap.reset();
                    // the photo turns from where it is drawn (size and place glide with the
                    // turn; instant with reduced motion and on the CPU renderer)
                    let now = Instant::now();
                    let carried = self.spin_at(now);
                    let from = self
                        .turned()
                        .map(|im| self.shown_view().pose(im, self.viewport, self.scale));
                    let t = self.turns.entry(path).or_default();
                    t.quarters = (t.quarters + if cw { 1 } else { 3 }) % 4;
                    self.view.set(self.mode_kept(settings.lock_zoom));
                    self.snap();
                    if let (Some(from), Some(image)) = (from, self.turned()) {
                        let to = self.view.pose(image, self.viewport, self.scale);
                        self.glide = zoom::Glide::new(from, to, now);
                        self.drawn = self.glide.map(|g| zoom::View::posed(g.at(now)));
                    }
                    // (the turn itself; none with reduced motion or on the CPU renderer)
                    self.spin = lucidra_kit::anim::Glide::new([0.0], now);
                    if !lucidra_kit::motion::reduced() && !lucidra_kit::fade::cpu() {
                        // (a turn while one glides carries on from where it is drawn)
                        // (never more than a quarter turn behind: a held key does not pile up)
                        let by = (carried - if cw { 1.0 } else { -1.0 }).clamp(-1.0, 1.0);
                        self.spin = lucidra_kit::anim::Glide::with(
                            [by],
                            lucidra_kit::motion::Move::spring(lucidra_kit::motion::GLIDE),
                            now,
                        );
                        self.spin.set([0.0], now);
                    }
                }
            }
            // ponytail: the flip swaps when the mirrored texture arrives (a decode, no tween);
            // keep the old level as a leaving copy and crossfade (`Ghost`) when it feels abrupt.
            Msg::Flip => {
                if let Some(path) = self.current().cloned() {
                    let t = self.turns.entry(path.clone()).or_default();
                    t.flip = !t.flip;
                    self.anim_on_flip(&path);
                    return self.flip_shown(&path);
                }
            }
            Msg::Info => {
                settings.info = !settings.info;
                fx.save = true;
                // (the panel is chrome: asking for it leaves zen, never both at once)
                self.zen = false;
                self.chrome = true;
            }
            Msg::CloseInfo => {
                settings.info = false;
                fx.save = true;
            }
            Msg::Zen => {
                self.zen = !self.zen;
                self.chrome = !self.zen;
                self.by_hand.hid(self.last_at);
                self.over.clear();
                self.menu = false;
                self.last_move = Instant::now();
            }
            Msg::Fullscreen => return self.set_fullscreen(!self.fullscreen),
            Msg::Moved(at) => self.moved(at),
            Msg::Press(up) => self.panning &= !up,
            Msg::Over(region, over) => {
                self.over.set(region, over);
                if over {
                    self.chrome = !self.zen || self.chrome;
                }
                self.last_move = Instant::now();
            }
            Msg::LockZoom => {
                settings.lock_zoom = !settings.lock_zoom;
                fx.save = true;
                self.menu = false;
            }
            Msg::Files(act) => return self.files_step(act, settings, fx),
            Msg::Beat(now) => {
                self.edits.tick(now);
                if self
                    .note
                    .is_some_and(|(at, _)| now.saturating_duration_since(at) >= NOTE_FOR)
                {
                    self.note = None;
                }
                if self.may_hide(self.held) && now.saturating_duration_since(self.last_move) >= IDLE
                {
                    if self.slideshow.active {
                        self.slideshow.controls = false;
                    } else {
                        self.chrome = false;
                    }
                    self.over.clear();
                }
            }
            Msg::Library => return self.close(),
            // (the app does these: it owns the failure line and the Copied note)
            Msg::ShowInFolder | Msg::GetDecoder | Msg::CopyPath | Msg::Favourite => {}
            Msg::Slideshow(m) => return self.slideshow_msg(m, settings, fx),
            Msg::Anim(m) => return self.anim_msg(m),
        }
        Task::none()
    }

    /// Esc (spec flow 1 step 10, AC-UXF-3): the menu, then the info panel, then zen, then full
    /// screen, then the Viewer itself closes to the library.
    pub fn escape(&mut self, settings: &mut settings::Viewer) -> (Task<Msg>, Effects) {
        if self.slideshow.active {
            return (self.slideshow_escape(), Effects::default());
        }
        if self.menu {
            self.menu = false;
        } else if settings.info {
            settings.info = false;
            return (
                Task::none(),
                Effects {
                    save: true,
                    ..Effects::default()
                },
            );
        } else if self.zen || self.fullscreen {
            // (one Esc leaves full screen, hidden controls or not, as every player does)
            self.zen = false;
            self.chrome = true;
            self.last_move = Instant::now();
            if self.fullscreen {
                return (self.set_fullscreen(false), Effects::default());
            }
        } else {
            return (self.close(), Effects::default());
        }
        (Task::none(), Effects::default())
    }

    pub(super) fn set_fullscreen(&mut self, on: bool) -> Task<Msg> {
        self.fullscreen = on;
        crate::fullscreen::set(self.window, on)
    }

    pub(super) fn moved(&mut self, at: Point) {
        if !lucidra_kit::motion::woke(&mut self.last_at, at) {
            return;
        }
        self.last_move = self.now();
        // (hidden on purpose: the click's own shake does not bring them back, a real move does)
        if self.zen && !self.slideshow.active && !self.by_hand.moved(at) {
            return;
        }
        self.zen = false;
        if self.slideshow.active {
            self.slideshow.controls = true;
        } else {
            self.chrome = true;
        }
    }

    pub(super) fn key(
        &mut self,
        key: Key,
        settings: &mut settings::Viewer,
        rtl: bool,
        fx: &mut Effects,
    ) -> Task<Msg> {
        if self.slideshow.active {
            return match slideshow::Slideshow::map_key(key, rtl) {
                Some(m) => self.step(Msg::Slideshow(m), settings, rtl, fx),
                None => Task::none(),
            };
        }
        // a photo zoomed past the window: the arrows move over it, as in the Windows Photos app;
        // at its edge ← and → go on to the photo that way
        let push = match key {
            Key::Left => Some((1.0, 0.0)),
            Key::Right => Some((-1.0, 0.0)),
            Key::Up => Some((0.0, 1.0)),
            Key::Down => Some((0.0, -1.0)),
            _ => None,
        };
        if let Some((x, y)) = push
            && self.push_photo(x, y)
        {
            return Task::none();
        }
        let msg = match key {
            Key::Up | Key::Down => return Task::none(),
            // ← / → as seen: in RTL the next image is on the left
            Key::Left => Msg::Go(if rtl { Go::Next } else { Go::Previous }),
            Key::Right => Msg::Go(if rtl { Go::Previous } else { Go::Next }),
            Key::Home => Msg::Go(Go::First),
            Key::End => Msg::Go(Go::Last),
            Key::ZoomIn => Msg::ZoomIn,
            Key::ZoomOut => Msg::ZoomOut,
            Key::Fit => Msg::Zoom(zoom::Mode::Fit),
            Key::Fill => Msg::Zoom(zoom::Mode::Fill),
            Key::Actual => Msg::Zoom(zoom::Mode::Scale(1.0)),
            Key::Double => Msg::Zoom(zoom::Mode::Scale(2.0)),
            Key::RotateCw => Msg::Rotate(true),
            Key::RotateCcw => Msg::Rotate(false),
            Key::Info => Msg::Info,
            Key::Zen => Msg::Zen,
            Key::Fullscreen => Msg::Fullscreen,
            Key::Slideshow => Msg::Slideshow(slideshow::Msg::Start),
            Key::NextPhoto if self.anim.can_toggle_pause() => Msg::Anim(anim::Msg::TogglePause),
            Key::NextPhoto => Msg::Go(Go::Next),
            Key::PreviousPhoto => Msg::Go(Go::Previous),
            Key::PrevFrame => Msg::Anim(anim::Msg::StepFrame(-1)),
            Key::NextFrame => Msg::Anim(anim::Msg::StepFrame(1)),
            Key::Trash => Msg::Files(files::Act::Ask),
            Key::Rename => Msg::Files(files::Act::Rename),
            Key::Undo => Msg::Files(files::Act::Undo),
            Key::Favourite => Msg::Favourite,
        };
        self.step(msg, settings, rtl, fx)
    }

    /// Moves a zoomed photo by a step toward (`x`, `y`); whether it moved (fitted, filling the
    /// window, or at that edge: no).
    fn push_photo(&mut self, x: f32, y: f32) -> bool {
        let (Some(image), zoom::Mode::Scale(_)) = (self.turned(), self.view.mode) else {
            return false;
        };
        let (stage, sf) = (self.viewport, self.scale);
        let before = self.view.pan;
        let step = iced::Vector::new(x * stage.width, y * stage.height) * PUSH;
        self.take_over();
        self.view.pan_by(step, image, stage, sf);
        let moved = self.view.pan - before;
        moved.x.abs() > 0.5 || moved.y.abs() > 0.5
    }

    /// The index `go` leads to (`None`: there is nothing that way). With `wrap` (Settings ›
    /// Viewer › Loop at folder ends) Next on the last photo leads to the first and Previous on
    /// the first to the last (AC-UXF-4); without, AC-VIEW-2's no-wrap.
    pub fn target(&self, go: Go, wrap: bool) -> Option<usize> {
        let last = self.files.len().checked_sub(1)?;
        let to = match go {
            Go::Next if self.index < last => self.index + 1,
            Go::Next => wrap.then_some(0)?,
            Go::Previous if self.index > 0 => self.index - 1,
            Go::Previous => wrap.then_some(last)?,
            Go::First => 0,
            Go::Last => last,
        };
        (to != self.index).then_some(to)
    }

    /// The photo shown now slides out while the next one slides in (AC-ML-5; a step, or a trash
    /// that takes the photo away); a step that finds a slide still going (a held key) skips it.
    pub(super) fn slide_from_here(&mut self, forward: bool) {
        let now = self.clock.unwrap_or_else(Instant::now);
        // (a held key is told by the time since the last step, not by the slide still going: a
        // skipped step leaves the slide idle, and the next repeat would slide again)
        let held = self
            .last_step
            .is_some_and(|t| now.saturating_duration_since(t) < lucidra_kit::motion::SLIDE);
        self.last_step = Some(now);
        self.ghost = match held {
            true => None,
            false => self.ghost_now(),
        };
        self.slide = Slide::idle(now);
        // (a step shows the next photo as it was left: no turn in flight)
        self.spin = lucidra_kit::anim::Glide::new([0.0], now);
        if self.ghost.is_some() {
            self.slide.start(forward, now);
            self.prune_slide(now);
        }
    }

    pub(super) fn go(&mut self, go: Go, settings: &settings::Viewer) -> Task<Msg> {
        let Some(to) = self.target(go, settings.loop_ends) else {
            return Task::none();
        };
        // a step past an end says where it came to (AC-UXF-4)
        self.note = match (go, to.cmp(&self.index)) {
            (Go::Next, Ordering::Less) => Some((Instant::now(), Wrap::First)),
            (Go::Previous, Ordering::Greater) => Some((Instant::now(), Wrap::Last)),
            _ => None,
        };
        let forward = match go {
            Go::Next => true,
            Go::Previous => false,
            Go::First | Go::Last => to > self.index,
        };
        self.slide_from_here(forward);
        // (the name field is for the photo it was opened on)
        self.edits.renaming = None;
        self.index = to;
        self.anim_sync_current();
        // fit and fill are kept, a set zoom resets (flow 1 step 6) unless it is locked
        self.view.set(self.mode_kept(settings.lock_zoom));
        self.zoom_snap.reset();
        self.snap(); // (next / previous is instant)
        self.menu = false;
        self.want()
    }
}
