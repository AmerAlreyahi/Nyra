// SPDX-License-Identifier: GPL-3.0-or-later
//! What the player shows: the queue's current track, waveforms, cover art cache.

use super::*;

impl Player {
    /// The player as the last run left it: the queue, the track and the place, paused, no
    /// engine (AC-AUDIO-8). The task reads the tags.
    pub fn restore(p: &settings::Player) -> (Player, Task<Msg>) {
        let mut player = Player::default();
        player.queue.seed(seed());
        player.queue.set_repeat(p.repeat);
        // (an entry that did not read as text is "": skipped, the index follows the others)
        let resume = p.resume();
        let mut current = None;
        let mut paths = Vec::with_capacity(p.queue.len());
        for (i, entry) in p.queue.iter().enumerate() {
            if entry.is_empty() {
                continue;
            }
            if resume.is_some_and(|(at, _)| at == i) {
                current = Some(paths.len());
            }
            paths.push(PathBuf::from(entry));
        }
        player.queue.add(paths.iter().cloned().map(Track::new));
        if let (Some(i), Some((_, at))) = (current, resume) {
            player.queue.play(i);
            player.position = at;
        }
        player.queue.set_shuffle(p.shuffle);
        let task = read_tags(paths, 0);
        (player, task)
    }

    /// The dropped burst, in name order (AC-AUDIO-1).
    pub(super) fn take_drops(&mut self) -> Vec<PathBuf> {
        let mut paths = std::mem::take(&mut self.dropping);
        paths.sort_by_cached_key(|p| natural_key(p));
        paths
    }

    /// A player driving `engine` (tests: a recording fake).
    pub fn with_engine(engine: Arc<dyn PlaybackEngine>) -> Player {
        Player {
            engine: Some(engine),
            ..Player::default()
        }
    }

    pub fn has_engine(&self) -> bool {
        self.engine.is_some()
    }

    pub fn playing(&self) -> bool {
        self.loaded && !self.paused
    }

    pub fn current(&self) -> Option<&Track> {
        self.queue.current_item()
    }

    /// The song the views show: the current one, else the first.
    pub fn shown(&self) -> Option<&Track> {
        self.current().or_else(|| self.queue.get(0))
    }

    /// Previous is live: more of the track played than `RESTART_AFTER`, or a track before it.
    pub fn has_previous(&self) -> bool {
        self.position > RESTART_AFTER || self.queue.has_previous()
    }

    /// The waveform peaks of `path`, if computed.
    pub fn wave(&self, path: &Path) -> Option<&[u8]> {
        self.waves
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, w)| w.as_slice())
    }

    /// Waveforms for the current track and the preloaded next one, computed on worker threads
    /// (only while Now playing is on screen: the app calls this then); jobs for anything else
    /// are cancelled.
    // ponytail: nothing shows the waveform while the Music page is Recently played (owner
    // 2026-12-12), so the app does not ask; it comes back with the music library's Now playing.
    pub fn ask_waves(&mut self) -> Task<Msg> {
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut wanted: Vec<PathBuf> = Vec::with_capacity(2);
        for i in [self.queue.current(), self.next_playable(Advance::Auto)]
            .into_iter()
            .flatten()
        {
            if let Some(t) = self.queue.get(i)
                && !wanted.contains(&t.path)
            {
                wanted.push(t.path.clone());
            }
        }
        // (a job for a track that is no longer current or next: stopped)
        self.wave_jobs.retain(|(p, flag)| {
            let keep = wanted.contains(p);
            if !keep {
                flag.store(true, Ordering::Relaxed);
            }
            keep
        });
        let mut tasks = Vec::new();
        for path in wanted {
            if self.wave(&path).is_some()
                || self.wave_none.contains(&path)
                || self.wave_jobs.iter().any(|(p, _)| *p == path)
            {
                continue;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            self.wave_jobs.push((path.clone(), cancel.clone()));
            tasks.push(Task::perform(
                crate::jobs::blocking("lucidra-player-job", {
                    let path = path.clone();
                    move || {
                        lucidra_media::waveform::peaks(
                            &path,
                            lucidra_media::waveform::BARS,
                            &cancel,
                        )
                    }
                }),
                move |peaks| Msg::Wave(path, peaks.flatten()),
            ));
        }
        Task::batch(tasks)
    }

    /// The current track started playing: it goes on top of Recently played (owner
    /// 2026-12-12), saved with the settings.
    pub(super) fn note_played(&self, p: &mut settings::Player, fx: &mut Effects) {
        if let Some(entry) = self.current().and_then(|t| played(t, now_s())) {
            p.played(entry);
            fx.save = true;
        }
    }

    /// The covers of Recently played's songs not decoded yet (the Music page shows them: the app
    /// asks while it is on screen). The same cache and worker as the queue's rows.
    pub fn ask_recent_art(&mut self, recent: &[settings::Played]) -> Task<Msg> {
        let mut wanted: Vec<(String, Art, bool)> = Vec::new();
        for r in recent {
            let (Some(key), Some(cover)) = (&r.cover_key, &r.cover) else {
                continue;
            };
            if self.row_art(key).is_some()
                || self.art_asked.contains(key)
                || self.art_failed.contains(key)
                || wanted.iter().any(|(k, ..)| k == key)
            {
                continue;
            }
            let art = match r.embedded {
                true => Art::Embedded(PathBuf::from(cover)),
                false => Art::Folder(PathBuf::from(cover)),
            };
            wanted.push((key.clone(), art, false));
        }
        self.fetch_art(wanted)
    }

    /// How much of `key`'s cover shows at `now` (0..1): it fades in over `THUMB_IN` as it arrives.
    pub fn art_alpha(&self, key: &str, now: std::time::Instant) -> f32 {
        match self.art_at.get(key) {
            Some(at) => {
                lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).alpha(now)
            }
            None => 1.0,
        }
    }

    /// Forgets the covers that have finished fading in (a cover not listed shows in full).
    pub fn prune_art(&mut self, now: std::time::Instant) {
        self.art_at.retain(|_, at| {
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).moving(now)
        });
    }

    /// Some cover is still fading in at `now` (the frame clock is wanted).
    pub fn art_moving(&self, now: std::time::Instant) -> bool {
        self.art_at.values().any(|at| {
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, *at).moving(now)
        })
    }

    /// A decoded cover's row art.
    pub fn row_art(&self, key: &str) -> Option<&RowArt> {
        self.art.iter().find(|(k, _)| k == key).map(|(_, a)| a)
    }

    /// The engine's events, while there is an engine (no timer; idle is idle).
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.engine.is_some() || self.starting)
            .then(|| Subscription::run_with(self.generation, events).map(Msg::Engine))
    }

    /// Position events are wanted (Now playing or the bar is on screen).
    /// Pauses at once (× and the hand-over to a film): never starts anything, unlike Play/Pause
    /// with no engine. `true`: it was playing.
    pub fn pause_now(&mut self) -> bool {
        if !self.playing() {
            return false;
        }
        self.paused = true;
        if let Some(e) = &self.engine {
            e.set_paused(true);
        }
        true
    }

    /// Positions are asked of the engine (about once a second).
    pub fn positions_wanted(&self) -> bool {
        self.wanted
    }

    pub fn want_position(&mut self, wanted: bool) {
        if wanted != self.wanted {
            self.wanted = wanted;
            if let Some(e) = &self.engine {
                e.want_position(wanted);
            }
        }
    }
}
