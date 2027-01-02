// SPDX-License-Identifier: GPL-3.0-or-later
//! `sync` and `step`: every message the Player answers, and the CPU-frame path.

use super::*;

impl Video {
    /// What follows the state after every message: the sleep hold, the positions wanted,
    /// the subtitle lift.
    pub(super) fn sync(&mut self) {
        // (a recording goes on while the film is paused)
        let busy = self.playing() || self.rec.now().is_some();
        let hold = self.shown && busy && self.keep_awake;
        match (hold, self.awake.is_some()) {
            // (a refused hold is not asked again on every message: once per play)
            (true, false) if !self.awake_refused => {
                self.awake = Awake::hold();
                self.awake_refused = self.awake.is_none();
            }
            (false, _) => {
                self.awake = None;
                self.awake_refused = false;
            }
            _ => {}
        }
        // the pictures it publishes: every one expanded, fewer in the card, one a second hidden
        if let Some(f) = &self.frames {
            f.set_max_rate(self.max_rate());
        }
        let Some(e) = &self.engine else {
            return;
        };
        // the position, about once a second, whenever the Player shows — also with the chrome
        // hidden: it is what the resume list saves when the film is left (breaker 1); one
        // message a second, no drawing (the timecode is not on screen then)
        e.want_position(self.shown);
        self.sync_view();
        let subs = (self.sub_delay, self.sub_scale);
        if subs != self.sub_sent
            && let Some(e) = &self.engine
        {
            if subs.0 != self.sub_sent.0 {
                e.set_subtitle_delay(subs.0);
            }
            if subs.1 != self.sub_sent.1 {
                e.set_subtitle_scale(subs.1);
            }
            self.sub_sent = subs;
        }
        self.sync_tune();
        self.sync_cast();
        let Some(e) = &self.engine else {
            return;
        };
        let shown = self.covers() && self.chrome;
        let pos = match shown {
            true => self.sub_lift(),
            false => SUB_REST,
        };
        if pos != self.sub_pos {
            self.sub_pos = pos;
            e.set_subtitle_position(pos);
        }
    }

    /// mpv's `sub-pos` (% of the picture's height) that keeps the subtitle clear of the controls
    /// card: the card's top less the letterbox under the picture.
    pub(super) fn sub_lift(&self) -> u32 {
        let video = self.frames.as_ref().map(|f| f.display()).unwrap_or((16, 9));
        let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
        let area = self.viewport;
        if area.width <= 0.0 || area.height <= 0.0 {
            return SUB_REST;
        }
        let shown_h = (area.width * vh / vw).min(area.height);
        let bar = (area.height - shown_h) / 2.0;
        let controls = match self.cutting() {
            true => 2.0 * 16.0 + crate::view::video_cut::HEIGHT,
            false => SUB_LIFT,
        };
        let over = (controls - bar).max(0.0);
        let percent = 100.0 - over * 100.0 / shown_h.max(1.0);
        (percent.round().clamp(0.0, 100.0)) as u32
    }

