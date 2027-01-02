// SPDX-License-Identifier: GPL-3.0-or-later
//! Playing a track: the engine, seeking, finishing, engine events.

use super::*;

impl Player {
    /// `queue.set_current`, the keyboard's row staying on the same song: with shuffle on the rows
    /// start at the playing song, so every step moves them up.
    fn set_current(&mut self, i: usize) -> bool {
        let song = self.focus.and_then(|f| self.queue.item_at_row(f));
        let ok = self.queue.set_current(i);
        if let Some(song) = song {
            self.focus = self.queue.row_of(song);
        }
        ok
    }

    /// Plays row `i` from `start` (paused or not); makes the engine first when there is none.
    pub(super) fn play_index(
        &mut self,
        i: usize,
        start: f64,
        paused: bool,
        p: &settings::Player,
    ) -> Task<Msg> {
        // (the play order is kept: a row the user picks was `queue.play`ed by the caller)
        if !self.set_current(i) {
            return Task::none();
        }
        self.ended = false;
        self.position = start;
        self.loaded = false;
        self.paused = paused;
        self.duration = self.current().and_then(Track::seconds);
        let key = self.current().and_then(|t| t.art_key().map(String::from));
        if self.stage_art.as_ref().map(|(k, _)| k) != key.as_ref() {
            self.stage_art = None;
        }
        let art = self.ask_art();
        let Some(engine) = self.engine.clone() else {
            self.pending = Some(Pending {
                index: i,
                start,
                paused,
            });
            return Task::batch([art, self.start_engine(p)]);
        };
        if let Some(t) = self.current() {
            engine.load(&t.path, start, paused);
        }
        self.relink();
        art
    }

    /// Makes the engine on a worker thread (the first play, or after an idle shutdown).
    pub(super) fn start_engine(&mut self, p: &settings::Player) -> Task<Msg> {
        if self.starting {
            return Task::none();
        }
        self.starting = true;
        self.generation += 1;
        let (to, from) = mpsc::unbounded();
        EVENTS.install(self.generation, from);
        let options = options(p);
        Task::perform(
            crate::jobs::blocking("lucidra-player-job", move || {
                mpv::Mpv::new(&options, move |e| {
                    let _ = to.unbounded_send(e);
                })
                .map(|m| Engine(Arc::new(m) as Arc<dyn PlaybackEngine>))
            }),
            |made| {
                Msg::Started(made.unwrap_or_else(|| {
                    Err(mpv::Error::Init("the engine's thread did not start".into()))
                }))
            },
        )
    }

    /// The next track for gapless (mpv's playlist of two), after any change.
    pub(super) fn relink(&self) {
        if let Some(e) = &self.engine
            && self.queue.current().is_some()
        {
            let next = (self.next_playable(Advance::Auto))
                .and_then(|n| self.queue.get(n))
                .map(|t| t.path.as_path());
            e.set_next(next);
        }
    }

    pub(super) fn seek(&mut self, to: f64) {
        let to = match self.duration {
            Some(d) => to.clamp(0.0, d),
            None => to.max(0.0),
        };
        self.position = to;
        self.ended = false;
        match (&self.engine, self.loaded) {
            (Some(e), true) => e.seek(to),
            // not loaded yet: it starts there
            _ => {
                if let Some(go) = &mut self.pending {
                    go.start = to;
                }
            }
        }
    }

    /// The next row that can play (failed rows skipped; repeat all wraps once around).
    pub(super) fn next_playable(&self, why: Advance) -> Option<usize> {
        self.queue.peek_next_matching(why, |t| !t.failed)
    }

    /// The end of the queue: stopped on the last track, its progress full. `stop`: the user
    /// asked (Next at the end); after mpv's own end there is nothing to stop — a `stop` then
    /// could cut the audio still in the output's buffer.
    pub(super) fn finish(&mut self, stop: bool) {
        self.ended = true;
        self.paused = true;
        self.loaded = false;
        if let Some(d) = self.duration {
            self.position = d;
        }
        if stop && let Some(e) = &self.engine {
            e.stop();
        }
    }

    pub(super) fn stop_engine(&mut self) {
        self.loaded = false;
        self.paused = true;
        self.pending = None;
        if let Some(e) = &self.engine {
            e.stop();
        }
    }

