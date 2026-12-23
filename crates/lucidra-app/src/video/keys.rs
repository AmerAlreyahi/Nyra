// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's keys, the chrome's beat and small state helpers.

use super::*;

impl Video {
    pub(super) fn key(&mut self, key: Key, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
        // the volume keys say what they did, as the wheel does (in the expanded Player)
        if matches!(key, Key::VolumeUp | Key::VolumeDown | Key::Mute) && self.covers() {
            self.volume_note = Some(Instant::now());
        }
        let msg = match key {
            Key::PlayPause => Msg::PlayPause,
            Key::Seek { forward, fine } => {
                let by = if fine { SEEK_FINE } else { SEEK };
                self.seek_by(if forward { by } else { -by });
                return Task::none();
            }
            Key::Jump { forward } => {
                self.seek_by(if forward { SEEK_LONG } else { -SEEK_LONG });
                return Task::none();
            }
            Key::Start => {
                self.seek_to(0.0, true);
                return Task::none();
            }
            Key::End => {
                if let Some(d) = self.duration {
                    self.seek_to(d, true);
                }
                return Task::none();
            }
            Key::Frame { forward } => {
                if self.playable()
                    && let Some(e) = &self.engine
                {
                    self.resume = None;
                    if !forward {
                        self.ended = false;
                    }
                    e.frame_step(forward);
                }
                return Task::none();
            }
            Key::Slower => Msg::Speed(round_speed(self.speed - SPEED_STEP)),
            Key::Faster => Msg::Speed(round_speed(self.speed + SPEED_STEP)),
            Key::NormalSpeed => Msg::Speed(1.0),
            Key::VolumeUp => Msg::Volume(settings.player.volume().saturating_add(VOLUME_STEP)),
            Key::VolumeDown => Msg::Volume(settings.player.volume().saturating_sub(VOLUME_STEP)),
            Key::Mute => Msg::Mute,
            Key::SubtitleMenu => {
                self.show_chrome();
                Msg::Menu(Menu::Subtitles)
            }
            Key::AudioMenu => {
                self.show_chrome();
                Msg::Menu(Menu::Audio)
            }
            Key::NextSubtitle => Msg::Subtitle(self.next_subtitle()),
            Key::Fullscreen => Msg::Fullscreen,
            Key::Hide => Msg::Hide,
            Key::AbLoop => Msg::AbLoop(abloop::Action::CycleAb),
            Key::LoopFile => Msg::AbLoop(abloop::Action::ToggleLoop),
            Key::Step { forward } => Msg::Step(forward),
            Key::Zoom(z) => {
                self.zoom_key(z);
                return Task::none();
            }
            Key::Size(size) => Msg::Size(size),
            Key::Enter => match self.resume_shown() {
                true => Msg::Resume,
                false => return Task::none(),
            },
        };
        self.step(msg, settings, fx)
    }

    /// V: the subtitle after the selected one, Off after the last (AC-VIDEO-7).
    pub fn next_subtitle(&self) -> Option<i64> {
        let subs: Vec<&Track> = self.tracks_of(TrackKind::Subtitle).collect();
        match subs.iter().position(|t| t.selected) {
            None => subs.first().map(|t| t.id),
            Some(i) => subs.get(i + 1).map(|t| t.id),
        }
    }

    /// Something held the chrome and let go (a menu, the panel, a context menu closed): its
    /// idle clock starts again (AC-UXF-1).
    pub fn touch(&mut self) {
        self.last_move = Instant::now();
    }

    pub(super) fn show_chrome(&mut self) {
        self.chrome = true;
        self.away = false;
        self.last_move = Instant::now();
    }

    pub(super) fn moved(&mut self, at: Point) {
        if !lucidra_kit::motion::woke(&mut self.last_at, at) {
            return;
        }
        // (hidden on purpose: only the mouse near the controls brings them back)
        match self.away && !self.by_hand.moved(at, self.viewport) {
            true => self.last_move = Instant::now(),
            false => self.show_chrome(),
        }
    }

    /// The controls away on purpose, or back.
    pub(super) fn toggle_chrome(&mut self) {
        match self.chrome {
            true => {
                self.away = true;
                self.chrome = false;
                self.hover = None;
                self.menu = None;
                self.by_hand.hid();
                // (they go from under the pointer: no `on_exit` comes)
                self.over.clear();
            }
            false => self.show_chrome(),
        }
    }

    /// Opens `entry` (the previous or next film, or a row of Up next): the one in the Player
    /// leaves its place in the resume list, the list stays, the card or the expanded Player
    /// stays as it was (AC-NV-1, AC-NV-3: an earlier film shows the resume card as ever).
    pub(super) fn step_to(
        &mut self,
        entry: Option<playlist::Entry>,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        let Some(entry) = entry else {
            return Task::none();
        };
        let mini = self.mini;
        let (task, f) = self.open(entry.path, settings);
        fx.save |= f.save;
        self.mini = mini;
        self.show_chrome();
        task
    }

    pub(super) fn beat(&mut self, now: Instant) {
        if self
            .volume_note
            .is_some_and(|at| now.saturating_duration_since(at) >= VOLUME_NOTE_FOR)
        {
            self.volume_note = None;
        }
        self.by_hand.beat(now, self.last_move);
        if self.may_hide() && now.saturating_duration_since(self.last_move) >= IDLE {
            self.chrome = false;
            self.hover = None;
        }
        // the Up next card is gone when the film is played on again (the step opens the next
        // film when its 5 s are up)
        if self.next_card.is_some() && !self.ended {
            self.next_card = None;
        }
        if let Some(Resume {
            since: Some(since), ..
        }) = self.resume
            && now.saturating_duration_since(since) >= RESUME_AFTER
        {
            self.resume_now();
        }
    }

    /// The resume card's countdown, 0 → 1 (the line's drawn share).
    pub fn resume_progress(&self, now: Instant) -> f32 {
        match self.resume.and_then(|r| r.since) {
            Some(since) => (now.saturating_duration_since(since).as_secs_f32()
                / RESUME_AFTER.as_secs_f32())
            .clamp(0.0, 1.0),
            None => 0.0,
        }
    }

    /// Settings › Player › Hardware decoding changed (applies at once, AC-VIDEO-12).
    pub fn set_hwdec(&self, on: bool) {
        if let Some(e) = &self.engine {
            e.set_hwdec(on);
        }
    }

    /// Settings › Player › Keep the screen awake changed: the hold follows at once (AC-SET2-6).
    pub fn set_keep_awake(&mut self, on: bool) {
        self.keep_awake = on;
        self.sync();
    }

    /// The tracks' menu labels again (the tracks changed, or the language did).
    pub fn relabel(&mut self) {
        let s = crate::i18n::s();
        self.labels = self.tracks.iter().map(|t| label(t, s)).collect();
    }

    /// The idle clock, for tests.
    #[cfg(test)]
    pub(super) fn idle_since(&mut self, t: Instant) {
        self.last_move = t;
    }
}
