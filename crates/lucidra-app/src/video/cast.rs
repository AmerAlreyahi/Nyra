// SPDX-License-Identifier: GPL-3.0-or-later
//! The film on a TV (docs/specs/cast.md): the TVs of the network while their page is open, the one the film plays
//! on, and what the Player shows of it meanwhile. The TV's engine stands in the Player's (`crate::cast::engine`),
//! so every control works it; the one here holds the film still and takes over again when it ends.

use super::*;
use crate::cast::engine::OnTv;
use crate::cast::show::Tools;
use crate::cast::{EVENTS as TOLD, Film, Order, Over, Show, Told};
use iced::futures::StreamExt;
use lucidra_player::mpv::convert::Subs;
use lucidra_sources::cast::{Tv, find};

/// What a TV plays slower and faster at most.
const SPEEDS: (f64, f64) = lucidra_sources::cast::tv::SPEEDS;
/// The picture behind "Playing on": another one this often (s), or every 20th part of a long film.
const PICTURE_EVERY: f64 = 60.0;

/// What the page, the stage's button and the notes send.
#[derive(Debug, Clone)]
pub enum Cast {
    /// The TVs there are by now.
    Found(Vec<Tv>),
    To(Tv),
    Stop,
    /// Of the TV this many'th cast is on.
    Told(u64, Told),
    /// The note's OK.
    Understood,
    /// "Play here": from the kept place.
    Here,
}

/// What the TV's note says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Note {
    /// The film is made for the TV while it plays.
    Converting,
    /// It is over there, and why; the film waits here at this place (s).
    Over(Over, f64),
}

struct On {
    tv: Tv,
    /// The Player's engine, by its own name (`None`: a picture test).
    engine: Option<Arc<OnTv>>,
    ready: bool,
    /// What it was last asked to play.
    film: Option<Film>,
    percent: u8,
    muted: bool,
    fixed: bool,
    /// "Converting" was said once.
    warned: bool,
}

pub struct Casting {
    /// The TVs found while the page is open (`None`: none told of yet).
    pub found: Option<Vec<Tv>>,
    on: Option<On>,
    generation: u64,
    pub note: Option<Note>,
    /// The TV's name and whether it answered, kept while the stage fades out.
    last: (String, bool),
    /// The film's picture, out of focus: the stage while it plays elsewhere; and what it was made of.
    back: Option<(iced::advanced::image::Id, Handle)>,
    tools: fn() -> Option<Tools>,
}

impl Default for Casting {
    fn default() -> Self {
        Casting {
            found: None,
            on: None,
            generation: 0,
            note: None,
            last: (String::new(), false),
            back: None,
            tools: Tools::own,
        }
    }
}

impl Casting {
    /// For the next film: the TV stays.
    pub(super) fn next(&mut self) -> Casting {
        Casting {
            on: self.on.take(),
            generation: self.generation,
            last: std::mem::take(&mut self.last),
            back: self.back.take(),
            tools: self.tools,
            ..Casting::default()
        }
    }

    /// The engine opens a film anew: the TV is told of it once it is known.
    pub(super) fn again(&mut self) {
        if let Some(on) = &mut self.on {
            on.film = None;
        }
    }

    pub(super) fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.active()).then(|| Subscription::run_with(self.generation, told))
    }

    pub fn active(&self) -> bool {
        self.on.is_some()
    }

    /// The TV the film plays on.
    pub fn tv(&self) -> Option<&Tv> {
        self.on.as_ref().map(|on| &on.tv)
    }

    /// The TV's name, and whether it answered yet: of the one in use, or the last.
    pub fn stage(&self) -> (&str, bool) {
        match &self.on {
            Some(on) => (&on.tv.name, on.ready),
            None => (&self.last.0, self.last.1),
        }
    }

    /// The stage's ground, once one of the film's pictures is there.
    pub fn back(&self) -> Option<&Handle> {
        self.back.as_ref().map(|b| &b.1)
    }
}

impl Video {
    /// It can go to a TV: a file of this computer's.
    pub fn castable(&self) -> bool {
        self.local()
            .is_some_and(|p| !lucidra_player::disc::is_disc(p))
    }

