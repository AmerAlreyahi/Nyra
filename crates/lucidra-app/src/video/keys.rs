// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player's keys, the chrome's beat and small state helpers.

use super::*;
use crate::view::video::speed_label;

impl Video {
    pub(super) fn key(&mut self, key: Key, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
        if self.menu_key(key) {
            self.show_chrome();
            return Task::none();
        }
        // the volume keys say what they did, as the wheel does (in the expanded Player)
        if matches!(key, Key::VolumeUp | Key::VolumeDown | Key::Mute) && self.covers() {
            self.volume_note = Some(Instant::now());
            self.said = None;
        }
        let task = self.key_step(key, settings, fx);
        if let Some(words) = self.answer(key, settings) {
            self.say(words);
        }
        task
    }

    /// A short line over the film (one place, one at a time: it takes the volume's).
    pub(crate) fn say(&mut self, words: String) {
        if self.covers() {
            self.said = Some(words);
            self.volume_note = Some(Instant::now());
        }
    }

    /// What `key` just did, in a few words: a key pressed with the controls away is never a guess
    /// (owner's approved design, 2026-12-23). `None`: the film or the volume says it.
    fn answer(&self, key: Key, settings: &Settings) -> Option<String> {
        if !self.playable() {
            return None;
        }
        let s = crate::i18n::s();
        let at = || {
            lucidra_kit::scrubber::timecode(
                self.position as f32,
                self.duration.unwrap_or(self.position) as f32,
            )
        };
        let jump = |forward: bool, by: f64| {
            let sign = if forward { '+' } else { '\u{2212}' };
            // (left to right in every language: a signed number and a clock)
            Some(format!("\u{2066}{sign}{by} s · {}\u{2069}", at()))
        };
        let on = |name: &str, on: bool| format!("{name}: {}", if on { s.on } else { s.off });
        match key {
            Key::Seek { forward, fine } => jump(forward, if fine { SEEK_FINE } else { SEEK }),
            Key::Jump { forward } => jump(forward, SEEK_LONG),
            Key::Start | Key::End => Some(at()),
            Key::Slower | Key::Faster | Key::NormalSpeed => Some(speed_label(self.speed)),
            Key::NextSubtitle => Some(self.subtitle_words(self.next_subtitle())),
            Key::LoopFile => Some(on(s.p_loop_video, self.abloop.loop_file)),
            Key::AbLoop => Some(match (self.abloop.has_ab(), self.abloop.active()) {
                (true, true) => "A–B".to_string(),
                (true, false) => "A…".to_string(),
                _ => on(s.p_ab_loop, false),
            }),
            Key::Captions => {
                let name = match self.subtitles_on() {
                    true => None,
                    false => self.preferred_subtitle(settings),
                };
                Some(self.subtitle_words(name))
            }
            Key::Chapter { .. } => Some(match self.chapter_at(self.position as f32) {
                Some(title) => format!("{title} · {}", at()),
                None => at(),
            }),
            Key::Tenth(_) => Some(at()),
            Key::OnTop => Some(on(s.p_on_top, self.on_top)),
            // (left to right in every language, as a signed number)
            Key::Turn { .. } => Some(format!(
                "{}: \u{2066}{}°\u{2069}",
                s.p_turn,
                u32::from(self.turn) * 90
            )),
            _ => None,
        }
    }

    /// "Subtitles: English", or Off.
    fn subtitle_words(&self, id: Option<i64>) -> String {
        let s = crate::i18n::s();
        let name = id.and_then(|id| {
            let sub = |t: &Track| t.kind == TrackKind::Subtitle && t.id == id;
            let i = self.tracks.iter().position(sub)?;
            self.labels.get(i).map(String::as_str)
        });
        format!("{}: {}", s.p_subtitles, name.unwrap_or(s.off))
    }

    /// To the next chapter, or to this one's start (just after it: to the one before). A film
    /// without chapters goes a minute.
    fn seek_chapter(&mut self, forward: bool) {
        let now = self.position_now();
        if self.chapters.len() < 2 {
            return self.seek_by(if forward { MINUTE } else { -MINUTE });
        }
        let mut starts = self.chapters.iter().map(|c| f64::from(c.0));
        let to = match forward {
            true => starts.find(|t| *t > now + 0.5),
            false => Some(
                starts
                    .take_while(|t| *t < now - CHAPTER_START)
                    .last()
                    .unwrap_or(0.0),
            ),
        };
        if let Some(to) = to {
            self.seek_to(to, true);
        }
    }

    fn key_step(&mut self, key: Key, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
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
            Key::VolumeUp => Msg::Volume(tune::louder(
                self.volume(&settings.player).0,
                i32::from(VOLUME_STEP),
            )),
            Key::VolumeDown => Msg::Volume(tune::louder(
                self.volume(&settings.player).0,
                -i32::from(VOLUME_STEP),
            )),
            Key::Mute => Msg::Mute,
            Key::Captions => Msg::Subtitle(match self.subtitles_on() {
                true => None,
                false => self.preferred_subtitle(settings),
            }),
            Key::Chapter { forward } => {
                self.seek_chapter(forward);
                return Task::none();
            }
            Key::Tenth(n) => {
                if let Some(d) = self.duration {
                    self.seek_to(d * f64::from(n) / 10.0, true);
                }
                return Task::none();
            }
            Key::Mini if self.cutting() => Msg::Cut(Cut::Here(cut::End::Start)),
            Key::CutEnd if self.cutting() => Msg::Cut(Cut::Here(cut::End::Stop)),
            Key::CutEnd => return Task::none(),
            Key::DiscMenu => Msg::Disc(disc::Act::Menu),
            Key::Cut => Msg::Cut(Cut::Toggle),
            // (these belong to the controls the cutting bar stands in for)
            Key::AudioMenu | Key::GoTo if self.cutting() => return Task::none(),
            Key::Mini => Msg::Collapse,
            Key::AudioMenu => {
                self.show_chrome();
                Msg::Menu(Menu::Audio)
            }
            Key::NextSubtitle => Msg::Subtitle(self.next_subtitle()),
            Key::Fullscreen => Msg::Fullscreen,
            Key::Hide => Msg::Hide,
            Key::AbLoop => Msg::AbLoop(abloop::Action::CycleAb),
            Key::LoopFile => Msg::AbLoop(abloop::Action::ToggleLoop),
            Key::SavePicture => Msg::Tune(Tune::SavePicture),
            Key::GoTo => Msg::GoTo(GoTo::Open),
            Key::Record => Msg::Rec(Rec::Toggle),
            Key::Bookmark => Msg::Marks(Marks::Here),
            Key::OnTop => Msg::OnTop,
            Key::Turn { clockwise } => Msg::Tune(Tune::Turn(clockwise)),
            Key::Step { forward } => Msg::Step(forward),
            // (the app's: `State::video_msg` takes it before it comes here)
            Key::Trash => return Task::none(),
            Key::Zoom(z) => {
                self.zoom_key(z);
                return Task::none();
            }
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
        // (hidden on purpose: the click's own shake does not bring them back, a real move does)
        match self.away && !self.by_hand.moved(at) {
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
                self.by_hand.hid(self.last_at);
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
            self.said = None;
        }
        if self.may_hide() && now.saturating_duration_since(self.last_move) >= IDLE {
            self.chrome = false;
            self.hover = None;
        }
        self.saved_beat(now);
        self.marks_beat(now);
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
