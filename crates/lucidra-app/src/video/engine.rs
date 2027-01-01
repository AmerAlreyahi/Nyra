// SPDX-License-Identifier: GPL-3.0-or-later
//! Engine events, preferences, play / pause and seeking.

use super::*;
use lucidra_core::track_lang;

impl Video {
    pub(super) fn engine_event(
        &mut self,
        e: VideoEvent,
        settings: &mut Settings,
        fx: &mut Effects,
    ) {
        match e {
            VideoEvent::Loaded { path, duration } => {
                if self.path.as_deref() != Some(path.as_path()) {
                    return;
                }
                self.loaded = true;
                self.ended = false;
                self.still_since = Some(Instant::now());
                self.waiting = None;
                self.stalled = None;
                self.duration = duration.or(self.duration);
                // a saved place past the watched mark: no card, from the start
                if let (Some(r), Some(d)) = (self.resume, self.duration)
                    && r.at >= d * WATCHED
                {
                    self.resume = None;
                    settings.video.remember(&key(&path), None);
                    fx.save = true;
                    if let Some(e) = &self.engine {
                        e.set_paused(false);
                    }
                }
                if let Some(r) = &mut self.resume {
                    r.since = Some(Instant::now());
                }
                for sub in std::mem::take(&mut self.queued_subtitles) {
                    self.add_subtitle(&sub);
                }
                self.no_picture();
            }
            VideoEvent::Duration(d) => self.duration = Some(d),
            VideoEvent::Chapters(list) => {
                self.chapters = (list.into_iter())
                    .map(|(at, title)| (at as f32, title))
                    .collect();
                // (a page's chapters are beside its video, not in it)
                if self.chapters.is_empty()
                    && let Some(p) = &self.path
                {
                    self.chapters = page::chapters(p);
                }
            }
            VideoEvent::Waiting(on) => {
                // (a disc's menu stands still)
                let on = on && !self.disc.in_menu;
                self.waiting = on.then(|| self.waiting.unwrap_or_else(Instant::now));
            }
            VideoEvent::Position(t) => {
                // (a playing film whose place is the same a second later is not getting its data)
                let stuck = self.playing()
                    && !self.disc.in_menu
                    && !self.scrubbing
                    && (t - self.position).abs() < 0.01
                    && (self.position_at)
                        .is_some_and(|at| at.elapsed() >= lucidra_kit::motion::STUCK_AFTER);
                self.stalled = stuck.then(|| self.stalled.unwrap_or_else(Instant::now));
                if t > 0.0 {
                    self.still_since = None;
                }
                if !self.scrubbing {
                    self.place(t);
                }
            }
            VideoEvent::Paused(p) => {
                // (the pause is not film time: the report held is true again from now)
                if self.paused && !p {
                    self.place(self.position);
                }
                self.paused = p;
                if !p {
                    self.ended = false;
                    self.next_card = None;
                }
                if p && self.cpu_stale {
                    self.cpu_frame(true);
                }
            }
            VideoEvent::Speed(s) => self.speed = s,
            VideoEvent::Devices(list) => self.outputs = list,
            // (`step` takes it: it starts a job)
            VideoEvent::PictureSaved(_) | VideoEvent::Recorded(_) => {}
            VideoEvent::Live => self.rec.live = true,
            e @ (VideoEvent::Disc { .. } | VideoEvent::DiscMenu(_) | VideoEvent::DiscTitle(_)) => {
                self.disc_event(e);
            }
            VideoEvent::Tracks(t) => {
                self.tracks = t;
                self.relabel();
                self.no_picture();
                self.apply_prefs(settings);
            }
            VideoEvent::Ended => {
                self.record_ends();
                // With file loop on, playback wraps and the end state / card never shows (AC-AB-3).
                if self.abloop.loop_file {
                    return;
                }
                if self.nothing_came() {
                    return self.fail(NOTHING_CAME);
                }
                self.ended = true;
                fx.seen.clone_from(&self.path);
                self.position = self.duration.unwrap_or(self.position);
                self.show_chrome();
                // the next film of the folder follows after the card's 5 s (AC-NV-2)
                // (never from a file to a link by itself: that is the user's to open, AC-PF-9)
                // (nor while a part of this film is being chosen)
                let next = !self.cutting()
                    && (self.list.next())
                        .is_some_and(|n| self.online() || !lucidra_core::film::is_link(&n.path));
                self.next_card = (settings.player.autoplay_next && next).then(Instant::now);
                if self.cpu_stale {
                    self.cpu_frame(true);
                }
            }
            VideoEvent::Failed { path, message } => {
                page::forget(&path);
                if self.path.as_deref() == Some(path.as_path()) {
                    self.record_ends();
                    self.loaded = false;
                    self.failure = Some(self.why_not(message));
                    self.resume = None;
                    self.menu = None;
                    self.show_chrome();
                    abloop::reset(&mut self.abloop, self.engine.as_ref());
                }
            }
            // (a new frame: iced draws after this message; the surface uploads it — or, on the
            // CPU renderer, which has no shader, it becomes an image here)
            VideoEvent::Frame => {
                if crate::view::surface::cpu_renderer() {
                    self.cpu_frame(false);
                }
            }
        }
    }