    /// How loud what plays is (%), and whether it is silent: the TV's own while the film is there.
    pub fn volume(&self, p: &Player) -> (u8, bool) {
        match &self.cast.on {
            Some(on) => (on.percent, on.muted),
            None => (p.film_volume(), p.muted),
        }
    }

    /// The volume's upper end: only here can it be louder than full.
    pub fn volume_top(&self) -> u8 {
        match self.cast.active() {
            true => 100,
            false => Player::FILM_VOLUME,
        }
    }

    /// The volume can be changed from here.
    pub fn volume_moves(&self) -> bool {
        self.cast.on.as_ref().is_none_or(|on| !on.fixed)
    }

    /// The TV's volume (`None`: mute, or not), and true when there is a TV: this computer's stays as it is.
    pub(super) fn cast_volume(&mut self, to: Option<u8>) -> bool {
        let Some(on) = &mut self.cast.on else {
            return false;
        };
        if on.fixed {
            return true;
        }
        match to {
            Some(v) => {
                on.percent = v.min(100);
                on.muted &= v == 0;
            }
            None => on.muted ^= true,
        }
        if let Some(e) = &self.engine {
            if to.is_some() {
                e.set_volume(on.percent);
            }
            e.set_muted(on.muted);
        }
        true
    }

    /// The TV's note, while it can show: one label at a time at the top.
    pub fn tv_note(&self) -> Option<Note> {
        let taken = self.volume_note.is_some() || self.saved.is_some() || self.marks.note.is_some();
        self.cast.note.filter(|_| self.covers() && !taken)
    }

    /// The speed as the one who plays can take it.
    pub(super) fn playable_speed(&self, speed: f64) -> f64 {
        match self.cast.active() {
            true => speed.clamp(SPEEDS.0, SPEEDS.1),
            false => speed.clamp(SPEED_MIN, SPEED_MAX),
        }
    }

