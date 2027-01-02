// SPDX-License-Identifier: GPL-3.0-or-later
//! Opening and closing a film, the engine start-up and `update`.

use super::*;
use lucidra_core::settings_v02::ResumeMode;

impl Video {
    /// Opens `path` in the Player (AC-VIDEO-1): the film it replaces is remembered first; a
    /// film left part-way shows the resume card (AC-VIDEO-9).
    pub fn open(&mut self, path: PathBuf, settings: &mut Settings) -> (Task<Msg>, Effects) {
        self.open_at(path, None, settings)
    }

    /// [`open`](Self::open), or with `at`: playing from there at once, no resume card (the
    /// floating player's Resume after ×, AC-FP-4).
    pub fn open_at(
        &mut self,
        path: PathBuf,
        at: Option<f64>,
        settings: &mut Settings,
    ) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        self.leave(settings, &mut fx);
        abloop::reset(&mut self.abloop, self.engine.as_ref());
        // (a link that was recorded: kept by itself, and said over the next film)
        let recording = (self.record_left()).map(|(wrote, path)| Saved::new(wrote, path, None));
        let saved = (settings.video)
            .resume_at(&key(&path))
            .filter(|r| *r >= RESUME_FROM)
            .filter(|_| at.is_none());
        // Resume playback (AC-SET2-6): Ask shows the card; Always starts at the remembered place
        // with no card; Never starts at 0 (the place stays remembered in all three)
        let (resume, at) = match (settings.video.resume_mode, saved) {
            (ResumeMode::Ask, saved) => (saved, at),
            (ResumeMode::Always, saved) => (None, saved.or(at)),
            (ResumeMode::Never, _) => (None, at),
        };
        *self = Video {
            shown: true,
            path: Some(path),
            engine: self.engine.take(),
            frames: self.frames.take(),
            starting: self.starting,
            ahead: self.ahead.take(),
            generation: self.generation,
            fullscreen: self.fullscreen,
            // (the size preset stays for the session; the zoom starts again at 100 %, AC-VZ-4)
            size: self.size,
            sent: self.sent,
            sub_sent: self.sub_sent,
            sub_scale: settings.video.sub_size.scale(),
            window: self.window,
            viewport: self.viewport,
            awake: self.awake.take(),
            keep_awake: settings.video.keep_awake,
            awake_refused: self.awake_refused,
            dialog: self.dialog,
            hidden: self.hidden,
            modifiers: self.modifiers,
            resume: resume.map(|at| Resume { at, since: None }),
            list: std::mem::take(&mut self.list),
            // (the picture's settings stay until Nyra closes, as the size; the sound's delay is a film's)
            tune: Tuned {
                delay: 0.0,
                ..self.tune.clone()
            },
            tune_sent: self.tune_sent.clone(),
            outputs: std::mem::take(&mut self.outputs),
            second: self.second,
            on_top: self.on_top,
            marks: self.marks.next(),
            cut: self.cut.next(),
            cast: self.cast.next(),
            saved: recording,
            ..Video::default()
        };
        // (a turn is the film's it was made for)
        if let Some(f) = &self.frames {
            f.turn(0);
        }
        self.tune.follow(settings);
        self.set_second(None);
        if let Some(p) = &self.path {
            self.list.follow(p);
        }
        // (with the card: the first frame, paused; else from the start (or `at`), playing)
        let paused = self.resume.is_some();
        let task = self.load(at.unwrap_or(0.0).max(0.0), paused, settings);
        self.sync();
        (
            Task::batch([task, self.load_marks(), self.window_min(true)]),
            fx,
        )
    }

    /// Loads the film into the engine, or makes the engine first.
    pub(super) fn load(&mut self, start: f64, paused: bool, settings: &Settings) -> Task<Msg> {
        self.loaded = false;
        self.waiting = Some(Instant::now());
        self.stalled = None;
        self.prefs_done = false;
        self.failure = None;
        // (the TV has files of this computer, and no more: anything else plays here)
        match self.castable() {
            true => self.cast.again(),
            false => self.cast_end(),
        }
        if let Some(task) = self.look_for(start, paused, settings) {
            return task;
        }
        match (&self.engine, &self.path) {
            (Some(e), Some(p)) => {
                e.load_part(p, self.pick(), start, paused);
                Task::none()
            }
            (None, Some(_)) => {
                self.pending = Some((start, paused));
                self.start_engine(settings)
            }
            _ => Task::none(),
        }
    }

    /// Makes the engine on a worker thread (the first video open).
    pub(super) fn start_engine(&mut self, settings: &Settings) -> Task<Msg> {
        if self.starting {
            return Task::none();
        }
        self.starting = true;
        self.generation += 1;
        let generation = self.generation;
        let (to, from) = mpsc::unbounded();
        EVENTS.install(generation, from);
        let options = options(settings);
        self.tune_sent = Tuned::made(&options);
        // (the unit tests put a fake in place: no real engine starts behind them)
        #[cfg(not(test))]
        use crate::jobs::at_once as job;
        #[cfg(test)]
        use crate::jobs::blocking as job;
        // (it loads the film itself: at the app's start the answer waits until the window is up)
        // (a page's video that is still looked for: `found` loads it)
        let ready = self.pending.filter(|_| self.finding.is_none());
        let film = (self.path.clone().zip(ready)).map(|(path, (start, paused))| Asked {
            path,
            start,
            paused,
        });
        Task::perform(
            job("lucidra-video-job", move || {
                VideoMpv::new(&options, move |e| {
                    let _ = to.unbounded_send(e);
                })
                .map(|m| {
                    if let Some(f) = &film {
                        m.load(&f.path, f.start, true);
                    }
                    Engine(Arc::new(m) as Arc<dyn VideoEngine>, film)
                })
            }),
            move |made| {
                Msg::Started(
                    generation,
                    made.unwrap_or_else(|| {
                        Err(mpv::Error::Init("the engine's thread did not start".into()))
                    }),
                )
            },
        )
    }

    /// Puts an engine in place (the app's own, or a fake in tests) and plays what waits.
    pub fn engine_ready(&mut self, engine: Arc<dyn VideoEngine>, settings: &Settings) {
        self.engine_loading(engine, None, settings);
    }

    /// [`Video::engine_ready`] for an engine that opens `film` already: not asked for again, unless
    /// something else is wanted by now.
    pub(super) fn engine_loading(
        &mut self,
        engine: Arc<dyn VideoEngine>,
        film: Option<Asked>,
        settings: &Settings,
    ) {
        let frames = engine.frames();
        frames.turn(self.turn);
        self.frames = Some(frames);
        self.engine = Some(engine);
        self.starting = false;
        let ready = match self.finding {
            None => self.pending.take(),
            Some(_) => None,
        };
        if let (Some((start, paused)), Some(e), Some(p)) = (ready, &self.engine, &self.path) {
            let wanted = Asked {
                path: p.clone(),
                start,
                paused,
            };
            match film == Some(wanted) {
                true => e.set_paused(paused),
                false => e.load_part(p, self.pick(), start, paused),
            }
        }
        let _ = settings;
        self.sync();
    }

    /// Remembers where the film was left (AC-VIDEO-9): part-way → its position; watched → none.
    pub(super) fn leave(&mut self, settings: &mut Settings, fx: &mut Effects) {
        // (a name still being typed is kept: written by a thread of its own)
        let _ = self.mark(Marks::Keep);
        let (Some(path), true) = (&self.path, self.shown) else {
            return;
        };
        // (a link is not kept: it can carry a name and a password, and a live one has no place)
        if self.online() {
            return;
        }
        // (a disc's place is its main film's alone)
        if self.disc.disc.is_some() {
            let film = self.disc.title.is_some_and(|at| self.disc.is_film(at));
            if self.disc.in_menu || !film || disc::is_drive(path) {
                return;
            }
        }
        if !self.loaded && self.resume.is_none() {
            return; // never played (an error, or closed before it loaded): keep what was there
        }
        let at = match self.resume {
            // left at the card: the saved position stays
            Some(r) => Some(r.at),
            None => {
                let watched = self.ended
                    || self
                        .duration
                        .is_some_and(|d| d > 0.0 && self.position >= d * WATCHED);
                fx.seen = watched.then(|| path.clone());
                (!watched && self.position >= RESUME_FROM).then_some(self.position)
            }
        };
        settings.video.remember(&key(path), at);
        fx.save = true;
    }

    /// Closes the Player (back to the library): the position remembered, the engine dropped
    /// (a reaper thread frees mpv), the sleep hold released, fullscreen left.
    pub fn close(&mut self, settings: &mut Settings) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        self.leave(settings, &mut fx);
        fx.wrote = self.record_left().map(Ok);
        abloop::reset(&mut self.abloop, self.engine.as_ref());
        let task = Task::batch([
            match self.fullscreen {
                true => self.set_fullscreen(false),
                false => Task::none(),
            },
            self.set_on_top(false),
            self.window_min(false),
        ]);
        self.cast_end();
        if let Some(e) = &self.engine {
            e.stop();
        }
        let (window, dialog, modifiers, size) =
            (self.window, self.dialog, self.modifiers, self.size);
        // (a new generation: events still on their way from the dropped engine are ignored)
        let generation = self.generation + 1;
        *self = Video {
            window,
            dialog,
            modifiers,
            size,
            tune: Tuned {
                delay: 0.0,
                ..self.tune.clone()
            },
            hidden: self.hidden,
            marks: self.marks.next(),
            cut: self.cut.next(),
            generation,
            ..Video::default()
        };
        (task, fx)
    }

    /// The app is closing: the position remembered (the engine goes with the process).
    pub fn remember(&mut self, settings: &mut Settings) -> bool {
        let mut fx = Effects::default();
        self.leave(settings, &mut fx);
        // (a recording gets its last part while its engine is freed: not cut off by the process's end)
        if self.record_left().is_some() {
            self.engine = None;
            mpv::video::wait_freed(Duration::from_secs(1));
        }
        fx.save
    }

    /// Esc (AC-VIDEO-11, AC-FP-9): a menu, the resume card (as Resume), fullscreen, then the
    /// expanded Player collapses into the floating player's card (the film keeps playing; ×
    /// stops it).
    pub fn escape(&mut self, settings: &mut Settings) -> (Task<Msg>, Effects) {
        // (a zoomed picture first, AC-VZ-1)
        if self.zoomed() {
            self.exit_zoom();
        } else if self.goto.is_some() {
            return self.update(Msg::GoTo(GoTo::Leave), settings);
        } else if self.cut_typing() {
            return self.update(Msg::Cut(Cut::Leave), settings);
        } else if self.marks.naming.is_some() {
            return self.update(Msg::Marks(Marks::Leave), settings);
        } else if self.menu.is_some() {
            self.menu = None;
        } else if self.cutting() {
            return self.update(Msg::Cut(Cut::Close), settings);
        } else if self.resume_shown() {
            return self.update(Msg::Resume, settings);
        } else if self.next_card.is_some() {
            self.next_card = None; // Esc stops the countdown (AC-NV-2)
        } else if self.in_disc_menu() {
            self.disc_back();
        } else if self.fullscreen {
            return (self.set_fullscreen(false), Effects::default());
        } else {
            return self.update(Msg::Collapse, settings);
        }
        (Task::none(), Effects::default())
    }

    /// Esc would do something before the Player collapses (a menu, the resume card, full
    /// screen): the app closes the Up next panel only after these.
    pub fn escape_inside(&self) -> bool {
        self.zoomed()
            || self.goto.is_some()
            || self.menu.is_some()
            || self.cutting()
            || self.resume_shown()
            || self.next_card.is_some()
            || self.in_disc_menu()
            || self.fullscreen
    }

    /// The window's smallest size: the Player's while a film covers it, else the library's.
    pub fn window_min(&self, player: bool) -> Task<Msg> {
        let min = match player {
            true => PLAYER_MIN,
            false => Size::new(
                lucidra_core::settings::Window::MIN.0,
                lucidra_core::settings::Window::MIN.1,
            ),
        };
        match self.window {
            Some(id) => window::set_min_size(id, Some(min)),
            None => window::oldest().and_then(move |id| window::set_min_size(id, Some(min))),
        }
    }

    /// The window above the others (`on`), or among them. Wayland has no such thing: nothing
    /// happens there.
    pub(super) fn set_on_top(&mut self, on: bool) -> Task<Msg> {
        if std::mem::replace(&mut self.on_top, on) == on {
            return Task::none();
        }
        let level = match on {
            true => window::Level::AlwaysOnTop,
            false => window::Level::Normal,
        };
        match self.window {
            Some(id) => window::set_level(id, level),
            None => window::oldest().and_then(move |id| window::set_level(id, level)),
        }
    }

    pub(super) fn set_fullscreen(&mut self, on: bool) -> Task<Msg> {
        self.fullscreen = on;
        crate::fullscreen::set(self.window, on)
    }

    pub fn update(&mut self, msg: Msg, settings: &mut Settings) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        self.keep_awake = settings.video.keep_awake;
        self.sub_scale = settings.video.sub_size.scale();
        self.tune.follow(settings);
        let had = (self.menu.is_some(), self.resume.is_some());
        // a click, key, scrub or menu action restarts the idle clock (AC-UXF-1)
        if !matches!(
            msg,
            Msg::Started(..)
                | Msg::Found(..)
                | Msg::Listed(..)
                | Msg::Engine(_)
                | Msg::Cast(Cast::Found(_) | Cast::Told(..))
                | Msg::Beat(_)
                | Msg::Moved(_)
                | Msg::Viewport(_)
                | Msg::Modifiers(_)
                | Msg::Frame(_)
        ) {
            self.last_move = Instant::now();
        }
        // (another control was used: the name as it is typed)
        let named = match self.marks.naming.is_some() && Self::ends_naming(&msg) {
            true => self.mark(Marks::Keep),
            false => Task::none(),
        };
        let task = self.step(msg, settings, &mut fx);
        let task = Task::batch([named, task, self.sync_marks()]);
        // a menu or the resume card went away under the pointer: its `on_exit` never comes, so
        // the hover is dropped here (the card's own area sends `on_enter` again on a move)
        if had.0 && self.menu.is_none() {
            self.over.set(region::MENU, false);
        }
        if had.1 && self.resume.is_none() {
            self.over.set(region::RESUME, false);
        }
        self.sync();
        (task, fx)
    }
}