    /// A file with no video track (audio only) shows the error card, never a black stage
    /// (breaker 10): its tracks are known once it loaded.
    pub(super) fn no_picture(&mut self) {
        // (a radio is a link with sound alone)
        let audio_only = self.loaded
            && !self.online()
            && self.disc.disc.is_none()
            && self.failure.is_none()
            && !self.tracks.is_empty()
            && !self.tracks.iter().any(|t| t.kind == TrackKind::Video);
        if audio_only {
            self.fail(NO_PICTURE);
        }
    }

    /// It plays: something of it came.
    pub fn has_begun(&self) -> bool {
        self.loaded && self.still_since.is_none()
    }

    /// The film is over though its place never moved, and far sooner than it lasts (places are not told while nobody
    /// sees them: then it takes its time).
    fn nothing_came(&self) -> bool {
        let lasts = self.duration.filter(|d| *d >= 2.0);
        let took = self
            .still_since
            .map(|at| at.elapsed().as_secs_f64() * self.speed.max(1.0));
        lasts
            .zip(took)
            .is_some_and(|(lasts, took)| took < lasts / 2.0)
    }

    /// The error card, and no black stage behind it.
    fn fail(&mut self, why: &str) {
        self.failure = Some(Failure::Unplayable(why.into()));
        self.loaded = false;
        self.resume = None;
        self.menu = None;
        self.show_chrome();
        abloop::reset(&mut self.abloop, self.engine.as_ref());
        if let Some(e) = &self.engine {
            e.stop();
        }
    }

    /// The language code of the track `id` of `kind` (empty when it has none).
    pub(super) fn lang_of(&self, kind: TrackKind, id: Option<i64>) -> String {
        id.and_then(|id| self.tracks_of(kind).find(|t| t.id == id))
            .and_then(|t| t.lang.clone())
            .unwrap_or_default()
    }

    /// The remembered subtitle / audio language and speed meet a new film, once, when its
    /// tracks are known (AC-UXF-5). The engine is told directly: nothing is saved again.
    pub(super) fn apply_prefs(&mut self, settings: &Settings) {
        let Some(e) = self.engine.clone() else {
            return;
        };
        if self.prefs_done {
            return;
        }
        // (the speed is not a track's: a film with no audio or subtitles takes it at once; the
        // tracks come with their own event, so only a track-less film is done here)
        if self.tracks.is_empty() {
            return self.apply_speed(&e, settings);
        }
        if !self
            .tracks
            .iter()
            .any(|t| matches!(t.kind, TrackKind::Audio | TrackKind::Subtitle))
        {
            self.prefs_done = true;
            return self.apply_speed(&e, settings);
        }
        self.prefs_done = true;
        let p = &settings.video;
        // subtitles: off when they were off, else the preferred language (or the first track)
        let subs: Vec<&Track> = self.tracks_of(TrackKind::Subtitle).collect();
        let want = p
            .subtitles
            .then(|| self.preferred_subtitle(settings))
            .flatten();
        let shown = subs.iter().find(|t| t.selected).map(|t| t.id);
        if want != shown && !(want.is_none() && subs.is_empty()) {
            e.set_subtitle(want);
        }
        // audio: the preferred language when the film has it
        if !p.audio_lang.is_empty()
            && let Some(t) = self.tracks_of(TrackKind::Audio).find(|t| {
                (t.lang.as_deref()).is_some_and(|l| track_lang::matches(&p.audio_lang, l))
            })
            && !t.selected
        {
            e.set_audio(Some(t.id));
        }
        self.apply_speed(&e, settings);
    }

