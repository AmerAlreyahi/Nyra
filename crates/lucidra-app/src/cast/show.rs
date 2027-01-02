// SPDX-License-Identifier: GPL-3.0-or-later
//! A film on its TV, run by one thread: it is handed over as it is or made in pieces while it plays, and sent again
//! from the same place when something chosen asks for it. Orders never wait, and what happens comes back as [`Told`].
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use lucidra_player::mpv::convert::{self, About, Fail, Job, Kind, pieces};
use lucidra_sources::cast::serve::{self, Door, Item, Made};
use lucidra_sources::cast::tv::{self, Ask, Does, Load, Tell};
use lucidra_sources::cast::{Tv, serve::BEHIND};

use super::{Film, plan, words};

const TICK: Duration = Duration::from_millis(100);
/// Another track or delay is a film sent again: several choices in a row are one.
const SETTLE: Duration = Duration::from_secs(1);
/// A drag along the film asks the TV once it rests.
const REST: Duration = Duration::from_millis(400);
/// The TV is somewhere else until it has carried out an order; what it says meanwhile is old.
const OLD_PLACE: Duration = Duration::from_secs(8);
const OLD_WORD: Duration = Duration::from_millis(1500);
/// A new film takes this long to open there at most.
const OPENS: Duration = Duration::from_secs(40);
/// Nothing was fetched within this: the TV doesn't get through to this computer.
const FETCHES: Duration = Duration::from_secs(20);
/// Places this near are the same, in seconds.
const NEAR: f64 = 4.0;
/// The TV waits for a piece this far ahead of what is made (a film made from there would start no sooner).
const AHEAD: f64 = 20.0;
/// An end this far before the film's own is no end.
const SHORT: f64 = 15.0;

/// What the Player asks.
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    /// Another film opens here: it plays from there, once it is known ([`Order::Film`]).
    Opening {
        at: f64,
        paused: bool,
    },
    /// What is to play, and how.
    Film(Film),
    Pause(bool),
    /// `exact`: there, and not somewhere on a drag's way.
    Seek(f64, bool),
    Speed(f64),
    /// The TV's own volume, in percent.
    Volume(u8),
    Mute(bool),
    /// The part that plays again and again.
    Part(Option<(f64, f64)>),
    /// The film starts again at its end.
    Again(bool),
}

/// Why it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    /// Switched off, or off the network.
    Gone,
    /// Stopped there, or something else was opened on it.
    Taken,
    /// It plays neither the film nor what was made of it.
    Refused,
    /// It never fetched the film: something keeps it from this computer.
    Unreachable,
    /// The film could not be made for it.
    Broken,
}

/// What happens there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Told {
    /// The TV answered.
    Ready,
    Place(f64),
    Paused(bool),
    /// It fetches, and starts by itself.
    Waits(bool),
    Volume {
        percent: u8,
        muted: bool,
        /// It has none that can be set from here.
        fixed: bool,
    },
    /// The film is made for it while it plays.
    Converting(bool),
    Ended,
    /// Nothing more comes after this.
    Over(Over),
}

/// What makes and looks at films (the helper process; stand-ins in the tests).
#[derive(Debug, Clone)]
pub struct Tools {
    pub look: fn(&Path, &dyn Fn() -> bool) -> Option<About>,
    pub make: fn(&Job, &dyn Fn() -> bool) -> Result<(), Fail>,
    /// Where the pieces wait to be fetched.
    pub cache: PathBuf,
}

impl Tools {
    pub fn own() -> Option<Tools> {
        Some(Tools {
            look: convert::child::look,
            make: convert::child::make,
            cache: lucidra_core::paths::cache_dir()?.join("cast"),
        })
    }
}

enum In {
    Order(Order),
    Tv(Tell),
    Looked(PathBuf, Option<About>),
    /// A maker stopped by itself.
    Made(u64, Result<(), Fail>),
    Leave,
}