    pub(super) fn engine_event(
        &mut self,
        e: Event,
        p: &mut settings::Player,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match e {
            Event::Started { path, duration } => {
                if self.current().is_some_and(|t| t.path == path) {
                    self.loaded = true;
                    self.starts += 1;
                    self.ended = false;
                    if duration.is_some() {
                        self.duration = duration;
                    }
                    // (loaded paused, as a restored queue is: played once it plays)
                    if !self.paused {
                        self.note_played(p, fx);
                    }
                }
            }
            Event::Advanced { path, duration } => {
                let i = match self.next_playable(Advance::Auto) {
                    Some(i) if self.queue.get(i).is_some_and(|t| t.path == path) => Some(i),
                    _ => (0..self.queue.len())
                        .find(|&i| self.queue.get(i).is_some_and(|t| t.path == path)),
                };
                if let Some(i) = i {
                    self.set_current(i);
                }
                self.loaded = true;
                self.starts += 1;
                self.position = 0.0;
                self.duration = duration.or_else(|| self.current().and_then(Track::seconds));
                self.relink();
                fx.save = true;
                self.note_played(p, fx);
                return self.ask_art();
            }
            Event::Duration(d) => self.duration = Some(d),
            Event::Position(t) if t.is_finite() => self.position = t.max(0.0),
            Event::Position(_) => {}
            Event::Paused(paused) => {
                if self.loaded && paused != self.paused {
                    self.paused = paused;
                    fx.save = true;
                    // (a song loaded paused that now plays; a resume of the song on top of
                    // Recently played changes nothing there)
                    let on_top = p.recent.first().map(|r| Path::new(&r.path));
                    if !paused && self.current().map(|t| t.path.as_path()) != on_top {
                        self.note_played(p, fx);
                    }
                }
            }
            Event::Ended => {
                self.finish(false);
                fx.save = true;
            }
            Event::Failed { path, message } => {
                // (a server that is not there: none of its songs is tried one by one)
                let source = lucidra_core::remote::source_of(&path)
                    .filter(|_| message.starts_with(crate::servers::DOWN));
                // (nor of a CD that is out, or whose second song in a row can't be read: a drive tries each for long)
                let disc = self.lost_disc(&path, &message);
                let gone = |p: &Path| {
                    p == path
                        || source.is_some() && lucidra_core::remote::source_of(p) == source
                        || disc.is_some() && lucidra_core::cd::parse(p).map(|(id, _)| id) == disc
                };
                for i in 0..self.queue.len() {
                    if let Some(t) = self.queue.get_mut(i)
                        && gone(&t.path)
                    {
                        t.failed = true;
                    }
                }
                if !self.current().is_some_and(|t| t.path == path) {
                    self.relink();
                    return Task::none();
                }
                // skip to the next playable one; none: the error card
                if let Some(i) = self.next_playable(Advance::User) {
                    return self.play_index(i, 0.0, false, p);
                }
                self.stop_engine();
                self.failure = Some(match source {
                    _ if lucidra_core::cd::is_cd(&path) => Failure::Disc {
                        gone: message.starts_with(crate::cds::GONE),
                    },
                    Some(_) => Failure::Server(message),
                    None => Failure::Unplayable(message),
                });
                // (a disc's card stands over any page)
                fx.go_music = !matches!(self.failure, Some(Failure::Disc { .. }));
            }
            // (a resume that raced the idle timeout: keep the engine)
            Event::IdleTimeout if self.playing() || self.pending.is_some() => {}
            Event::IdleTimeout => {
                // drop mpv (its reaper thread closes it); the next play makes a new one
                self.engine = None;
                self.loaded = false;
                self.paused = true;
                fx.save = true;
            }
        }
        Task::none()
    }

    /// The CD whose songs are all lost with the one at `path`, which failed with `why`.
    fn lost_disc<'a>(&self, path: &'a Path, why: &str) -> Option<&'a str> {
        let (id, n) = lucidra_core::cd::parse(path)?;
        let failed = |t: &Track| {
            t.failed && lucidra_core::cd::parse(&t.path).is_some_and(|(d, m)| d == id && m + 1 == n)
        };
        let twice = || self.queue.items().iter().any(failed);
        (why.starts_with(crate::cds::GONE) || twice()).then_some(id)
    }
}