    pub(super) fn step(
        &mut self,
        msg: Msg,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        // (another control was used: the time field is a clock again)
        if self.goto.is_some()
            && matches!(
                msg,
                Msg::Key(_)
                    | Msg::PlayPause
                    | Msg::Seek(_)
                    | Msg::Volume(_)
                    | Msg::Mute
                    | Msg::Menu(_)
                    | Msg::AbLoop(_)
                    | Msg::Fullscreen
            )
            && !matches!(msg, Msg::Key(Key::GoTo))
        {
            let _ = self.go_to(GoTo::Leave);
        }
        if self.cutting() {
            match msg {
                // (another menu belongs to the controls: they are back)
                Msg::Menu(m) if m != Menu::Copy => self.cut.open = None,
                Msg::Menu(_) | Msg::Key(_) | Msg::PlayPause => self.type_kept(),
                _ => {}
            }
        }
        match msg {
            Msg::Menu(Menu::Copy) if !self.cutting() => {}
            Msg::Started(generation, made) => {
                if generation != self.generation {
                    return Task::none(); // a closed Player's engine: dropped here
                }
                self.starting = false;
                match made {
                    Ok(Engine(e, film)) => {
                        if self.shown {
                            self.engine_loading(e, film, settings);
                        }
                    }
                    Err(e) => {
                        self.pending = None;
                        self.failure = Some(match e {
                            mpv::Error::Missing(tried) => Failure::Missing(tried),
                            other => Failure::Start(other.to_string()),
                        });
                    }
                }
            }
            // (it plays on a TV: that one's place counts)
            Msg::Engine(e) if self.not_here(&e) => {}
            Msg::Cast(m) => return self.cast(m, settings, fx),
            Msg::Engine(VideoEvent::PictureSaved(r)) => return self.picture_saved(r),
            Msg::Engine(VideoEvent::Recorded(r)) => return self.recorded(r),
            Msg::Engine(VideoEvent::Duration(d)) => {
                self.duration = Some(d);
                return self.weigh();
            }
            Msg::Rec(m) => return self.record(m, fx, settings),
            Msg::Disc(act) => return self.disc_act(act, settings),
            Msg::Engine(e) => {
                let opened = matches!(e, VideoEvent::Loaded { .. });
                self.engine_event(e, settings, fx);
                if opened {
                    return self.look_ahead(settings);
                }
            }
            Msg::Found(path, r) => self.found(&path, r),
            Msg::Listed(path, r) => return self.listed(&path, r, settings, fx),
            Msg::Key(k) => return self.key(k, settings, fx),
            Msg::PlayPause => self.play_pause(),
            Msg::Seek(t) => {
                self.scrubbing = true;
                self.seek_to(f64::from(t), false);
            }
            Msg::SeekDone(t) => {
                self.scrubbing = false;
                self.seek_to(f64::from(t), true);
            }
            Msg::Hover(at) => {
                self.hover = at;
                // (the floating card's scrubber shows the timecode alone: no previews made for it)
                if !self.mini {
                    return self.seek_hover(at);
                }
            }
            Msg::SeekThumb(made) => return self.seek_made(made),
            Msg::Volume(v) if self.cast_volume(Some(v)) => {}
            Msg::Mute if self.cast_volume(None) => {}
            Msg::Volume(v) => {
                let v = v.min(Player::FILM_VOLUME);
                settings.player.volume = v;
                if let Some(e) = &self.engine {
                    e.set_volume(v);
                    if settings.player.muted && v > 0 {
                        settings.player.muted = false;
                        e.set_muted(false);
                    }
                }
                fx.save = true;
            }
            Msg::Mute => {
                settings.player.muted ^= true;
                if let Some(e) = &self.engine {
                    e.set_muted(settings.player.muted);
                }
                fx.save = true;
            }
            Msg::Menu(m) => {
                self.menu = match self.menu == Some(m) {
                    true => None,
                    false => Some(m),
                };
                // (each time it opens they are looked for again)
                self.cast.found = None;
                if self.menu == Some(Menu::Audio)
                    && let Some(e) = &self.engine
                {
                    // (listing them wakes the system's sound: only when they are about to be seen)
                    e.watch_devices();
                }
                self.show_chrome();
                self.last_move = Instant::now();
            }
            Msg::CloseMenu => self.menu = None,
            Msg::Speed(s) => {
                let s = self.playable_speed(s);
                self.speed = s;
                self.menu = None;
                if let Some(e) = &self.engine {
                    e.set_speed(s);
                }
                // remembered for the next film (AC-UXF-5)
                settings.video.speed = s;
                fx.save = true;
            }
            Msg::AbLoop(action) => {
                self.menu = None;
                let playable = self.playable();
                let now = self.position_now();
                if let Some(from) = abloop::apply(
                    &mut self.abloop,
                    action,
                    now,
                    self.duration,
                    playable,
                    self.ended,
                    self.engine.as_ref(),
                ) {
                    self.ended = false;
                    self.place(from);
                    if let Some(e) = &self.engine {
                        e.seek(from, true);
                        e.set_paused(false);
                    }
                }
            }
            Msg::Audio(id) => {
                self.menu = None;
                if let Some(e) = &self.engine {
                    e.set_audio(id);
                }
                // (a track with no language remembers none: the next film keeps its default)
                settings.video.audio_lang = self.lang_of(TrackKind::Audio, id);
                fx.save = true;
            }
            Msg::Subtitle(id) => {
                self.menu = None;
                if id.is_some() && id == self.second {
                    self.set_second(None);
                }
                if let Some(e) = &self.engine {
                    e.set_subtitle(id);
                }
                settings.video.subtitles = id.is_some();
                if id.is_some() {
                    settings.video.sub_lang = self.lang_of(TrackKind::Subtitle, id);
                }
                fx.save = true;
            }
            Msg::LoadSubtitle => {
                self.menu = None;
                return pick_subtitle();
            }
            Msg::SubtitlePicked(Some(path)) => self.add_subtitle(&path),
            Msg::SubtitlePicked(None) => {}
            Msg::LoadSound => {
                self.menu = None;
                return pick_sound();
            }
            Msg::SoundPicked(Some(path)) if self.playable() => {
                if let Some(e) = &self.engine {
                    e.add_sound(&path);
                }
            }
            Msg::SoundPicked(_) => {}
            Msg::GoTo(to) => return self.go_to(to),
            Msg::Marks(m) => return self.mark(m),
            Msg::Cut(m) => return self.cut(m, settings, fx),
            Msg::OnTop => return self.set_on_top(!self.on_top),
            Msg::Hide => self.toggle_chrome(),
            Msg::SubDelay(later) => {
                let by = if later {
                    SUB_DELAY_STEP
                } else {
                    -SUB_DELAY_STEP
                };
                self.sub_delay = tune::stepped(self.sub_delay, by, SUB_DELAY_MAX);
            }
            Msg::SubSize(size) => {
                settings.video.sub_size = size;
                self.sub_scale = size.scale();
                fx.save = true;
            }
            Msg::Fullscreen => {
                self.menu = None;
                return self.set_fullscreen(!self.fullscreen);
            }
            Msg::Close => {
                let (task, f) = self.close(settings);
                fx.save |= f.save;
                fx.wrote = f.wrote;
                return task;
            }
            Msg::Collapse => {
                self.menu = None;
                self.goto = None;
                self.cut.open = None;
                self.hover = None;
                let _ = self.seek_hover(None);
                self.scrubbing = false;
                self.over.clear();
                self.mini = true;
                let small = self.window_min(false);
                return match self.fullscreen {
                    true => Task::batch([self.set_fullscreen(false), small]),
                    false => small,
                };
            }
            Msg::Expand => {
                self.mini = false;
                self.show_chrome();
                return self.window_min(true);
            }
            Msg::Step(forward) => {
                return self.step_to(self.list.step(forward).cloned(), settings, fx);
            }
            Msg::PlayAt(i) => {
                let entry = self.list.entries.get(i).cloned();
                return self.step_to(entry, settings, fx);
            }
            Msg::CancelNext => self.next_card = None,
            Msg::AutoNext(on) => {
                settings.player.autoplay_next = on;
                if !on {
                    self.next_card = None;
                }
                fx.save = true;
            }
            Msg::Moved(at) => {
                self.drag_to(at);
                self.moved(at);
                if !self.over.any() {
                    self.menu_mouse(at, false);
                }
            }
            Msg::Over(region, over) => self.over.set(region, over),
            Msg::Beat(now) => {
                self.beat(now);
                if self
                    .next_card
                    .is_some_and(|since| now.saturating_duration_since(since) >= NEXT_AFTER)
                {
                    return self.step_to(self.list.next().cloned(), settings, fx);
                }
            }
            // (only once the card shows: before, the saved place must stay)
            Msg::Resume if self.resume_shown() => self.resume_now(),
            Msg::StartOver if self.resume_shown() => {
                if self.resume.take().is_some()
                    && let Some(e) = &self.engine
                {
                    e.set_paused(false);
                }
            }
            Msg::Resume | Msg::StartOver => {}
            Msg::Details => self.details ^= true,
            Msg::Retry => {
                let at = self.position;
                self.details = false;
                // (libmpv missing or mpv not starting: make it again; a file: load it again)
                if matches!(self.failure, Some(Failure::Missing(_) | Failure::Start(_))) {
                    self.engine = None;
                    self.frames = None;
                    self.generation += 1;
                }
                return self.load(at, false, settings);
            }
            // (a press on the film only leaves the time field, as it only closes a menu)
            Msg::StagePress if self.goto.is_some() => return self.go_to(GoTo::Leave),
            Msg::StagePress
                if self.menu.is_none()
                    && (self.last_at).is_some_and(|at| self.menu_mouse(at, true)) => {}
            Msg::StagePress => return self.stage_press(),
            Msg::StageRelease => return self.stage_release(),
            Msg::Frame(now) => self.zoom_tick(now),
            Msg::Size(size) => self.set_size(size),
            Msg::Tune(t) => return self.tuned(t, settings, fx),
            Msg::Viewport(size) => self.set_viewport(size),
            Msg::Modifiers(m) => self.modifiers = m,
            Msg::Wheel(delta) => {
                // Ctrl + wheel zooms about the pointer, always, with no mode (AC-VZ-1); Ctrl+Shift
                // is the 1 s seek below. (hostile numbers change nothing; a huge delta is a few notches)
                let m = self.modifiers;
                if (m.control() || m.command()) && !m.shift() {
                    let lines = match delta {
                        iced::mouse::ScrollDelta::Lines { y, .. } => y,
                        iced::mouse::ScrollDelta::Pixels { y, .. } => y / WHEEL_NOTCH_PX,
                    };
                    self.zoom_wheel(lines.clamp(-MAX_NOTCHES, MAX_NOTCHES));
                    return Task::none();
                }
                // (a hostile or broken device: NaN / infinity change nothing, a huge delta is a
                // few notches, never an overflow)
                let notches = match delta {
                    iced::mouse::ScrollDelta::Lines { y, .. } if y.is_finite() => {
                        y.round().clamp(-MAX_NOTCHES, MAX_NOTCHES)
                    }
                    iced::mouse::ScrollDelta::Pixels { y, .. } if y.is_finite() => {
                        self.wheel_px += y;
                        let n = (self.wheel_px / WHEEL_NOTCH_PX)
                            .trunc()
                            .clamp(-MAX_NOTCHES, MAX_NOTCHES);
                        self.wheel_px = (self.wheel_px - n * WHEEL_NOTCH_PX)
                            .clamp(-WHEEL_NOTCH_PX, WHEEL_NOTCH_PX);
                        n
                    }
                    _ => 0.0,
                };
                if notches != 0.0 && self.modifiers.shift() {
                    // Shift+wheel seeks 5 s, Ctrl+Shift 1 s a notch
                    let step = match self.modifiers.control() || self.modifiers.command() {
                        true => SEEK_FINE,
                        false => SEEK,
                    };
                    self.seek_by(f64::from(notches) * step);
                } else if notches != 0.0 {
                    // the wheel is the volume (AC-UXF-5): a notch is one volume step
                    let by = notches as i32 * i32::from(VOLUME_STEP);
                    let to = tune::louder(self.volume(&settings.player).0, by);
                    self.volume_note = Some(Instant::now()); // (replaces the zoom pill)
                    self.said = None;
                    return self.step(Msg::Volume(to), settings, fx);
                }
            }
        }
        Task::none()
    }