/// A film on a TV. Dropped, it stops there.
#[derive(Debug)]
pub struct Show(Sender<In>);

impl Show {
    pub fn open(tv: Tv, tools: Tools, tell: impl FnMut(Told) + Send + 'static) -> Show {
        let (to, from) = channel();
        let me = to.clone();
        let thread = std::thread::Builder::new()
            .name("cast-show".into())
            .spawn(move || Run::new(tv, tools, me, Box::new(tell)).stay(&from));
        if let Ok(thread) = thread {
            *running() = Some((to.clone(), thread));
        }
        Show(to)
    }

    pub fn order(&self, order: Order) {
        let _ = self.0.send(In::Order(order));
    }
}

impl Drop for Show {
    fn drop(&mut self) {
        let _ = self.0.send(In::Leave);
    }
}

type Running = (Sender<In>, std::thread::JoinHandle<()>);
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn running() -> MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The app ends: the TV is told to stop, which takes a second and a half at most.
pub fn shutdown() {
    let Some((to, thread)) = running().take() else {
        return;
    };
    let _ = to.send(In::Leave);
    let end = Instant::now() + Duration::from_millis(1500);
    while !thread.is_finished() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// A folder of its own for the pieces, gone with the last one who uses it.
struct Folder(PathBuf);

impl Folder {
    fn new(cache: &Path, number: u64) -> std::io::Result<Folder> {
        let at = cache.join(format!("{}-{number}", std::process::id()));
        let mut make = std::fs::DirBuilder::new();
        make.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
        make.create(&at)?;
        Ok(Folder(at))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // (a request of the TV's that is still being answered may write or read in it a moment longer)
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// What a Nyra that was cut short left behind (only one runs at a time).
fn tidy(cache: &Path) {
    let own = format!("{}-", std::process::id());
    for left in std::fs::read_dir(cache).into_iter().flatten().flatten() {
        if !left.file_name().to_string_lossy().starts_with(&own) {
            let _ = std::fs::remove_dir_all(left.path());
        }
    }
}

/// A film being made for the TV, from `from` on.
struct Part {
    number: u64,
    made: Arc<Made>,
    from: f64,
    stop: Arc<AtomicBool>,
    _folder: Arc<Folder>,
}

impl Drop for Part {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Part {
    /// The TV gets there with what is made and kept.
    fn holds(&self, place: f64) -> bool {
        let kept = f64::from(self.made.wanted().saturating_sub(BEHIND)) * self.made.piece;
        let at = place - self.from;
        // (what follows a piece asked for a moment ago counts as made)
        at >= kept - 0.5 && at <= self.made.until() + AHEAD
    }
}

/// On the way from one place to another.
#[derive(Debug, Clone, Copy)]
struct Going {
    /// Where the TV was; `None` for a film just given to it.
    from: Option<f64>,
    to: f64,
    until: Instant,
}

impl Going {
    fn arrived(&self, place: f64) -> bool {
        let off = (place - self.to).abs();
        // (a TV goes to a picture nearby, and a short way is no longer than that)
        let there = self.from.map_or(off <= NEAR, |f| off <= (place - f).abs());
        there || Instant::now() >= self.until
    }
}

enum On {
    Nothing,
    AsIs,
    Made(Part),
}

struct Run {
    tv: tv::Tv,
    at: SocketAddr,
    model: String,
    tools: Tools,
    me: Sender<In>,
    tell: Box<dyn FnMut(Told) + Send>,
    door: Option<Door>,
    film: Option<Film>,
    about: Option<(PathBuf, About)>,
    looking: Option<(PathBuf, Arc<AtomicBool>)>,
    /// Films the TV said no to: made for it from then on.
    refused: HashSet<PathBuf>,
    on: On,
    /// Where the film is, when the TV said so, and what it does.
    place: f64,
    placed: Instant,
    paused: bool,
    waits: bool,
    speed: f64,
    part: Option<(f64, f64)>,
    again: bool,
    /// The film is (again) sent then.
    send: Option<Instant>,
    /// The TV is told the place then.
    seek: Option<Instant>,
    /// Where it is going: the places the TV says before it is there are old.
    there: Option<Going>,
    paused_at: Option<Instant>,
    /// The volume still to tell the TV, and what it said of it while it was being changed.
    volume: Option<u8>,
    volume_at: Option<Instant>,
    heard: Option<Told>,
    ready: bool,
    /// When the TV was given the film (or answered, if later).
    given: Option<Instant>,
}

impl Run {
    fn new(tv: Tv, tools: Tools, me: Sender<In>, tell: Box<dyn FnMut(Told) + Send>) -> Run {
        let line = me.clone();
        Run {
            tv: tv::Tv::open(tv.at, move |t| {
                let _ = line.send(In::Tv(t));
            }),
            at: tv.at,
            model: tv.model,
            tools,
            me,
            tell,
            door: None,
            film: None,
            about: None,
            looking: None,
            refused: HashSet::new(),
            on: On::Nothing,
            place: 0.0,
            placed: Instant::now(),
            paused: false,
            waits: false,
            speed: 1.0,
            part: None,
            again: false,
            send: None,
            seek: None,
            there: None,
            paused_at: None,
            volume: None,
            volume_at: None,
            heard: None,
            ready: false,
            given: None,
        }
    }

    fn stay(mut self, from: &Receiver<In>) {
        tidy(&self.tools.cache);
        let over = loop {
            let what = match from.recv_timeout(TICK) {
                Ok(In::Leave) | Err(RecvTimeoutError::Disconnected) => break None,
                Ok(In::Order(order)) => {
                    self.order(order);
                    Ok(())
                }
                Ok(In::Tv(says)) => self.says(says),
                Ok(In::Looked(film, about)) => self.looked(film, about),
                Ok(In::Made(number, how)) => self.made(number, how),
                Err(RecvTimeoutError::Timeout) => Ok(()),
            };
            if let Err(over) = what.and_then(|()| self.tick()) {
                break Some(over);
            }
        };
        self.on = On::Nothing;
        if let Some((_, stop)) = &self.looking {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(over) = over {
            (self.tell)(Told::Over(over));
        }
        self.tv.close();
    }

    fn order(&mut self, order: Order) {
        match order {
            Order::Opening { at, paused } => {
                if !matches!(self.on, On::Nothing) {
                    self.tv.ask(Ask::Pause);
                }
                self.on = On::Nothing;
                (self.film, self.send, self.seek, self.there) = (None, None, None, None);
                self.part = None;
                self.put(at);
                self.paused = paused;
            }
            Order::Film(film) => {
                if self.film.as_ref() == Some(&film) {
                    return;
                }
                let same = (self.film.as_ref()).is_some_and(|f| f.path == film.path);
                self.film = Some(film);
                let wait = if same { SETTLE } else { Duration::ZERO };
                // (over, and nothing to send again until it is wanted)
                if !same || !matches!(self.on, On::Nothing) || self.send.is_some() {
                    self.send = Some(Instant::now() + wait);
                }
            }
            Order::Pause(paused) => {
                self.paused = paused;
                self.paused_at = Some(Instant::now());
                let place = self.now();
                self.put(place);
                (self.tell)(Told::Paused(paused));
                match &self.on {
                    On::Nothing if !paused && self.film.is_some() && self.send.is_none() => {
                        self.send = Some(Instant::now());
                    }
                    On::Nothing => {}
                    _ if paused => self.tv.ask(Ask::Pause),
                    _ => self.tv.ask(Ask::Play),
                }
            }
            Order::Seek(to, exact) => {
                let from = self.there.map_or(Some(self.now()), |g| g.from);
                self.going(from, to, OPENS);
                let wait = if exact { Duration::ZERO } else { REST };
                self.seek = Some(Instant::now() + wait);
            }
            Order::Speed(speed) => {
                let place = self.now();
                self.put(place);
                self.speed = speed.clamp(tv::SPEEDS.0, tv::SPEEDS.1);
                self.tv.ask(Ask::Speed(self.speed));
            }
            Order::Volume(percent) => {
                self.volume = Some(percent.min(100));
                self.volume_at = Some(Instant::now());
            }
            Order::Mute(muted) => {
                self.volume_at = Some(Instant::now());
                self.tv.ask(Ask::Mute(muted));
            }
            Order::Part(part) => self.part = part.filter(|(a, b)| b > a),
            Order::Again(again) => self.again = again,
        }
    }

    fn going(&mut self, from: Option<f64>, to: f64, within: Duration) {
        self.put(to);
        let until = Instant::now() + within;
        self.there = Some(Going { from, to, until });
    }

    fn put(&mut self, place: f64) {
        (self.place, self.placed) = (place.max(0.0), Instant::now());
    }

    /// Where it is at this moment.
    fn now(&self) -> f64 {
        let moves = !self.paused && !self.waits && !matches!(self.on, On::Nothing);
        match moves && self.there.is_none() {
            // (the TV says it about once a second)
            true => self.place + self.placed.elapsed().as_secs_f64().min(2.0) * self.speed,
            false => self.place,
        }
    }

    fn says(&mut self, says: Tell) -> Result<(), Over> {
        match says {
            Tell::Ready => {
                self.ready = true;
                self.given = self.given.map(|_| Instant::now());
                (self.tell)(Told::Ready);
            }
            Tell::Volume {
                level,
                muted,
                fixed,
            } => {
                let told = Told::Volume {
                    percent: (level * 100.0).round() as u8,
                    muted,
                    fixed,
                };
                match self.volume_at {
                    Some(_) => self.heard = Some(told),
                    None => (self.tell)(told),
                }
            }
            Tell::Now { does, at, .. } => return self.does(does, at),
            Tell::Refused => {
                let reached = self.door.as_ref().is_some_and(Door::reached);
                match (&self.on, &self.film) {
                    (On::Nothing, _) | (_, None) => {}
                    _ if !reached => return Err(Over::Unreachable),
                    (On::AsIs, Some(film)) => {
                        self.refused.insert(film.path.clone());
                        self.send = Some(Instant::now());
                    }
                    (On::Made(_), _) => return Err(Over::Refused),
                }
            }
            Tell::Taken => return Err(Over::Taken),
            Tell::Gone => return Err(Over::Gone),
        }
        Ok(())
    }

    fn does(&mut self, does: Does, at: f64) -> Result<(), Over> {
        let from = match &self.on {
            On::Nothing => return Ok(()),
            On::AsIs => 0.0,
            On::Made(part) => part.from,
        };
        let length = self.film.as_ref().map_or(0.0, |f| f.length);
        if does == Does::Ended {
            // (on its way to another place, or to the same film made another way)
            if self.seek.is_some() || self.send.is_some() {
                return Ok(());
            }
            self.on = On::Nothing;
            if self.place < length - SHORT {
                return Err(Over::Broken);
            }
            if self.again {
                self.put(0.0);
                self.send = Some(Instant::now());
                return Ok(());
            }
            self.put(length);
            self.paused = true;
            (self.tell)(Told::Ended);
            return Ok(());
        }
        let waits = does == Does::Waits;
        if waits != self.waits {
            self.waits = waits;
            (self.tell)(Told::Waits(waits));
        }
        let place = from + at;
        // (and when it fetches there, it has arrived once it plays)
        let old = |g: &Going| waits || !g.arrived(place);
        if self.seek.is_some() || self.send.is_some() || self.there.as_ref().is_some_and(old) {
            return Ok(());
        }
        self.there = None;
        self.put(place);
        (self.tell)(Told::Place(place));
        // (somebody has gone further with the TV's own remote)
        if let On::Made(part) = &self.on
            && !part.holds(place)
        {
            self.send = Some(Instant::now());
        }
        let old = self.paused_at.is_some_and(|at| at.elapsed() < OLD_WORD);
        let paused = does == Does::Paused;
        if !waits && !old && paused != self.paused {
            self.paused = paused;
            (self.tell)(Told::Paused(paused));
        }
        Ok(())
    }

    fn looked(&mut self, film: PathBuf, about: Option<About>) -> Result<(), Over> {
        self.looking.take_if(|(f, _)| *f == film);
        if self.film.as_ref().is_none_or(|f| f.path != film) {
            return Ok(());
        }
        self.about = Some((film, about.ok_or(Over::Broken)?));
        self.send = Some(Instant::now());
        Ok(())
    }

    fn made(&mut self, number: u64, how: Result<(), Fail>) -> Result<(), Over> {
        match (&self.on, how) {
            (On::Made(part), Err(_)) if part.number == number => Err(Over::Broken),
            _ => Ok(()),
        }
    }

    fn tick(&mut self) -> Result<(), Over> {
        let now = Instant::now();
        let due = |at: &mut Option<Instant>| at.take_if(|at| *at <= now).is_some();
        if due(&mut self.seek) {
            self.go();
        }
        if due(&mut self.send) {
            self.hand_over()?;
        }
        if let Some(percent) = self.volume.take() {
            self.tv.ask(Ask::Volume(f64::from(percent) / 100.0));
        }
        if self.volume_at.is_some_and(|at| at.elapsed() > OLD_WORD) {
            self.volume_at = None;
            if let Some(told) = self.heard.take() {
                (self.tell)(told);
            }
        }
        if let Some((from, to)) = self.part
            && self.there.is_none()
            && !matches!(self.on, On::Nothing)
            && !self.paused
            && self.now() >= to
        {
            self.order(Order::Seek(from, true));
        }
        let reached = self.door.as_ref().is_some_and(Door::reached);
        if reached {
            self.given = None;
        } else if self.ready && self.given.is_some_and(|at| at.elapsed() > FETCHES) {
            return Err(Over::Unreachable);
        }
        Ok(())
    }

    /// Takes the TV to the place wanted.
    fn go(&mut self) {
        let from = self.there.and_then(|g| g.from);
        match &self.on {
            _ if self.send.is_some() => {}
            On::Nothing if self.film.is_none() => {}
            On::AsIs => {
                self.tv.ask(Ask::Seek(self.place));
                self.going(from, self.place, OLD_PLACE);
            }
            On::Made(part) if part.holds(self.place) => {
                self.tv.ask(Ask::Seek((self.place - part.from).max(0.0)));
                // (what is there is not yet made: the piece may take a while)
                self.going(from, self.place, OPENS);
            }
            _ => self.send = Some(Instant::now()),
        }
    }

    /// Gives the TV the film, from where it is.
    fn hand_over(&mut self) -> Result<(), Over> {
        let Some(film) = self.film.clone() else {
            return Ok(());
        };
        let Some(about) = (self.about.as_ref()).filter(|(f, _)| *f == film.path) else {
            self.look(&film.path);
            return Ok(());
        };
        let about = about.1.clone();
        // (the last second has nothing to send)
        let at = self.now().min(film.length - 1.0).max(0.0);
        // (the old one's maker stops first)
        self.on = On::Nothing;
        if self.door.is_none() {
            let here = tv::facing(self.at).ok_or(Over::Gone)?;
            self.door = Door::open(here, self.at.ip()).ok();
        }
        let door = self.door.as_ref().ok_or(Over::Unreachable)?;
        door.clear();
        let words = match &film.subs {
            None => Some(None),
            Some(s) => (s.file.as_ref().filter(|_| s.track.is_none()))
                .and_then(|file| words::vtt(file, s.delay))
                .map(Some),
        };
        let whole = (plan::as_is(&film, &about, &self.model))
            .filter(|_| !self.refused.contains(&film.path))
            .zip(words);
        let load = match whole {
            Some((kind, words)) => {
                let end = (film.path.extension()).map_or("mp4".into(), |e| e.to_string_lossy());
                let name = match end.chars().all(|c| c.is_ascii_alphanumeric()) {
                    true => format!("film.{end}"),
                    false => "film".into(),
                };
                let subtitles = words.map(|text| {
                    let bytes = Arc::from(text.into_bytes());
                    door.put(Item::Bytes(bytes, "text/vtt"), "words.vtt")
                });
                self.on = On::AsIs;
                Load {
                    url: door.put(Item::File(film.path.clone(), kind), &name),
                    kind: kind.into(),
                    title: film.title,
                    at,
                    paused: self.paused,
                    subtitles,
                    length: None,
                }
            }
            None => {
                let part = make(&film, &about, at, &self.tools, &self.me)?;
                let load = Load {
                    url: door.put(Item::Made(part.made.clone()), pieces::LIST),
                    kind: serve::HLS.into(),
                    title: film.title,
                    at: 0.0,
                    paused: self.paused,
                    subtitles: None,
                    length: Some(part.made.length),
                };
                self.on = On::Made(part);
                load
            }
        };
        self.tv.ask(Ask::Load(load));
        if self.speed != 1.0 {
            self.tv.ask(Ask::Speed(self.speed));
        }
        self.going(None, at, OPENS);
        self.given = Some(Instant::now());
        (self.tell)(Told::Converting(matches!(self.on, On::Made(_))));
        Ok(())
    }

    /// Finds out what the film is made of; [`Run::looked`] goes on.
    fn look(&mut self, film: &Path) {
        if let Some((at, stop)) = &self.looking {
            if at == film {
                return;
            }
            stop.store(true, Ordering::Relaxed);
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.looking = Some((film.into(), stop.clone()));
        let (film, me, look) = (film.to_path_buf(), self.me.clone(), self.tools.look);
        let _ = (std::thread::Builder::new())
            .name("cast-look".into())
            .spawn(move || {
                let about = look(&film, &|| stop.load(Ordering::Relaxed));
                let _ = me.send(In::Looked(film, about));
            });
    }
}

/// Starts making `film` from `at` on.
fn make(film: &Film, about: &About, at: f64, tools: &Tools, me: &Sender<In>) -> Result<Part, Over> {
    static NUMBERS: AtomicU64 = AtomicU64::new(1);
    let number = NUMBERS.fetch_add(1, Ordering::Relaxed);
    let folder = Arc::new(Folder::new(&tools.cache, number).map_err(|_| Over::Broken)?);
    let rate = pieces::Rate::of(about.fps);
    let length = (film.length - at).max(1.0);
    let made = Arc::new(Made::new(folder.0.clone(), rate.piece(), length));
    let stop = Arc::new(AtomicBool::new(false));
    let job = Job {
        film: film.path.clone(),
        out: folder.0.join(pieces::LIST),
        from: (at > 0.0).then_some(at),
        to: None,
        kind: Kind::Tv { rate },
        sound: film.sound,
        sound_file: film.sound_file.clone(),
        sound_delay: film.sound_delay,
        subs: film.subs.clone(),
        turns: film.turns,
    };
    let (own, over, done, me, run) = (
        folder.clone(),
        stop.clone(),
        made.clone(),
        me.clone(),
        tools.make,
    );
    std::thread::Builder::new()
        .name("cast-make".into())
        .spawn(move || {
            let how = run(&job, &|| over.load(Ordering::Relaxed));
            done.end();
            let _ = me.send(In::Made(number, how));
            drop(own);
        })
        .map_err(|_| Over::Broken)?;
    Ok(Part {
        number,
        made,
        from: at,
        stop,
        _folder: folder,
    })
}

#[cfg(test)]
#[path = "show_tests.rs"]
mod tests;
