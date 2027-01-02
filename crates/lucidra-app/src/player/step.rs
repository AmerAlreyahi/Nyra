// SPDX-License-Identifier: GPL-3.0-or-later
//! Remembering, `update`, `step` and the volume.

use super::*;

impl Player {
    /// Writes where the queue is into the settings (saved by the caller).
    /// The saved list is rebuilt only when the queue's list changed; a long queue keeps the
    /// `MAX_QUEUE` rows around the current one; a row whose path is not text is left out and
    /// the index still names the current track.
    pub fn remember(&mut self, p: &mut settings::Player) {
        let n = self.queue.len();
        if self.queue_dirty || self.saved_at.len() != n {
            self.queue_dirty = false;
            let max = settings::Player::MAX_QUEUE;
            let current = self.queue.current().unwrap_or(0);
            let start = match n > max {
                true => current.saturating_sub(max / 2).min(n - max),
                false => 0,
            };
            p.queue.clear();
            self.saved_at.clear();
            self.saved_at.resize(n, None);
            for (i, t) in self.queue.items().iter().enumerate().skip(start).take(max) {
                // (a CD's songs are not there without their disc)
                let stays = !lucidra_core::cd::is_cd(&t.path);
                if let Some(text) = t.path.to_str().filter(|_| stays) {
                    self.saved_at[i] = Some(p.queue.len() as u32);
                    p.queue.push(text.to_string());
                }
            }
        }
        p.queue_index = (self.queue.current())
            .and_then(|i| self.saved_at.get(i).copied().flatten())
            .map(|i| i as usize);
        p.queue_position = match self.ended {
            true => 0.0,
            false => self.position,
        };
        p.shuffle = self.queue.shuffle();
        p.repeat = self.queue.repeat();
    }