    /// The CPU renderer: the newest frame as an image (at most one per [`CPU_FRAME_EVERY`];
    /// a frame skipped for that is drawn once playback pauses or ends).
    pub(super) fn cpu_frame(&mut self, force: bool) {
        let Some(frames) = &self.frames else {
            return;
        };
        let now = Instant::now();
        let due = force
            || self
                .cpu_at
                .is_none_or(|t| now.duration_since(t) >= CPU_FRAME_EVERY);
        if !due {
            // (taken all the same: the next frame's wake-up comes only after a take)
            drop(frames.take(u64::MAX));
            self.cpu_stale = true;
            return;
        }
        let (width, height, buf) = {
            let Some(f) = frames.take_new(&mut self.cpu_seen) else {
                return;
            };
            // (this window is drawn by the processor: it needs the rows)
            if f.card.is_some() {
                crate::view::surface::refuse_card(frames);
                return;
            }
            // the last image's bytes back, when nothing else holds them (no allocation per frame)
            let reused = match self.cpu_frame.take() {
                Some(Handle::Rgba { pixels, .. }) => pixels.try_into_mut().ok(),
                _ => None,
            };
            if f.width == 0 || f.height == 0 {
                self.cpu_at = Some(now);
                self.cpu_stale = false;
                return;
            }
            let mut buf =
                reused.unwrap_or_else(|| iced::advanced::graphics::core::Bytes::new().into());
            // (under the front lock: one copy of the rows, turned by the film's rotation flag)
            buf.clear();
            buf.reserve(f.width as usize * f.height as usize * 4);
            let (w, h) = f.pack_turned(|px| buf.extend_from_slice(px));
            (w, h, buf)
        };
        let mut buf = buf;
        self.cpu_at = Some(now);
        self.cpu_stale = false;
        // rgb0: the fourth byte is undefined; opaque
        for px in buf.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        // ponytail: a film frame (software-render path, `Bytes` shared with the decoder's buffer), not
        // a photo: it has no scheduler to wait for; hold it too if it ever stalls an animation.
        #[allow(
            clippy::disallowed_methods,
            reason = "a film's frame, shared bytes (AC-OL-2)"
        )]
        let frame = Handle::from_rgba(width, height, buf.freeze());
        self.cpu_frame = Some(frame);
    }

    /// A subtitle file (dropped, or picked with Load file…) is added and selected; before the
    /// film has loaded it waits (mpv's `sub-add` needs a loaded file).
    pub fn add_subtitle(&mut self, path: &Path) {
        match (&self.engine, self.loaded) {
            (Some(e), true) => e.add_subtitle(path),
            _ if self.failure.is_none() => self.queued_subtitles.push(path.to_path_buf()),
            _ => {}
        }
    }
}