    pub(super) fn cast(
        &mut self,
        msg: Cast,
        settings: &mut Settings,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Cast::Found(tvs) => self.cast.found = Some(tvs),
            Cast::To(tv) => {
                self.menu = None;
                if self.cast.tv().is_none_or(|now| now.id != tv.id) {
                    self.cast_to(tv);
                }
            }
            Cast::Stop => self.cast_end(),
            Cast::Told(generation, told) => {
                if generation == self.cast.generation {
                    self.cast_told(told, settings, fx);
                }
            }
            Cast::Understood => self.cast.note = None,
            Cast::Here => {
                self.cast.note = None;
                if !self.playing() {
                    self.play_pause();
                }
            }
        }
        Task::none()
    }

    /// The film goes to `tv`, from where it is, and plays there.
    fn cast_to(&mut self, tv: Tv) {
        if !self.playable() || !self.castable() {
            return;
        }
        // (from one TV to another)
        let at = match self.ended {
            true => 0.0,
            false => (self.resume.take()).map_or_else(|| self.position_now(), |r| r.at),
        };
        self.cast_end();
        self.cast.note = None;
        let (Some(here), Some(tools)) = (self.engine.clone(), (self.cast.tools)()) else {
            return;
        };
        here.set_paused(true);
        self.cast.generation += 1;
        let generation = self.cast.generation;
        let (to, from) = mpsc::unbounded();
        TOLD.install(generation, from);
        self.cast.back = None;
        let show = Show::open(tv.clone(), tools, move |t| {
            let _ = to.unbounded_send((generation, t));
        });
        let engine = Arc::new(OnTv::new(here, show));
        let speed = self.playable_speed(self.speed);
        engine.order(Order::Opening { at, paused: false });
        engine.order(Order::Speed(speed));
        engine.set_ab_loop(self.abloop.a, self.abloop.b);
        engine.set_loop_file(self.abloop.loop_file);
        self.speed = speed;
        self.engine = Some(engine.clone());
        self.cast.on = Some(On {
            tv,
            engine: Some(engine),
            ready: false,
            film: None,
            percent: 50,
            muted: false,
            fixed: false,
            warned: false,
        });
        self.ended = false;
        self.next_card = None;
        self.paused = false;
        self.place(at);
        self.waiting = Some(Instant::now());
        self.stalled = None;
        self.show_chrome();
    }

    /// The film leaves the TV: it stands here at the same place.
    pub(super) fn cast_end(&mut self) {
        let at = self.position_now();
        let Some(on) = self.cast.on.take() else {
            return;
        };
        self.cast.last = (on.tv.name, on.ready);
        if let Some(tv) = &on.engine {
            self.engine = Some(tv.here());
        }
        if let Some(here) = self.engine.as_ref().filter(|_| self.loaded) {
            // (one at its end starts again from there when it is played)
            if !self.ended {
                here.seek(at, true);
            }
            here.set_ab_loop(self.abloop.a, self.abloop.b);
            here.set_loop_file(self.abloop.loop_file);
            here.set_paused(true);
            self.paused = true;
            self.waiting = None;
        }
        self.place(at);
        self.stalled = None;
        self.cast.note = None;
        self.show_chrome();
    }

    fn cast_told(&mut self, told: Told, settings: &mut Settings, fx: &mut Effects) {
        let Some(on) = &mut self.cast.on else {
            return;
        };
        match told {
            Told::Ready => on.ready = true,
            Told::Volume {
                percent,
                muted,
                fixed,
            } => (on.percent, on.muted, on.fixed) = (percent, muted, fixed),
            Told::Converting(true) => {
                if !std::mem::replace(&mut on.warned, true) {
                    self.cast.note = Some(Note::Converting);
                }
            }
            Told::Converting(false) => self.cast.note = None,
            Told::Place(t) => self.engine_event(VideoEvent::Position(t), settings, fx),
            Told::Paused(p) => self.engine_event(VideoEvent::Paused(p), settings, fx),
            Told::Waits(on) => self.engine_event(VideoEvent::Waiting(on), settings, fx),
            Told::Ended => {
                // (its place is told by another: a film that ended there has been seen)
                self.still_since = None;
                self.engine_event(VideoEvent::Ended, settings, fx);
            }
            Told::Over(why) => {
                self.cast_end();
                self.cast.note = Some(Note::Over(why, self.position));
            }
        }
    }

    /// What the engine here says of a film that plays on a TV: its tracks and length, not its place.
    pub(super) fn not_here(&self, e: &VideoEvent) -> bool {
        self.cast.active()
            && matches!(
                e,
                VideoEvent::Position(_)
                    | VideoEvent::Paused(_)
                    | VideoEvent::Waiting(_)
                    | VideoEvent::Speed(_)
                    | VideoEvent::Ended
            )
    }

    /// The TV gets the film as it is chosen now: another track, delay or turn is the film sent again.
    pub(super) fn sync_cast(&mut self) {
        // (it plays here again, whoever asked)
        if matches!(self.cast.note, Some(Note::Over(..))) && self.playing() {
            self.cast.note = None;
        }
        if !self.cast.active() {
            return;
        }
        if self.failure.is_some() {
            return self.cast_end();
        }
        let film = self.cast_film();
        if let Some(on) = &mut self.cast.on
            && let Some(film) = film.filter(|film| on.film.as_ref() != Some(film))
            && let Some(tv) = &on.engine
        {
            tv.order(Order::Film(film.clone()));
            on.film = Some(film);
        }
        if let Some(at) = self.cast_moment()
            && let Some((picture, _)) = self.seek_thumb(at)
            && self.cast.back.as_ref().is_none_or(|b| b.0 != picture.id())
        {
            self.cast.back = softened(&picture).map(|soft| (picture.id(), soft));
        }
    }

    fn cast_film(&self) -> Option<Film> {
        let path = self.local().filter(|_| self.loaded && self.prefs_done)?;
        let heard = self.tracks_of(TrackKind::Audio).find(|t| t.selected);
        let heard = heard.or_else(|| self.tracks_of(TrackKind::Audio).next());
        let read = self.tracks_of(TrackKind::Subtitle).find(|t| t.selected);
        Some(Film {
            path: path.to_path_buf(),
            title: self.title(),
            length: self.duration?,
            sound: heard.filter(|t| t.file.is_none()).map(|t| t.id),
            sound_file: heard.and_then(|t| t.file.clone()),
            sound_delay: self.sound_delay(),
            subs: read.map(|t| Subs {
                track: t.file.is_none().then_some(t.id),
                file: t.file.clone(),
                delay: self.sub_delay,
                scale: self.sub_scale,
            }),
            turns: self.turn,
        })
    }

    /// The moment whose picture is the stage's ground.
    pub(super) fn cast_moment(&self) -> Option<f32> {
        let d = self.duration.filter(|d| *d > 0.0)?;
        let every = PICTURE_EVERY.max(d / 20.0);
        let at = ((self.position / every).floor() + 0.5) * every;
        (self.cast.active() && self.covers()).then_some(at.min(d) as f32)
    }

    /// Goldens and tests: these TVs were found.
    #[doc(hidden)]
    pub fn test_found(&mut self, tvs: &[(&str, &str)]) {
        self.cast.found = Some(tvs.iter().map(|t| some_tv(t.0, t.1)).collect());
    }

    /// Goldens: the film plays on a TV of this name, with `picture` behind it.
    #[doc(hidden)]
    pub fn test_casting(&mut self, name: &str, picture: &Handle) {
        self.cast.on = Some(On {
            tv: some_tv(name, "Chromecast with Google TV"),
            engine: None,
            ready: true,
            film: None,
            percent: 60,
            muted: false,
            fixed: false,
            warned: true,
        });
        self.cast.back = softened(picture).map(|soft| (picture.id(), soft));
    }
}

