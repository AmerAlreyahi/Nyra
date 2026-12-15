// SPDX-License-Identifier: GPL-3.0-or-later
//! `sync` and `step`: every message the Player answers, and the CPU-frame path.

use super::*;

impl Video {
    /// What follows the state after every message: the sleep hold, the positions wanted,
    /// the subtitle lift.
    pub(super) fn sync(&mut self) {
        let hold = self.shown && self.playing();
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
        let video = self.frames.as_ref().map(|f| f.video()).unwrap_or((16, 9));
        let (vw, vh) = (video.0.max(1) as f32, video.1.max(1) as f32);
        let area = self.viewport;
        if area.width <= 0.0 || area.height <= 0.0 {
            return SUB_REST;
        }
        let shown_h = (area.width * vh / vw).min(area.height);
        let bar = (area.height - shown_h) / 2.0;
        let over = (SUB_LIFT - bar).max(0.0);
        let percent = 100.0 - over * 100.0 / shown_h.max(1.0);
        (percent.round().clamp(0.0, 100.0)) as u32
    }

    pub(super) fn step(
        &mut self,
        msg: Msg,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Msg::Started(generation, made) => {
                if generation != self.generation {
                    return Task::none(); // a closed Player's engine: dropped here
                }
                self.starting = false;
                match made {
                    Ok(Engine(e)) => {
                        if self.shown {
                            self.engine_ready(e, settings);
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
            Msg::Engine(e) => self.engine_event(e, settings, fx),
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
            Msg::Volume(v) => {
                let v = v.min(100);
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
                self.chrome = true;
                self.last_move = Instant::now();
            }
            Msg::CloseMenu => self.menu = None,
            Msg::Speed(s) => {
                let s = s.clamp(SPEED_MIN, SPEED_MAX);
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
                if let Some(from) = abloop::apply(
                    &mut self.abloop,
                    action,
                    self.position,
                    self.duration,
                    playable,
                    self.ended,
                    self.engine.as_ref(),
                ) {
                    self.ended = false;
                    self.position = from;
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
            Msg::Fullscreen => {
                self.menu = None;
                return self.set_fullscreen(!self.fullscreen);
            }
            Msg::Close => {
                let (task, f) = self.close(settings);
                fx.save |= f.save;
                return task;
            }
            Msg::Collapse => {
                self.menu = None;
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
            Msg::Moved(at) => self.moved(at),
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
            Msg::Resume if self.resume_shown() => {
                if let Some(r) = self.resume.take()
                    && let Some(e) = &self.engine
                {
                    self.position = r.at;
                    e.seek(r.at, true);
                    e.set_paused(false);
                }
            }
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
                if !matches!(self.failure, Some(Failure::Unplayable(_))) {
                    self.engine = None;
                    self.frames = None;
                    self.generation += 1;
                }
                return self.load(at, false, settings);
            }
            Msg::StagePress => {
                let now = Instant::now();
                let double = self
                    .last_press
                    .is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE_CLICK);
                match (double, self.menu.take()) {
                    // a double click is fullscreen, not two toggles: the first click's is undone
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
                        return self.set_fullscreen(!self.fullscreen);
                    }
                    // the click that closes a menu does only that
                    (false, Some(_)) => self.last_press = None,
                    // a single click plays or pauses (AC-UXF-5)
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
            }
            Msg::Viewport(size) => self.viewport = size,
            Msg::Modifiers(m) => self.modifiers = m,
            Msg::Wheel(delta) => {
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
                    // Shift+wheel seeks (Ctrl: 1 s a notch)
                    let step = match self.modifiers.control() || self.modifiers.command() {
                        true => SEEK_FINE,
                        false => SEEK,
                    };
                    self.seek_to(self.position + f64::from(notches) * step, true);
                } else if notches != 0.0 {
                    // the wheel is the volume (AC-UXF-5): a notch is one volume step
                    let now = i32::from(settings.player.volume());
                    let to = (now + notches as i32 * i32::from(VOLUME_STEP)).clamp(0, 100) as u8;
                    self.volume_note = Some(Instant::now());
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
            // (under the front lock: one copy of the rows, nothing else)
            let (w, h) = (f.width as usize, f.height as usize);
            buf.clear();
            buf.reserve(w * h * 4);
            for row in f.data.chunks(f.stride).take(h) {
                buf.extend_from_slice(&row[..w * 4]);
            }
            (f.width, f.height, buf)
        };
        let mut buf = buf;
        self.cpu_at = Some(now);
        self.cpu_stale = false;
        // rgb0: the fourth byte is undefined; opaque
        for px in buf.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
        self.cpu_frame = Some(Handle::from_rgba(width, height, buf.freeze()));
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