    /// The subtitle to show when they are on: the preferred language's (Automatic, stored as "":
    /// the app's own), else the first.
    pub(super) fn preferred_subtitle(&self, settings: &Settings) -> Option<i64> {
        let want = match settings.video.sub_lang.as_str() {
            "" => crate::i18n::current().code(),
            lang => lang,
        };
        let fits = |t: &&Track| (t.lang.as_deref()).is_some_and(|l| track_lang::matches(want, l));
        let subs = || self.tracks_of(TrackKind::Subtitle);
        subs().find(fits).or_else(|| subs().next()).map(|t| t.id)
    }

    pub(super) fn apply_speed(&mut self, e: &Arc<dyn VideoEngine>, settings: &Settings) {
        let p = &settings.video;
        if (p.speed - self.speed).abs() > f64::EPSILON {
            self.speed = p.speed;
            e.set_speed(p.speed);
        }
    }

    pub(super) fn play_pause(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        if !self.playable() {
            return;
        }
        // on the resume card, play in any form is Resume: only Start over starts at 0
        if self.resume.is_some() {
            return self.resume_now();
        }
        if self.ended {
            // Replay
            let e = e.clone();
            self.ended = false;
            self.place(0.0);
            e.seek(0.0, true);
            e.set_paused(false);
        } else {
            e.set_paused(!self.paused);
        }
    }

    /// The resume card's Resume (Enter, Esc, play, its countdown): from the saved place.
    pub(super) fn resume_now(&mut self) {
        if let Some(r) = self.resume.take()
            && let Some(e) = self.engine.clone()
        {
            self.place(r.at);
            e.seek(r.at, true);
            e.set_paused(false);
        }
    }

    /// The position, true as of now.
    pub(super) fn place(&mut self, at: f64) {
        self.position = at;
        self.position_at = Some(Instant::now());
    }

    /// Where the film is now: mpv reports about once a second while playing, so the last
    /// report plus the time since at the film's speed (in tenths of a second).
    // ponytail: never more than one report's gap, so a buffering film is at most 1 s of wall
    // time ahead; observe mpv's cache state if that shows.
    pub fn position_now(&self) -> f64 {
        let since = match self.position_at {
            Some(at) if self.playing() => (at.elapsed().as_millis() / 100).min(10) as f64 / 10.0,
            _ => 0.0,
        };
        let now = self.position + since * self.speed;
        self.duration.map_or(now, |d| now.min(d))
    }

    /// An exact seek from where the film is now (keys, Shift+wheel).
    pub(super) fn seek_by(&mut self, by: f64) {
        self.seek_to(self.position_now() + by, true);
    }

    pub(super) fn seek_to(&mut self, to: f64, exact: bool) {
        if !self.playable() {
            return;
        }
        let to = match self.duration {
            // (a live link's end is where it is now, and mpv does not go there)
            Some(d) if self.rec.live => to.clamp(0.0, (d - LIVE_EDGE).max(0.0)),
            Some(d) => to.clamp(0.0, d),
            None => to.max(0.0),
        };
        self.place(to);
        // a seek back from the end: no longer ended (Space plays on from there, not from 0)
        if self.duration.is_none_or(|d| to < d) {
            self.ended = false;
        }
        if let Some(e) = &self.engine {
            e.seek(to, exact);
        }
    }
}