fn some_tv(name: &str, model: &str) -> Tv {
    Tv {
        id: name.into(),
        name: name.into(),
        model: model.into(),
        at: ([127, 0, 0, 1], 0).into(),
    }
}

/// The TVs as they answer; the search ends with the page.
pub(super) fn search() -> impl Stream<Item = Msg> + use<> {
    let (to, from) = mpsc::unbounded();
    let search = find::search(move |tvs| {
        let _ = to.unbounded_send(tvs);
    });
    from.map(move |tvs| {
        let _looks = &search;
        Msg::Cast(Cast::Found(tvs))
    })
}

pub(super) fn told(generation: &u64) -> impl Stream<Item = Msg> + use<> {
    (TOLD.stream(*generation)).map(|(generation, t)| Msg::Cast(Cast::Told(generation, t)))
}

/// `picture` (a small one) out of focus and darkened, so that what stands on it is read.
fn softened(picture: &Handle) -> Option<Handle> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = picture
    else {
        return None;
    };
    let (w, h) = (*width as usize, *height as usize);
    if w == 0 || h == 0 || pixels.len() != w * h * 4 {
        return None;
    }
    let mut from: Vec<[f32; 3]> = (pixels.as_chunks::<4>().0.iter())
        .map(|p| [0, 1, 2].map(|n| f32::from(p[n])))
        .collect();
    // (three means over a box are as good as a bell curve)
    let reach = (w / 24).max(1);
    for _ in 0..3 {
        from = spread(&from, w, h, reach);
    }
    let pixels: Vec<u8> = from
        .iter()
        .flat_map(|p| {
            let [r, g, b] = [0, 1, 2].map(|n| (p[n] * LIGHT + SHADE[n]).round() as u8);
            [r, g, b, 255]
        })
        .collect();
    Some(lucidra_kit::upload::handle(*width, *height, pixels))
}

/// How much of the picture's light is left, and the navy it sinks into.
const LIGHT: f32 = 0.3;
const SHADE: [f32; 3] = [7.0, 11.0, 21.0];

/// The mean along the rows, turned: twice is both ways, upright again.
fn spread(from: &[[f32; 3]], w: usize, h: usize, reach: usize) -> Vec<[f32; 3]> {
    let along = |from: &[[f32; 3]], w: usize, h: usize| {
        let mut to = vec![[0.0; 3]; w * h];
        for y in 0..h {
            let row = &from[y * w..][..w];
            // (the edge goes on)
            let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize];
            let n = 2 * reach + 1;
            let mut sum = [0.0; 3];
            for x in -(reach as isize)..=reach as isize {
                let p = at(x);
                (0..3).for_each(|n| sum[n] += p[n]);
            }
            for x in 0..w {
                to[x * h + y] = sum.map(|s| s / n as f32);
                let (gone, comes) = (
                    at(x as isize - reach as isize),
                    at((x + reach + 1) as isize),
                );
                (0..3).for_each(|n| sum[n] += comes[n] - gone[n]);
            }
        }
        to
    };
    along(&along(from, w, h), h, w)
}

#[cfg(test)]
#[path = "cast_tests.rs"]
mod tests;