    pub fn update(&mut self, msg: Msg, p: &mut settings::Player) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        let task = self.step(msg, p, &mut fx);
        if fx.save {
            self.remember(p);
        }
        (task, fx)
    }

    pub(super) fn step(
        &mut self,
        msg: Msg,
        p: &mut settings::Player,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Msg::OpenFiles => return pick(false),
            Msg::OpenFolder => return pick(true),
            Msg::Open(paths, play) => {
                return Task::perform(
                    crate::jobs::blocking("lucidra-player-job", move || find_audio(&paths)),
                    move |found| Msg::Found(found.unwrap_or_default(), play),
                );
            }
            Msg::PlayList(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                self.queue.clear();
                self.list.reset();
                // (a row focused in the old list is not a row of this one)
                self.focus = None;
                return self.step(Msg::Found(paths, true), p, fx);
            }
            Msg::Dropped(path) => {
                // one OS event per file: the burst is gathered, then opened as one, in name
                // order (the first audio file in it plays)
                self.dropping.push(path);
                if self.dropping.len() == 1 {
                    // (one short wait per drop, not a timer: nothing runs when nothing drops)
                    return Task::perform(
                        crate::jobs::blocking("lucidra-player-job", || {
                            std::thread::sleep(DROP_BATCH)
                        }),
                        |_| Msg::DropDone,
                    );
                }
            }
            Msg::DropDone => {
                let paths = self.take_drops();
                return self.step(Msg::Open(paths, true), p, fx);
            }
            Msg::Found(paths, play) => {
                if paths.is_empty() {
                    return Task::none();
                }
                let added = self.queue.add(paths.iter().cloned().map(Track::new));
                self.queue_dirty = true;
                fx.save = true;
                fx.go_music = play;
                let tags = read_tags(paths, added.start);
                let start = match play {
                    true => {
                        self.queue.play(added.start);
                        self.play_index(added.start, 0.0, false, p)
                    }
                    false => {
                        self.relink();
                        Task::none()
                    }
                };
                return Task::batch([tags, start]);
            }
            Msg::Tagged(batch) => {
                for (i, path, t) in batch {
                    // (the row it was read for; if the queue changed meanwhile, the row with
                    // that path)
                    let at = match self.queue.get(i) {
                        Some(track) if track.path == path => Some(i),
                        _ => (0..self.queue.len())
                            .find(|&j| self.queue.get(j).is_some_and(|t| t.path == path)),
                    };
                    // (Recently played shows the tags once they are read)
                    if let Some(r) = p.recent.iter_mut().find(|r| Path::new(&r.path) == path) {
                        let mut track = Track::new(path.clone());
                        track.tagged(t.clone());
                        if let Some(new) = played(&track, r.at)
                            && *r != new
                        {
                            *r = new;
                            fx.save = true;
                        }
                    }
                    if let Some(track) = at.and_then(|j| self.queue.get_mut(j)) {
                        track.tagged(t);
                    }
                }
                if !self.loaded && self.duration.is_none() {
                    self.duration = self.current().and_then(Track::seconds);
                }
                return self.ask_art();
            }
            Msg::Wave(path, peaks) => {
                let cancelled = !self.wave_jobs.iter().any(|(p, _)| *p == path);
                self.wave_jobs.retain(|(p, _)| *p != path);
                match peaks {
                    Some(peaks) => {
                        self.waves.retain(|(p, _)| *p != path);
                        self.waves.insert(0, (path, peaks));
                        self.waves.truncate(WAVE_CACHE);
                    }
                    None if !cancelled => self.wave_none.push(path),
                    None => {}
                }
            }
            Msg::Cover(key, images) => {
                self.art_asked.retain(|k| *k != key);
                if images.is_none() && !self.art_failed.contains(&key) {
                    self.art_failed.push(key.clone());
                }
                if let Some((row, stage)) = images {
                    if self
                        .current()
                        .and_then(|t| t.art_key().map(String::from))
                        .as_deref()
                        == Some(&key)
                    {
                        self.stage_art = Some((key.clone(), stage));
                    }
                    self.art.retain(|(k, _)| *k != key);
                    self.art_at.insert(key.clone(), std::time::Instant::now());
                    self.art.insert(0, (key, row));
                    self.trim_art(&p.recent);
                }
            }
            Msg::Started(Ok(Engine(engine))) => {
                self.starting = false;
                engine.want_position(self.wanted);
                self.engine = Some(engine);
                if let Some(go) = self.pending.take() {
                    return self.play_index(go.index, go.start, go.paused, p);
                }
            }
            Msg::Started(Err(e)) => {
                self.starting = false;
                self.pending = None;
                self.failure = Some(match e {
                    mpv::Error::Missing(_) | mpv::Error::TooOld(_) => {
                        Failure::Missing(e.to_string())
                    }
                    mpv::Error::Init(why) => Failure::Start(why),
                });
                fx.go_music = true;
            }
            Msg::Engine(e) => return self.engine_event(e, p, fx),
            Msg::Press(press) => return self.press(press, p, fx),
            Msg::Seek(to) => self.seek(f64::from(to)),
            Msg::Hover(at) => self.hover = at,
            Msg::Key(k) => return self.key(k, p, fx),
            Msg::Clear => {
                self.list.reset();
                self.queue.clear();
                self.queue_dirty = true;
                self.focus = None;
                self.stop_engine();
                self.position = 0.0;
                self.duration = None;
                self.ended = false;
                self.failure = None;
                self.stage_art = None;
                fx.save = true;
            }
            Msg::Details => self.details ^= true,
            Msg::Retry => {
                self.failure = None;
                self.details = false;
                for i in 0..self.queue.len() {
                    if let Some(t) = self.queue.get_mut(i) {
                        t.failed = false;
                    }
                }
                return self.play_pause(p, fx);
            }
            Msg::Gapless(on) => {
                p.gapless = on;
                self.apply(p);
                fx.save = true;
            }
            Msg::ReplayGain(rg) => {
                p.replaygain = rg;
                self.apply(p);
                fx.save = true;
            }
            Msg::Volume(v) => {
                p.volume = v.min(100);
                if let Some(e) = &self.engine {
                    e.set_volume(p.volume);
                }
                fx.save = true;
            }
            Msg::Skip(s) => {
                p.skip_seconds = s;
                fx.save = true;
            }
        }
        Task::none()
    }

    /// The volume and mute changed elsewhere (the video Player shares them, AC-VIDEO-5).
    pub fn sync_volume(&self, p: &settings::Player) {
        if let Some(e) = &self.engine {
            e.set_volume(p.volume());
            e.set_muted(p.muted);
        }
    }

    pub(super) fn apply(&self, p: &settings::Player) {
        if let Some(e) = &self.engine {
            e.apply(&options(p));
        }
    }
}
