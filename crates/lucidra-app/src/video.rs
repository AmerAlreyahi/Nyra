// SPDX-License-Identifier: GPL-3.0-or-later
//! The video Player's state and logic in the app (docs/specs/video-player.md, ADR 0012): the
//! film shown, the engine (made on the first video open, dropped when the Player closes), the
//! chrome's auto-hide, the menus, the resume card, the error card, fullscreen and the sleep hold.
//!
//! Nothing here reads the disk or waits on mpv on the UI thread: the engine is made on a worker
//! thread, every engine call queues and returns, and frames reach the screen through the video
//! surface (`view::surface`), which uploads the newest one when iced draws.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{Stream, StreamExt};
use iced::widget::image::Handle;
use iced::{Point, Size, Subscription, Task, window};
use lucidra_core::settings::Settings;

use crate::hover::Hover;
use lucidra_platform::awake::Awake;
use lucidra_player::mpv;
use lucidra_player::mpv::video::VideoMpv;
use lucidra_player::{Frames, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions};

/// The chrome hides after this long without pointer movement (design spec §9.2).
pub const IDLE: Duration = Duration::from_millis(2000);
/// The floating player's card shows at most this many pictures a second: it is small, and each
/// picture costs an update, a view of the whole library and a redraw (review: film card cost).
pub const CARD_FPS: u32 = 24;
/// While the window is minimised nobody sees the picture: one a second keeps it current.
pub const HIDDEN_FPS: u32 = 1;
/// Pointer movement under this many px does not wake the chrome.
const MOVE_SLOP: f32 = 3.0;
/// Seek steps (s): ← / →, Shift, J / L (design spec §10.3).
pub const SEEK: f64 = 5.0;
pub const SEEK_FINE: f64 = 1.0;
pub const SEEK_LONG: f64 = 10.0;
/// Volume keys step (%).
pub const VOLUME_STEP: u8 = 5;
/// Speed: `[` / `]` step and the range (AC-VIDEO-6).
pub const SPEED_STEP: f64 = 0.25;
pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 4.0;
/// The speed menu's rows (the design's).
pub const SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// A film is offered to resume when it was left after this (s) and before this share of it.
pub const RESUME_FROM: f64 = 30.0;
pub const WATCHED: f64 = 0.95;
/// The resume card resumes by itself after this (AC-VIDEO-9).
pub const RESUME_AFTER: Duration = Duration::from_secs(8);
/// Two presses on the stage within this are a double-click (fullscreen).
const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How long the volume indicator stays after the last wheel notch.
// motion-lively: move to motion.rs
pub const VOLUME_NOTE_FOR: Duration = Duration::from_millis(1200);
/// At this width or narrower the end cluster folds into `⋯` (design `player/narrow`).
pub const NARROW: f32 = 760.0;
/// The subtitle's lift over the controls card (design spec §9.1: card + 16 over its 16 px edge),
/// and mpv's own place (`sub-pos` 100, its default) while the chrome is hidden.
pub const SUB_LIFT: f32 = 16.0 + 96.0 + 16.0;
const SUB_REST: u32 = 100;
/// A touchpad's scroll this many px is one wheel notch.
const WHEEL_NOTCH_PX: f32 = 40.0;
/// The most notches one wheel event counts (a broken device cannot overflow the volume or the
/// seek).
const MAX_NOTCHES: f32 = 100.0;
/// The error card's details for a file without a picture (mpv has no message for it).
pub const NO_PICTURE: &str = "the file has no video track (audio only)";
/// The CPU renderer's frame rate cap (it copies every frame it shows into an image).
// ponytail: ~12 fps of copied frames on the CPU renderer (no shader there); a CPU blit widget
// that draws the frame buffer without a copy would give it full rate.
pub const CPU_FRAME_EVERY: Duration = Duration::from_millis(80);

/// The menus that open upward from the controls card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Subtitles,
    Audio,
    Speed,
    /// The narrow window's `⋯` (the end cluster's items).
    More,
}

/// Why the error card shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// libmpv is not on this computer (what was tried).
    Missing(String),
    /// mpv would not start (its message).
    Start(String),
    /// The file cannot be played (mpv's message).
    Unplayable(String),
}

/// The resume card (AC-VIDEO-9): where the film was left, and when the card appeared (its
/// countdown starts once the first frame shows).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Resume {
    pub at: f64,
    pub since: Option<Instant>,
}

/// The engine, as a message can carry it.
#[derive(Clone)]
pub struct Engine(pub Arc<dyn VideoEngine>);

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

/// Player keys (`on_event` maps them; they act only with no dialog open).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    PlayPause,
    /// ← / → (`fine`: Shift, 1 s), never mirrored.
    Seek {
        forward: bool,
        fine: bool,
    },
    /// J / L.
    Jump {
        forward: bool,
    },
    Start,
    End,
    /// `,` / `.`.
    Frame {
        forward: bool,
    },
    Slower,
    Faster,
    NormalSpeed,
    VolumeUp,
    VolumeDown,
    Mute,
    SubtitleMenu,
    NextSubtitle,
    AudioMenu,
    Fullscreen,
    /// Enter: the resume card's Resume.
    Enter,
}

/// The chrome regions the pointer can rest on (`Msg::Over`; one bit each in `Video::over`).
pub mod region {
    pub const TOP: u8 = 0;
    pub const CARD: u8 = 1;
    pub const MENU: u8 = 2;
    pub const RESUME: u8 = 3;
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The engine was made for `generation` (or why not).
    Started(u64, Result<Engine, mpv::Error>),
    Engine(VideoEvent),
    Key(Key),
    PlayPause,
    /// The scrubber: a press or a drag moves (to a keyframe), and the gesture's end (exact).
    Seek(f32),
    SeekDone(f32),
    Hover(Option<f32>),
    Volume(u8),
    Mute,
    Menu(Menu),
    CloseMenu,
    Speed(f64),
    Audio(Option<i64>),
    Subtitle(Option<i64>),
    /// "Load file…": the dialog; what it picked.
    LoadSubtitle,
    SubtitlePicked(Option<PathBuf>),
    Fullscreen,
    /// × (the controls card, the floating player): stop, the place remembered, the Player gone.
    Close,
    /// Back, ⌄, Esc: the expanded Player collapses into the floating player's card (AC-FP-3).
    Collapse,
    /// The card's picture, ⌃, Ctrl+Shift+P: the Player expands over the window again.
    Expand,

    /// The pointer moved (window coordinates).
    Moved(Point),
    /// The pointer entered / left one of the chrome's regions (it never hides then).
    Over(u8, bool),
    Beat(Instant),
    /// The resume card.
    Resume,
    StartOver,
    /// The error card.
    Details,
    Retry,
    /// A press on the stage (two close together: fullscreen).
    StagePress,
    /// The stage's size (logical px): the narrow layout and the subtitle lift.
    Viewport(Size),
    /// The wheel over the stage (a widget did not take it): seeks 5 s a notch, Ctrl 1 s
    /// (AC-VIDEO-4); up is forward, never mirrored.
    Wheel(iced::mouse::ScrollDelta),
    /// The keyboard's modifiers (the wheel's Ctrl).
    Modifiers(iced::keyboard::Modifiers),
}

/// What an update asks of the app beyond its task.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    /// Save the settings (volume, a resume position).
    pub save: bool,
}

pub struct Video {
    /// A film is open: it is the current media (expanded over the window, or in the floating
    /// player's picture card while the library is browsed: `mini`).
    pub shown: bool,
    /// The film is collapsed into the floating player's picture card (docs/specs/
    /// floating-player.md AC-FP-3): it keeps playing, the library shows round it.
    pub mini: bool,
    /// The Up next / Info panel is open over the Player (the chrome never hides then).
    pub panel: bool,
    /// The window is minimised (nobody sees the picture: frames are held back).
    pub hidden: bool,
    pub path: Option<PathBuf>,
    engine: Option<Arc<dyn VideoEngine>>,
    /// Where the engine's frames arrive (the video surface draws them).
    pub frames: Option<Arc<Frames>>,
    /// The engine is being made (on a worker thread).
    pub starting: bool,
    /// The engine's generation (its event channel's id; older events are dropped).
    generation: u64,
    /// A load waiting for the engine: (start, paused).
    pending: Option<(f64, bool)>,
    /// The film is open in the engine (from `Loaded` to a failure or the close).
    pub loaded: bool,
    pub paused: bool,
    pub ended: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub speed: f64,
    pub tracks: Vec<Track>,
    /// Each track's menu label (in `tracks`' order).
    pub labels: Vec<String>,
    pub chrome: bool,
    pub(crate) last_move: Instant,
    last_at: Option<Point>,
    pub over: Hover,
    /// The app holds the chrome up: a context menu is open, keyboard focus is on a chrome
    /// control (AC-UXF-1; set by the app after each update, as `dialog`).
    pub held: bool,
    pub menu: Option<Menu>,
    pub fullscreen: bool,
    pub resume: Option<Resume>,
    pub failure: Option<Failure>,
    pub details: bool,
    /// A scrubber drag is under way (positions from mpv do not move the handle then).
    pub scrubbing: bool,
    pub hover: Option<f32>,
    pub viewport: Size,
    window: Option<window::Id>,
    last_press: Option<Instant>,
    /// Whether a click that may become a double click had paused the film (AC-UXF-5): the
    /// second click puts it back.
    paused_before_press: bool,
    /// What a first click of a possible double click took away (AC-UXF-5): the ended state or the
    /// resume card, and the place. The second click puts them back.
    before_press: Option<(bool, Option<Resume>, f64)>,
    /// The volume indicator: when the wheel last changed the volume (AC-UXF-5).
    // ponytail: appears and goes without a fade; motion-lively animates it.
    pub volume_note: Option<Instant>,
    /// This film's remembered tracks and speed are applied (once, when its tracks arrive).
    prefs_done: bool,
    /// The sleep hold while playing (AC-VIDEO-11).
    awake: Option<Awake>,
    /// The OS refused the hold: not asked again until playback stops and starts again.
    awake_refused: bool,
    /// A dialog (`?`, Settings) is over the Player: the chrome stays (AC-VIDEO-3).
    pub dialog: bool,
    /// Subtitle files dropped before the film loaded: added once it has (AC-VIDEO-7).
    queued_subtitles: Vec<PathBuf>,
    /// The wheel's Ctrl, and the pixels of a touchpad's scroll not yet a notch.
    modifiers: iced::keyboard::Modifiers,
    wheel_px: f32,
    /// The CPU renderer (no shader widget): the newest frame as an image, at most
    /// [`CPU_FRAME_EVERY`] apart, and which frame it is.
    pub cpu_frame: Option<Handle>,
    cpu_seen: lucidra_player::video::Seen,
    cpu_at: Option<Instant>,
    cpu_stale: bool,
    /// The subtitle place last asked of mpv (`sub-pos`).
    sub_pos: u32,
    /// Goldens only: a still drawn where the live surface would be (the CPU renderer cannot run
    /// the surface's shader).
    pub still: Option<Handle>,
}

impl Default for Video {
    fn default() -> Self {
        Video {
            shown: false,
            mini: false,
            panel: false,
            hidden: false,
            path: None,
            engine: None,
            frames: None,
            starting: false,
            generation: 0,
            pending: None,
            loaded: false,
            paused: false,
            ended: false,
            position: 0.0,
            duration: None,
            speed: 1.0,
            tracks: Vec::new(),
            labels: Vec::new(),
            chrome: true,
            last_move: Instant::now(),
            last_at: None,
            over: Hover::default(),
            held: false,
            menu: None,
            fullscreen: false,
            resume: None,
            failure: None,
            details: false,
            scrubbing: false,
            hover: None,
            viewport: Size::new(1280.0, 800.0),
            window: None,
            last_press: None,
            paused_before_press: false,
            before_press: None,
            volume_note: None,
            prefs_done: false,
            awake: None,
            awake_refused: false,
            dialog: false,
            queued_subtitles: Vec::new(),
            modifiers: iced::keyboard::Modifiers::empty(),
            wheel_px: 0.0,
            cpu_frame: None,
            cpu_seen: lucidra_player::video::Seen::default(),
            cpu_at: None,
            cpu_stale: false,
            sub_pos: SUB_REST,
            still: None,
        }
    }
}

/// The engine's events for the subscription to pick up: (generation, receiver).
static EVENTS: Mutex<Option<(u64, mpsc::UnboundedReceiver<VideoEvent>)>> = Mutex::new(None);

/// The engine's options from the settings.
pub fn options(s: &Settings) -> VideoOptions {
    VideoOptions {
        hwdec: s.player.hwdec,
        volume: s.player.volume(),
        muted: s.player.muted,
        audio_out: None,
    }
}

/// The path as the resume list keys it: the path itself when it is Unicode; else its bytes
/// in hex after a `raw:` mark (lossless: two non-UTF-8 names never share a key).
fn key(path: &Path) -> String {
    match path.to_str() {
        Some(s) => s.to_string(),
        None => {
            let bytes = path.as_os_str().as_encoded_bytes();
            let mut out = String::with_capacity(4 + bytes.len() * 2);
            out.push_str("raw:");
            for b in bytes {
                out.push_str(&format!("{b:02x}"));
            }
            out
        }
    }
}

impl Video {
    /// The film's name without its extension (the controls card's title).
    // ponytail: the file's name; mpv's `media-title` (the container's title tag) once the
    // library reads video metadata
    pub fn title(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// The tracks of a kind, in mpv's order.
    pub fn tracks_of(&self, kind: TrackKind) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.kind == kind)
    }

    /// A subtitle track is on.
    pub fn subtitles_on(&self) -> bool {
        self.tracks_of(TrackKind::Subtitle).any(|t| t.selected)
    }

    /// Something can be played (no error, loaded).
    pub fn playable(&self) -> bool {
        self.failure.is_none() && self.loaded
    }

    pub fn playing(&self) -> bool {
        self.playable() && !self.paused && !self.ended
    }

    /// The narrow layout (`⋯`).
    pub fn narrow(&self) -> bool {
        self.viewport.width <= NARROW
    }

    /// The window was minimised (`true`) or shown again: the picture rate follows.
    pub fn set_hidden(&mut self, hidden: bool) {
        self.hidden = hidden;
        self.sync();
    }

    /// How many pictures a second the engine publishes (`None`: all of them).
    pub fn max_rate(&self) -> Option<u32> {
        match (self.hidden, self.mini) {
            (true, _) => Some(HIDDEN_FPS),
            (false, true) => Some(CARD_FPS),
            (false, false) => None,
        }
    }

    /// The expanded Player covers the window (a film is open and not collapsed into the card).
    pub fn covers(&self) -> bool {
        self.shown && !self.mini
    }

    /// The chrome may hide by itself now (design spec §9.2).
    pub fn may_hide(&self) -> bool {
        self.covers()
            && !self.panel
            && self.chrome
            && self.playing()
            && !self.over.any()
            && !self.held
            && self.menu.is_none()
            && self.resume.is_none()
            && !self.scrubbing
            && !self.dialog
    }

    /// The resume card is on screen (it shows once the film loaded: the engine is there);
    /// before that, Enter and Esc do not act on it (the saved place must not be lost).
    pub fn resume_shown(&self) -> bool {
        self.resume.is_some() && self.loaded && self.failure.is_none()
    }

    /// A dialog opened or closed over the Player: the chrome stays while it is open, and its
    /// idle clock starts again when it closes.
    pub fn set_dialog(&mut self, open: bool) {
        if self.dialog != open {
            self.dialog = open;
            self.show_chrome();
        }
    }

    /// A beat is needed: the chrome may hide, or the resume card counts down.
    pub fn needs_beat(&self) -> bool {
        self.may_hide()
            || (self.covers() && self.volume_note.is_some())
            || (self.covers() && self.resume.is_some_and(|r| r.since.is_some()))
    }

    /// The window opened: fullscreen acts on it.
    pub fn opened_window(&mut self, id: window::Id) {
        self.window = Some(id);
    }

    /// The engine's events and the beat, while they can happen.
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.engine.is_some() || self.starting)
            .then(|| Subscription::run_with(self.generation, events).map(Msg::Engine))
    }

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
        let resume = settings
            .video
            .resume_at(&key(&path))
            .filter(|r| *r >= RESUME_FROM)
            .filter(|_| at.is_none());
        *self = Video {
            shown: true,
            path: Some(path),
            engine: self.engine.take(),
            frames: self.frames.take(),
            starting: self.starting,
            generation: self.generation,
            fullscreen: self.fullscreen,
            window: self.window,
            viewport: self.viewport,
            awake: self.awake.take(),
            awake_refused: self.awake_refused,
            dialog: self.dialog,
            hidden: self.hidden,
            modifiers: self.modifiers,
            resume: resume.map(|at| Resume { at, since: None }),
            ..Video::default()
        };
        // (with the card: the first frame, paused; else from the start (or `at`), playing)
        let paused = self.resume.is_some();
        let task = self.load(at.unwrap_or(0.0).max(0.0), paused, settings);
        self.sync();
        (task, fx)
    }

    /// Loads the film into the engine, or makes the engine first.
    fn load(&mut self, start: f64, paused: bool, settings: &Settings) -> Task<Msg> {
        self.loaded = false;
        self.prefs_done = false;
        self.failure = None;
        match (&self.engine, &self.path) {
            (Some(e), Some(p)) => {
                e.load(p, start, paused);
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
    fn start_engine(&mut self, settings: &Settings) -> Task<Msg> {
        if self.starting {
            return Task::none();
        }
        self.starting = true;
        self.generation += 1;
        let generation = self.generation;
        let (to, from) = mpsc::unbounded();
        *EVENTS.lock().unwrap_or_else(|e| e.into_inner()) = Some((generation, from));
        let options = options(settings);
        Task::perform(
            blocking(move || {
                VideoMpv::new(&options, move |e| {
                    let _ = to.unbounded_send(e);
                })
                .map(|m| Engine(Arc::new(m) as Arc<dyn VideoEngine>))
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
        self.frames = Some(engine.frames());
        self.engine = Some(engine);
        self.starting = false;
        if let (Some((start, paused)), Some(e), Some(p)) =
            (self.pending.take(), &self.engine, &self.path)
        {
            e.load(p, start, paused);
        }
        let _ = settings;
        self.sync();
    }

    /// Remembers where the film was left (AC-VIDEO-9): part-way → its position; watched → none.
    fn leave(&mut self, settings: &mut Settings, fx: &mut Effects) {
        let (Some(path), true) = (&self.path, self.shown) else {
            return;
        };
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
        let task = match self.fullscreen {
            true => self.set_fullscreen(false),
            false => Task::none(),
        };
        if let Some(e) = &self.engine {
            e.stop();
        }
        let (window, dialog, modifiers) = (self.window, self.dialog, self.modifiers);
        // (a new generation: events still on their way from the dropped engine are ignored)
        let generation = self.generation + 1;
        *self = Video {
            window,
            dialog,
            modifiers,
            hidden: self.hidden,
            generation,
            ..Video::default()
        };
        (task, fx)
    }

    /// The app is closing: the position remembered (the engine goes with the process).
    pub fn remember(&mut self, settings: &mut Settings) -> bool {
        let mut fx = Effects::default();
        self.leave(settings, &mut fx);
        fx.save
    }

    /// Esc (AC-VIDEO-11, AC-FP-9): a menu, the resume card (as Resume), fullscreen, then the
    /// expanded Player collapses into the floating player's card (the film keeps playing; ×
    /// stops it).
    pub fn escape(&mut self, settings: &mut Settings) -> (Task<Msg>, Effects) {
        if self.menu.is_some() {
            self.menu = None;
        } else if self.resume_shown() {
            return self.update(Msg::Resume, settings);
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
        self.menu.is_some() || self.resume_shown() || self.fullscreen
    }

    fn set_fullscreen(&mut self, on: bool) -> Task<Msg> {
        self.fullscreen = on;
        let mode = match on {
            true => window::Mode::Fullscreen,
            false => window::Mode::Windowed,
        };
        match self.window {
            Some(id) => window::set_mode(id, mode),
            None => window::oldest().and_then(move |id| window::set_mode(id, mode)),
        }
    }

    pub fn update(&mut self, msg: Msg, settings: &mut Settings) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        let had = (self.menu.is_some(), self.resume.is_some());
        // a click, key, scrub or menu action restarts the idle clock (AC-UXF-1)
        if !matches!(
            msg,
            Msg::Started(..)
                | Msg::Engine(_)
                | Msg::Beat(_)
                | Msg::Moved(_)
                | Msg::Viewport(_)
                | Msg::Modifiers(_)
        ) {
            self.last_move = Instant::now();
        }
        let task = self.step(msg, settings, &mut fx);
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

    /// What follows the state after every message: the sleep hold, the positions wanted,
    /// the subtitle lift.
    fn sync(&mut self) {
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
    fn sub_lift(&self) -> u32 {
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

    fn step(&mut self, msg: Msg, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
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
            Msg::Hover(at) => self.hover = at,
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
                self.scrubbing = false;
                self.over.clear();
                self.mini = true;
                if self.fullscreen {
                    return self.set_fullscreen(false);
                }
            }
            Msg::Expand => {
                self.mini = false;
                self.show_chrome();
            }
            Msg::Moved(at) => self.moved(at),
            Msg::Over(region, over) => self.over.set(region, over),
            Msg::Beat(now) => self.beat(now),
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
    fn cpu_frame(&mut self, force: bool) {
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

    fn engine_event(&mut self, e: VideoEvent, settings: &mut Settings, fx: &mut Effects) {
        match e {
            VideoEvent::Loaded { path, duration } => {
                if self.path.as_deref() != Some(path.as_path()) {
                    return;
                }
                self.loaded = true;
                self.ended = false;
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
            VideoEvent::Position(t) => {
                if !self.scrubbing {
                    self.position = t;
                }
            }
            VideoEvent::Paused(p) => {
                self.paused = p;
                if !p {
                    self.ended = false;
                }
                if p && self.cpu_stale {
                    self.cpu_frame(true);
                }
            }
            VideoEvent::Speed(s) => self.speed = s,
            VideoEvent::Tracks(t) => {
                self.tracks = t;
                self.relabel();
                self.no_picture();
                self.apply_prefs(settings);
            }
            VideoEvent::Ended => {
                self.ended = true;
                self.position = self.duration.unwrap_or(self.position);
                self.chrome = true;
                if self.cpu_stale {
                    self.cpu_frame(true);
                }
            }
            VideoEvent::Failed { path, message } => {
                if self.path.as_deref() == Some(path.as_path()) {
                    self.loaded = false;
                    self.failure = Some(Failure::Unplayable(message));
                    self.resume = None;
                    self.menu = None;
                    self.chrome = true;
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
    fn no_picture(&mut self) {
        let audio_only = self.loaded
            && self.failure.is_none()
            && !self.tracks.is_empty()
            && !self.tracks.iter().any(|t| t.kind == TrackKind::Video);
        if audio_only {
            self.failure = Some(Failure::Unplayable(NO_PICTURE.into()));
            self.loaded = false;
            self.resume = None;
            self.menu = None;
            self.chrome = true;
            if let Some(e) = &self.engine {
                e.stop();
            }
        }
    }

    /// The language code of the track `id` of `kind` (empty when it has none).
    fn lang_of(&self, kind: TrackKind, id: Option<i64>) -> String {
        id.and_then(|id| self.tracks_of(kind).find(|t| t.id == id))
            .and_then(|t| t.lang.clone())
            .unwrap_or_default()
    }

    /// The remembered subtitle / audio language and speed meet a new film, once, when its
    /// tracks are known (AC-UXF-5). The engine is told directly: nothing is saved again.
    fn apply_prefs(&mut self, settings: &Settings) {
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
        let want = match p.subtitles {
            false => None,
            true => subs
                .iter()
                .find(|t| !p.sub_lang.is_empty() && t.lang.as_deref() == Some(p.sub_lang.as_str()))
                .or(subs.first())
                .map(|t| t.id),
        };
        let shown = subs.iter().find(|t| t.selected).map(|t| t.id);
        if want != shown && !(want.is_none() && subs.is_empty()) {
            e.set_subtitle(want);
        }
        // audio: the preferred language when the film has it
        if !p.audio_lang.is_empty()
            && let Some(t) = self
                .tracks_of(TrackKind::Audio)
                .find(|t| t.lang.as_deref() == Some(p.audio_lang.as_str()))
            && !t.selected
        {
            e.set_audio(Some(t.id));
        }
        self.apply_speed(&e, settings);
    }

    fn apply_speed(&mut self, e: &Arc<dyn VideoEngine>, settings: &Settings) {
        let p = &settings.video;
        if (p.speed - self.speed).abs() > f64::EPSILON {
            self.speed = p.speed;
            e.set_speed(p.speed);
        }
    }

    fn play_pause(&mut self) {
        let Some(e) = &self.engine else {
            return;
        };
        if !self.playable() {
            return;
        }
        self.resume = None;
        if self.ended {
            // Replay
            self.ended = false;
            self.position = 0.0;
            e.seek(0.0, true);
            e.set_paused(false);
        } else {
            e.set_paused(!self.paused);
        }
    }

    fn seek_to(&mut self, to: f64, exact: bool) {
        if !self.playable() {
            return;
        }
        let to = match self.duration {
            Some(d) => to.clamp(0.0, d),
            None => to.max(0.0),
        };
        self.position = to;
        // a seek back from the end: no longer ended (Space plays on from there, not from 0)
        if self.duration.is_none_or(|d| to < d) {
            self.ended = false;
        }
        if let Some(e) = &self.engine {
            e.seek(to, exact);
        }
    }

    fn key(&mut self, key: Key, settings: &mut Settings, fx: &mut Effects) -> Task<Msg> {
        let msg = match key {
            Key::PlayPause => Msg::PlayPause,
            Key::Seek { forward, fine } => {
                let by = if fine { SEEK_FINE } else { SEEK };
                let to = self.position + if forward { by } else { -by };
                self.seek_to(to, true);
                return Task::none();
            }
            Key::Jump { forward } => {
                let to = self.position + if forward { SEEK_LONG } else { -SEEK_LONG };
                self.seek_to(to, true);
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

    fn show_chrome(&mut self) {
        self.chrome = true;
        self.last_move = Instant::now();
    }

    fn moved(&mut self, at: Point) {
        let far = self.last_at.is_none_or(|p| p.distance(at) > MOVE_SLOP);
        self.last_at = Some(at);
        if far {
            self.show_chrome();
        }
    }

    fn beat(&mut self, now: Instant) {
        if self
            .volume_note
            .is_some_and(|at| now.saturating_duration_since(at) >= VOLUME_NOTE_FOR)
        {
            self.volume_note = None;
        }
        if self.may_hide() && now.saturating_duration_since(self.last_move) >= IDLE {
            self.chrome = false;
            self.hover = None;
        }
        if let Some(Resume {
            since: Some(since), ..
        }) = self.resume
            && now.saturating_duration_since(since) >= RESUME_AFTER
            && let Some(r) = self.resume.take()
            && let Some(e) = &self.engine
        {
            self.position = r.at;
            e.seek(r.at, true);
            e.set_paused(false);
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

    /// The tracks' menu labels again (the tracks changed, or the language did).
    pub fn relabel(&mut self) {
        let s = crate::i18n::s();
        self.labels = self.tracks.iter().map(|t| label(t, s)).collect();
    }

    /// The idle clock, for tests.
    #[cfg(test)]
    fn idle_since(&mut self, t: Instant) {
        self.last_move = t;
    }
}

/// A track's menu label: its title, else its language (by its own name, the same in every UI
/// language), else "Track n"; audio adds its channel layout (`5.1`).
pub fn label(t: &Track, s: &crate::i18n::Strings) -> String {
    let lang = t
        .lang
        .as_deref()
        .map(|l| endonym(l).unwrap_or(l).to_string());
    // (mpv titles an external file by its file name: its language reads better)
    let title = t
        .title
        .as_ref()
        .filter(|_| !(t.external && t.lang.is_some()));
    let mut out = match (title, lang) {
        (Some(title), Some(lang)) if !title.contains(&lang) => format!("{title} · {lang}"),
        (Some(title), _) => title.clone(),
        (None, Some(lang)) => lang,
        (None, None) => crate::i18n::fmt(s.p_track, &[&t.id]),
    };
    if t.kind == TrackKind::Audio
        && let Some(layout) = t.channels.and_then(channels)
    {
        out = format!("{out} · {layout}");
    }
    out
}

/// A channel count as a layout (`2.0`, `5.1`).
fn channels(n: i64) -> Option<&'static str> {
    Some(match n {
        1 => "1.0",
        2 => "2.0",
        3 => "2.1",
        6 => "5.1",
        8 => "7.1",
        _ => return None,
    })
}

/// A language's name in itself for its ISO 639 code (the common ones; others show their code).
fn endonym(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "en" | "eng" => "English",
        "ar" | "ara" => "العربية",
        "fr" | "fre" | "fra" => "Français",
        "de" | "ger" | "deu" => "Deutsch",
        "es" | "spa" => "Español",
        "it" | "ita" => "Italiano",
        "pt" | "por" => "Português",
        "nl" | "dut" | "nld" => "Nederlands",
        "ru" | "rus" => "Русский",
        "tr" | "tur" => "Türkçe",
        "fa" | "per" | "fas" => "فارسی",
        "ur" | "urd" => "اردو",
        "he" | "heb" => "עברית",
        "hi" | "hin" => "हिन्दी",
        "ja" | "jpn" => "日本語",
        "ko" | "kor" => "한국어",
        "zh" | "chi" | "zho" => "中文",
        _ => return None,
    })
}

/// A speed on the 0.25 grid, within the range.
fn round_speed(s: f64) -> f64 {
    ((s / SPEED_STEP).round() * SPEED_STEP).clamp(SPEED_MIN, SPEED_MAX)
}

/// The Player's keys and the pointer, while it is shown (a plain `fn`: `listen_with` keys its
/// subscription by it). Keys a widget took are not the Player's; ←/→ with Alt are the shell's.
pub fn on_event(event: iced::Event, status: iced::event::Status, _: window::Id) -> Option<Msg> {
    use iced::keyboard::{self, Key as K, key::Named};
    let free = status == iced::event::Status::Ignored;
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) if free => {
            let plain = modifiers.is_empty();
            let shift = modifiers == keyboard::Modifiers::SHIFT;
            let k = match key.as_ref() {
                K::Named(Named::Space) if plain => Key::PlayPause,
                K::Named(Named::ArrowLeft | Named::ArrowRight) if plain || shift => Key::Seek {
                    forward: matches!(key.as_ref(), K::Named(Named::ArrowRight)),
                    fine: shift,
                },
                K::Named(Named::ArrowUp) if plain => Key::VolumeUp,
                K::Named(Named::ArrowDown) if plain => Key::VolumeDown,
                K::Named(Named::F11) if plain => Key::Fullscreen,
                K::Named(Named::Home) if plain => Key::Start,
                K::Named(Named::End) if plain => Key::End,
                K::Named(Named::Enter) if plain => Key::Enter,
                K::Character(c)
                    if !modifiers.command() && !modifiers.control() && !modifiers.alt() =>
                {
                    match c.to_lowercase().as_str() {
                        "k" => Key::PlayPause,
                        "j" => Key::Jump { forward: false },
                        "l" => Key::Jump { forward: true },
                        "," => Key::Frame { forward: false },
                        "." => Key::Frame { forward: true },
                        "[" => Key::Slower,
                        "]" => Key::Faster,
                        "\\" => Key::NormalSpeed,
                        "m" => Key::Mute,
                        "c" => Key::SubtitleMenu,
                        "v" => Key::NextSubtitle,
                        "a" => Key::AudioMenu,
                        "f" => Key::Fullscreen,
                        _ => return None,
                    }
                }
                _ => return None,
            };
            Some(Msg::Key(k))
        }
        iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Msg::Modifiers(m)),
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Msg::Moved(position))
        }
        // (the scrubber, the volume slider and a long menu take their own wheel)
        iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) if free => {
            Some(Msg::Wheel(delta))
        }
        _ => None,
    }
}

/// The system's open dialog for a subtitle file (Load file…).
fn pick_subtitle() -> Task<Msg> {
    let s = crate::i18n::s();
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(s.p_load_subtitle)
        .add_filter(
            s.p_subtitle_files,
            lucidra_player::video::SUBTITLE_EXTENSIONS,
        );
    Task::perform(
        async move { dialog.pick_file().await.map(|h| h.path().to_path_buf()) },
        Msg::SubtitlePicked,
    )
}

fn events(generation: &u64) -> impl Stream<Item = VideoEvent> + use<> {
    let mut slot = EVENTS.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((g, rx)) if g == *generation => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}

/// Runs `f` on a thread of its own once awaited (making the engine blocks for its start-up).
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (to, from) = oneshot::channel();
    std::thread::Builder::new()
        .name("lucidra-video-job".into())
        .spawn(move || {
            let _ = to.send(f());
        })
        .ok()?;
    from.await.ok()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    /// A recording engine (no mpv): what the Player asked of it.
    #[derive(Default)]
    pub struct Fake {
        pub calls: StdMutex<Vec<String>>,
        frames: Arc<Frames>,
        /// What `want_position` was told last.
        pub wanted: std::sync::atomic::AtomicBool,
    }

    impl Fake {
        fn log(&self, s: String) {
            self.calls.lock().unwrap().push(s);
        }
        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.calls.lock().unwrap())
        }
    }

    impl VideoEngine for Fake {
        fn load(&self, path: &Path, start: f64, paused: bool) {
            self.log(format!(
                "load {} {start} {paused}",
                path.file_name().unwrap().to_string_lossy()
            ));
        }
        fn set_paused(&self, paused: bool) {
            self.log(format!("pause {paused}"));
        }
        fn seek(&self, secs: f64, exact: bool) {
            self.log(format!("seek {secs} {exact}"));
        }
        fn frame_step(&self, forward: bool) {
            self.log(format!("step {forward}"));
        }
        fn set_speed(&self, speed: f64) {
            self.log(format!("speed {speed}"));
        }
        fn set_volume(&self, percent: u8) {
            self.log(format!("volume {percent}"));
        }
        fn set_muted(&self, muted: bool) {
            self.log(format!("mute {muted}"));
        }
        fn set_audio(&self, id: Option<i64>) {
            self.log(format!("aid {id:?}"));
        }
        fn set_subtitle(&self, id: Option<i64>) {
            self.log(format!("sid {id:?}"));
        }
        fn add_subtitle(&self, path: &Path) {
            self.log(format!(
                "sub-add {}",
                path.file_name().unwrap().to_string_lossy()
            ));
        }
        fn set_hwdec(&self, on: bool) {
            self.log(format!("hwdec {on}"));
        }
        fn set_subtitle_position(&self, percent: u32) {
            self.log(format!("sub-pos {percent}"));
        }
        fn want_position(&self, wanted: bool) {
            self.wanted
                .store(wanted, std::sync::atomic::Ordering::Relaxed);
        }
        fn stop(&self) {
            self.log("stop".into());
        }
        fn frames(&self) -> Arc<Frames> {
            self.frames.clone()
        }
    }

    /// A Player showing `name`, loaded and playing on a fake engine of `secs`.
    pub fn playing(name: &str, secs: f64, settings: &mut Settings) -> (Video, Arc<Fake>) {
        let mut v = Video::default();
        let fake = Arc::new(Fake::default());
        let _ = v.open(PathBuf::from(format!("/films/{name}")), settings);
        v.engine_ready(fake.clone(), settings);
        let path = v.path.clone().unwrap();
        send(
            &mut v,
            Msg::Engine(VideoEvent::Loaded {
                path,
                duration: Some(secs),
            }),
            settings,
        );
        let paused = v.resume.is_some();
        send(&mut v, Msg::Engine(VideoEvent::Paused(paused)), settings);
        fake.take();
        (v, fake)
    }

    pub fn send(v: &mut Video, msg: Msg, settings: &mut Settings) -> Effects {
        v.update(msg, settings).1
    }

    fn calls(f: &Fake) -> Vec<String> {
        f.take()
            .into_iter()
            .filter(|c| !c.starts_with("sub-pos"))
            .collect()
    }

    #[test]
    fn ac_video_1_open_loads_the_film_playing_and_makes_the_engine_once() {
        let mut s = Settings::default();
        let mut v = Video::default();
        let (_, fx) = v.open(PathBuf::from("/films/a.mkv"), &mut s);
        assert!(v.shown && v.starting && !fx.save);
        assert!(v.engine.is_none(), "made on a worker thread, not here");
        let fake = Arc::new(Fake::default());
        v.engine_ready(fake.clone(), &s);
        assert_eq!(calls(&fake), ["load a.mkv 0 false"]);
        // a second film replaces it on the same engine
        let _ = v.open(PathBuf::from("/films/b.mkv"), &mut s);
        assert!(!v.starting);
        assert_eq!(calls(&fake), ["load b.mkv 0 false"]);
    }

    #[test]
    fn ac_video_2_a_stale_engine_and_stale_events_are_dropped() {
        let mut s = Settings::default();
        let (mut v, _fake) = playing("a.mkv", 100.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Loaded {
                path: "/films/old.mkv".into(),
                duration: Some(5.0),
            }),
            &mut s,
        );
        assert_eq!(v.duration, Some(100.0), "another file's Loaded is ignored");
        let g = v.generation;
        let _ = v.close(&mut s);
        assert!(
            v.engine.is_none() && v.frames.is_none(),
            "closing drops the engine"
        );
        assert!(v.generation > g);
        let late = Arc::new(Fake::default());
        send(&mut v, Msg::Started(g, Ok(Engine(late))), &mut s);
        assert!(
            v.engine.is_none(),
            "an engine made for a closed Player is dropped"
        );
    }

    #[test]
    fn ac_video_3_the_chrome_hides_after_idle_but_not_while_paused_over_or_in_a_menu() {
        let mut s = Settings::default();
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        assert!(v.chrome && v.may_hide());
        let t0 = Instant::now();
        v.idle_since(t0);
        send(&mut v, Msg::Beat(t0 + Duration::from_millis(1900)), &mut s);
        assert!(v.chrome);
        send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
        assert!(!v.chrome, "hidden after 2 s");
        assert!(!v.needs_beat(), "no clock while hidden");
        // a 2 px move does not wake it; a 10 px one does
        send(&mut v, Msg::Moved(Point::new(100.0, 100.0)), &mut s);
        v.chrome = false;
        send(&mut v, Msg::Moved(Point::new(102.0, 100.0)), &mut s);
        assert!(!v.chrome);
        send(&mut v, Msg::Moved(Point::new(112.0, 100.0)), &mut s);
        assert!(v.chrome);
        for hold in [
            Msg::Engine(VideoEvent::Paused(true)),
            Msg::Over(region::CARD, true),
            Msg::Menu(Menu::Speed),
        ] {
            let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
            send(&mut v, hold, &mut s);
            v.idle_since(t0);
            send(&mut v, Msg::Beat(t0 + IDLE * 3), &mut s);
            assert!(v.chrome);
        }
        // a menu picked under the pointer: its hover goes with it, the chrome may hide again
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Menu(Menu::Speed), &mut s);
        send(&mut v, Msg::Over(region::MENU, true), &mut s);
        send(&mut v, Msg::Speed(2.0), &mut s);
        assert!(!v.over.any() && v.may_hide());
        // while scrubbing, at the end, and over the error card it stays too
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Seek(10.0), &mut s);
        assert!(!v.may_hide());
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        assert!(!v.may_hide());
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Failed {
                path: "/films/a.mkv".into(),
                message: "x".into(),
            }),
            &mut s,
        );
        assert!(!v.may_hide());
    }

    /// AC-UXF-1: the video chrome stays while any region is hovered or a context menu / focus
    /// holds it; a click, key or leaving a region restarts the idle clock.
    #[test]
    fn ac_uxf_1_the_video_chrome_stays_while_used() {
        let mut s = Settings::default();
        let t0 = Instant::now();
        // two regions: leaving one while on the other keeps it
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Over(region::TOP, true), &mut s);
        send(&mut v, Msg::Over(region::CARD, true), &mut s);
        send(&mut v, Msg::Over(region::TOP, false), &mut s);
        assert!(!v.may_hide());
        send(&mut v, Msg::Over(region::CARD, false), &mut s);
        assert!(v.may_hide());
        // a context menu / keyboard focus (set by the app) holds it
        v.held = true;
        assert!(!v.may_hide());
        v.held = false;
        // leaving a card restarts the clock: no hide on the very next beat
        v.idle_since(t0 - IDLE * 3);
        send(&mut v, Msg::Over(region::CARD, false), &mut s);
        send(&mut v, Msg::Beat(Instant::now()), &mut s);
        assert!(v.chrome, "the exit was activity");
        // a key (volume, seek) and a menu pick restart it
        for msg in [
            Msg::Key(Key::VolumeUp),
            Msg::Key(Key::Seek {
                forward: true,
                fine: false,
            }),
            Msg::Speed(1.5),
            Msg::StagePress,
        ] {
            let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
            v.idle_since(t0 - IDLE * 3);
            send(&mut v, msg.clone(), &mut s);
            send(&mut v, Msg::Beat(Instant::now()), &mut s);
            assert!(v.chrome, "{msg:?} restarts the clock");
        }
    }

    #[test]
    fn ac_video_3_the_subtitle_is_lifted_over_the_card_while_it_shows() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        // a 1280 × 720 film in a 1280 × 720 stage: no bar, the card's top 128 px up
        f.frames.set_video(1280, 720);
        send(&mut v, Msg::Viewport(Size::new(1280.0, 720.0)), &mut s);
        assert_eq!(f.take(), ["sub-pos 82"]);
        // in a 1280 × 800 stage the 40 px bar under the picture takes part of it
        send(&mut v, Msg::Viewport(Size::new(1280.0, 800.0)), &mut s);
        assert_eq!(f.take(), ["sub-pos 88"]);
        let t0 = Instant::now();
        v.idle_since(t0);
        send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
        assert_eq!(f.take(), ["sub-pos 100"]);
    }

    #[test]
    fn ac_video_4_keys_seek_clamped_and_never_mirrored() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        v.position = 50.0;
        let key = |v: &mut Video, k, s: &mut Settings| send(v, Msg::Key(k), s);
        key(
            &mut v,
            Key::Seek {
                forward: true,
                fine: false,
            },
            &mut s,
        );
        key(
            &mut v,
            Key::Seek {
                forward: false,
                fine: true,
            },
            &mut s,
        );
        key(&mut v, Key::Jump { forward: true }, &mut s);
        key(&mut v, Key::Jump { forward: false }, &mut s);
        key(&mut v, Key::End, &mut s);
        key(&mut v, Key::Jump { forward: true }, &mut s);
        key(&mut v, Key::Start, &mut s);
        key(
            &mut v,
            Key::Seek {
                forward: false,
                fine: false,
            },
            &mut s,
        );
        assert_eq!(
            calls(&f),
            [
                "seek 55 true",
                "seek 54 true",
                "seek 64 true",
                "seek 54 true",
                "seek 100 true",
                "seek 100 true",
                "seek 0 true",
                "seek 0 true"
            ]
        );
        // the scrubber: keyframes while it moves, exact at the end; mpv positions wait
        send(&mut v, Msg::Seek(30.0), &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Position(3.0)), &mut s);
        assert_eq!(v.position, 30.0);
        send(&mut v, Msg::SeekDone(31.0), &mut s);
        assert_eq!(calls(&f), ["seek 30 false", "seek 31 true"]);
        // play / pause, and Replay at the end
        send(&mut v, Msg::PlayPause, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        send(&mut v, Msg::PlayPause, &mut s);
        assert_eq!(calls(&f), ["pause true", "seek 0 true", "pause false"]);
    }

    #[test]
    fn ac_video_4_the_keys_map_and_ignore_what_a_widget_took() {
        use iced::keyboard::{self, Key as K, key::Named};
        let ev = |k: K, m| {
            iced::Event::Keyboard(keyboard::Event::KeyPressed {
                key: k.clone(),
                modified_key: k,
                physical_key: keyboard::key::Physical::Unidentified(
                    keyboard::key::NativeCode::Unidentified,
                ),
                location: keyboard::Location::Standard,
                modifiers: m,
                text: None,
                repeat: false,
            })
        };
        let map = |e, st| match on_event(e, st, window::Id::unique()) {
            Some(Msg::Key(k)) => Some(k),
            _ => None,
        };
        let free = iced::event::Status::Ignored;
        let none = keyboard::Modifiers::empty();
        assert_eq!(
            map(ev(K::Named(Named::Space), none), free),
            Some(Key::PlayPause)
        );
        assert_eq!(
            map(
                ev(K::Named(Named::ArrowLeft), keyboard::Modifiers::SHIFT),
                free
            ),
            Some(Key::Seek {
                forward: false,
                fine: true
            })
        );
        for (c, k) in [
            ("k", Key::PlayPause),
            ("J", Key::Jump { forward: false }),
            (".", Key::Frame { forward: true }),
            ("]", Key::Faster),
            ("\\", Key::NormalSpeed),
            ("c", Key::SubtitleMenu),
            ("v", Key::NextSubtitle),
            ("a", Key::AudioMenu),
            ("f", Key::Fullscreen),
            ("m", Key::Mute),
        ] {
            assert_eq!(map(ev(K::Character(c.into()), none), free), Some(k), "{c}");
        }
        assert_eq!(
            map(
                ev(K::Named(Named::Space), none),
                iced::event::Status::Captured
            ),
            None
        );
        assert_eq!(
            map(
                ev(K::Character("f".into()), keyboard::Modifiers::CTRL),
                free
            ),
            None
        );
    }

    #[test]
    fn ac_video_5_volume_and_mute_are_the_players_and_remembered() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        s.player.volume = 98;
        let fx = send(&mut v, Msg::Key(Key::VolumeUp), &mut s);
        assert!(fx.save);
        assert_eq!(s.player.volume, 100);
        send(&mut v, Msg::Key(Key::VolumeDown), &mut s);
        send(&mut v, Msg::Key(Key::Mute), &mut s);
        assert!(s.player.muted);
        // a volume change unmutes
        send(&mut v, Msg::Volume(40), &mut s);
        assert!(!s.player.muted);
        assert_eq!(
            calls(&f),
            [
                "volume 100",
                "volume 95",
                "mute true",
                "volume 40",
                "mute false"
            ]
        );
    }

    #[test]
    fn ac_video_6_speed_steps_within_the_range() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        for _ in 0..20 {
            send(&mut v, Msg::Key(Key::Faster), &mut s);
        }
        assert_eq!(v.speed, SPEED_MAX);
        send(&mut v, Msg::Key(Key::NormalSpeed), &mut s);
        for _ in 0..20 {
            send(&mut v, Msg::Key(Key::Slower), &mut s);
        }
        assert_eq!(v.speed, SPEED_MIN);
        send(&mut v, Msg::Menu(Menu::Speed), &mut s);
        send(&mut v, Msg::Speed(1.5), &mut s);
        assert_eq!(v.menu, None, "picking closes the menu");
        assert_eq!(calls(&f).last().unwrap(), "speed 1.5");
    }

    fn track(kind: TrackKind, id: i64, selected: bool) -> Track {
        Track {
            kind,
            id,
            title: None,
            lang: None,
            codec: None,
            channels: None,
            external: false,
            selected,
        }
    }

    #[test]
    fn ac_video_7_tracks_menus_and_v_cycles_with_off() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        let subs = |sel: Option<i64>| {
            vec![
                track(TrackKind::Video, 1, true),
                track(TrackKind::Audio, 1, true),
                track(TrackKind::Subtitle, 1, sel == Some(1)),
                track(TrackKind::Subtitle, 2, sel == Some(2)),
            ]
        };
        send(&mut v, Msg::Engine(VideoEvent::Tracks(subs(None))), &mut s);
        assert!(!v.subtitles_on());
        assert_eq!(v.next_subtitle(), Some(1));
        send(
            &mut v,
            Msg::Engine(VideoEvent::Tracks(subs(Some(1)))),
            &mut s,
        );
        assert_eq!(v.next_subtitle(), Some(2));
        send(
            &mut v,
            Msg::Engine(VideoEvent::Tracks(subs(Some(2)))),
            &mut s,
        );
        assert_eq!(v.next_subtitle(), None, "Off after the last");
        send(&mut v, Msg::Key(Key::NextSubtitle), &mut s);
        send(&mut v, Msg::Key(Key::SubtitleMenu), &mut s);
        assert_eq!(v.menu, Some(Menu::Subtitles));
        send(&mut v, Msg::Key(Key::AudioMenu), &mut s);
        assert_eq!(v.menu, Some(Menu::Audio), "one menu at a time");
        send(&mut v, Msg::Audio(Some(2)), &mut s);
        assert_eq!(v.menu, None);
        v.add_subtitle(Path::new("/films/a.en.srt"));
        assert_eq!(calls(&f), ["sid None", "aid Some(2)", "sub-add a.en.srt"]);
    }

    #[test]
    fn ac_video_7_track_labels() {
        let s = crate::i18n::LANGUAGES[0].strings;
        let mut t = track(TrackKind::Audio, 2, false);
        assert_eq!(label(&t, s), "Track 2");
        t.lang = Some("ara".into());
        t.channels = Some(6);
        assert_eq!(label(&t, s), "العربية · 5.1");
        t.title = Some("Commentary".into());
        assert_eq!(label(&t, s), "Commentary · العربية · 5.1");
        let mut sub = track(TrackKind::Subtitle, 1, false);
        sub.title = Some("English (SDH)".into());
        sub.lang = Some("eng".into());
        assert_eq!(label(&sub, s), "English (SDH)");
        sub.lang = Some("xyz".into());
        sub.title = None;
        assert_eq!(label(&sub, s), "xyz");
    }

    #[test]
    fn ac_video_8_frame_steps() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Key(Key::Frame { forward: true }), &mut s);
        send(&mut v, Msg::Key(Key::Frame { forward: false }), &mut s);
        assert_eq!(calls(&f), ["step true", "step false"]);
    }

    #[test]
    fn ac_video_9_resume_is_offered_between_30_s_and_95_percent() {
        let mut s = Settings::default();
        // left at 600 s of 1000: remembered on close
        let (mut v, _f) = playing("film.mkv", 1000.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Position(600.0)), &mut s);
        let fx = send(&mut v, Msg::Close, &mut s);
        assert!(fx.save);
        assert_eq!(s.video.resume_at("/films/film.mkv"), Some(600.0));
        // opened again: the card, paused at the first frame, counting once it shows
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        assert_eq!(v.resume.map(|r| r.at), Some(600.0));
        assert!(v.resume.unwrap().since.is_some() && v.needs_beat());
        // Enter resumes
        send(&mut v, Msg::Key(Key::Enter), &mut s);
        assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
        assert!(v.resume.is_none());
        // after 8 s it resumes by itself
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        let since = v.resume.unwrap().since.unwrap();
        send(&mut v, Msg::Beat(since + Duration::from_secs(7)), &mut s);
        assert!(v.resume.is_some());
        send(&mut v, Msg::Beat(since + RESUME_AFTER), &mut s);
        assert!(v.resume.is_none());
        assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
        // Start over plays from the start; Esc is Resume
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        send(&mut v, Msg::StartOver, &mut s);
        assert_eq!(calls(&f), ["pause false"]);
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        let _ = v.escape(&mut s);
        assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
        // watched past 95 %: forgotten; under 30 s: nothing to resume
        send(&mut v, Msg::Engine(VideoEvent::Position(960.0)), &mut s);
        let _ = v.close(&mut s);
        assert_eq!(s.video.resume_at("/films/film.mkv"), None);
        let (mut v, _f) = playing("short.mkv", 1000.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Position(20.0)), &mut s);
        let _ = v.close(&mut s);
        assert_eq!(s.video.resume_at("/films/short.mkv"), None);
        let (v, _f) = playing("short.mkv", 1000.0, &mut s);
        assert!(v.resume.is_none());
    }

    #[test]
    fn ac_video_9_a_saved_place_past_the_watched_mark_plays_from_the_start() {
        let mut s = Settings::default();
        s.video.remember("/films/f.mkv", Some(990.0));
        let (v, _f) = playing("f.mkv", 1000.0, &mut s);
        assert!(v.resume.is_none());
        assert_eq!(s.video.resume_at("/films/f.mkv"), None);
    }

    #[test]
    fn ac_video_10_errors_show_the_card_and_retry() {
        let mut s = Settings::default();
        let mut v = Video::default();
        let _ = v.open(PathBuf::from("/films/a.mkv"), &mut s);
        let g = v.generation;
        send(
            &mut v,
            Msg::Started(g, Err(mpv::Error::Missing("libmpv.so.2: not found".into()))),
            &mut s,
        );
        assert!(matches!(v.failure, Some(Failure::Missing(_))));
        assert!(!v.starting && !v.playable());
        // Retry makes the engine again
        send(&mut v, Msg::Retry, &mut s);
        assert!(v.starting && v.failure.is_none());
        // an unplayable file: the card; the controls are off; Retry loads it again
        let (mut v, f) = playing("bad.mkv", 10.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Failed {
                path: "/films/bad.mkv".into(),
                message: "unrecognized file format".into(),
            }),
            &mut s,
        );
        assert_eq!(
            v.failure,
            Some(Failure::Unplayable("unrecognized file format".into()))
        );
        send(&mut v, Msg::PlayPause, &mut s);
        send(
            &mut v,
            Msg::Key(Key::Seek {
                forward: true,
                fine: false,
            }),
            &mut s,
        );
        assert!(calls(&f).is_empty(), "play and seek are off");
        send(&mut v, Msg::Retry, &mut s);
        assert_eq!(calls(&f), ["load bad.mkv 0 false"]);
        // a failure never remembers a position
        let _ = v.close(&mut s);
        assert_eq!(s.video.resume_at("/films/bad.mkv"), None);
    }

    #[test]
    fn ac_video_11_esc_order_and_the_sleep_hold_follows_playing() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        assert_eq!(v.awake.is_some(), cfg!(any(windows, target_os = "macos")));
        v.fullscreen = true;
        v.menu = Some(Menu::Audio);
        let _ = v.escape(&mut s);
        assert!(v.menu.is_none() && v.fullscreen && v.shown);
        let _ = v.escape(&mut s);
        assert!(!v.fullscreen && v.shown);
        send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
        assert!(v.awake.is_none(), "paused: the OS may sleep");
        let _ = v.escape(&mut s);
        // AC-FP-9: then the Player collapses into the floating card (it does not stop)
        assert!(
            v.shown && v.mini && !v.covers(),
            "then the Player collapses"
        );
        assert!(!f.take().contains(&"stop".to_string()));
        // × stops it
        send(&mut v, Msg::Close, &mut s);
        assert!(!v.shown);
        assert!(f.take().contains(&"stop".to_string()));
        // a double press on the stage toggles fullscreen
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::StagePress, &mut s);
        assert!(!v.fullscreen);
        send(&mut v, Msg::StagePress, &mut s);
        assert!(v.fullscreen);
    }

    #[test]
    fn ac_video_12_hwdec_applies_at_once() {
        let mut s = Settings::default();
        let (v, f) = playing("a.mkv", 100.0, &mut s);
        v.set_hwdec(false);
        assert_eq!(calls(&f), ["hwdec false"]);
        assert!(options(&s).hwdec, "on by default");
    }

    /// Breaker 1: a film watched without touching the mouse (the chrome hidden after 2 s) still
    /// saves its place: positions keep coming while the Player shows.
    #[test]
    fn breaker1_hands_off_viewing_saves_the_place() {
        use std::sync::atomic::Ordering;
        let mut s = Settings::default();
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        let t0 = Instant::now();
        v.idle_since(t0);
        send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
        assert!(!v.chrome, "the chrome hid");
        assert!(f.wanted.load(Ordering::Relaxed), "positions still wanted");
        send(&mut v, Msg::Engine(VideoEvent::Position(45.0)), &mut s);
        send(&mut v, Msg::Close, &mut s);
        assert_eq!(s.video.resume_at("/films/film.mkv"), Some(45.0));
        // the window closing saves it too
        let (mut v, _f) = playing("other.mkv", 1000.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Position(300.0)), &mut s);
        assert!(v.remember(&mut s));
        assert_eq!(s.video.resume_at("/films/other.mkv"), Some(300.0));
    }

    /// Review: Esc or Enter before the resume card shows (the engine starting, the file
    /// loading) must not throw the saved place away; Esc then leaves the Player.
    #[test]
    fn review_esc_and_enter_before_the_resume_card_shows_keep_the_place() {
        let mut s = Settings::default();
        s.video.remember("/films/film.mkv", Some(600.0));
        let mut v = Video::default();
        let _ = v.open(PathBuf::from("/films/film.mkv"), &mut s);
        assert!(v.resume.is_some() && !v.resume_shown());
        send(&mut v, Msg::Key(Key::Enter), &mut s);
        assert!(v.resume.is_some(), "Enter does nothing yet");
        let _ = v.escape(&mut s);
        assert!(v.mini, "Esc collapses (AC-FP-9)");
        send(&mut v, Msg::Close, &mut s);
        assert!(!v.shown, "× leaves");
        assert_eq!(s.video.resume_at("/films/film.mkv"), Some(600.0));
        // the engine there, the file still loading: the same
        let mut v = Video::default();
        let _ = v.open(PathBuf::from("/films/film.mkv"), &mut s);
        let fake = Arc::new(Fake::default());
        v.engine_ready(fake.clone(), &s);
        fake.take();
        send(&mut v, Msg::Resume, &mut s);
        assert!(v.resume.is_some());
        assert!(calls(&fake).is_empty(), "no seek into a file still loading");
    }

    /// Review: a seek back after the end is no longer "ended": Space plays on from there and
    /// closing saves that place.
    #[test]
    fn review_a_seek_after_the_end_clears_ended() {
        let mut s = Settings::default();
        let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        send(
            &mut v,
            Msg::Key(Key::Seek {
                forward: false,
                fine: false,
            }),
            &mut s,
        );
        assert!(!v.ended);
        f.take();
        send(&mut v, Msg::Key(Key::PlayPause), &mut s);
        assert_eq!(
            calls(&f),
            ["pause true"],
            "plays on (a toggle), not Replay from 0"
        );
        let (mut v, _f) = playing("film.mkv", 1000.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        send(&mut v, Msg::Seek(500.0), &mut s);
        send(&mut v, Msg::SeekDone(500.0), &mut s);
        let _ = v.close(&mut s);
        assert_eq!(s.video.resume_at("/films/film.mkv"), Some(500.0));
    }

    /// Breaker 3: a subtitle dropped while the engine starts or the file loads is added once
    /// it has loaded, not lost.
    #[test]
    fn breaker3_a_subtitle_dropped_while_loading_is_added_after_load() {
        let mut s = Settings::default();
        let mut v = Video::default();
        let _ = v.open(PathBuf::from("/films/a.mkv"), &mut s);
        v.add_subtitle(Path::new("/films/early.srt"));
        let fake = Arc::new(Fake::default());
        v.engine_ready(fake.clone(), &s);
        v.add_subtitle(Path::new("/films/later.srt"));
        assert!(!calls(&fake).iter().any(|c| c.starts_with("sub-add")));
        send(
            &mut v,
            Msg::Engine(VideoEvent::Loaded {
                path: "/films/a.mkv".into(),
                duration: Some(10.0),
            }),
            &mut s,
        );
        assert_eq!(calls(&fake), ["sub-add early.srt", "sub-add later.srt"]);
    }

    /// Breaker 10: an audio-only file shows the error card, never a black stage forever.
    #[test]
    fn breaker10_an_audio_only_file_shows_the_error_card() {
        let mut s = Settings::default();
        let (mut v, f) = playing("song.mkv", 100.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Tracks(vec![track(TrackKind::Audio, 1, true)])),
            &mut s,
        );
        assert_eq!(v.failure, Some(Failure::Unplayable(NO_PICTURE.into())));
        assert!(calls(&f).contains(&"stop".to_string()), "its sound stops");
    }

    /// AC-UXF-5: a single click plays / pauses; a double click is fullscreen and leaves the
    /// playback as it was.
    #[test]
    fn ac_uxf_5_a_click_toggles_and_a_double_click_does_not() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::StagePress, &mut s);
        assert_eq!(calls(&f), ["pause true"], "one click pauses");
        // (the engine reports it, then a lone click later plays again)
        send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
        v.last_press = None;
        send(&mut v, Msg::StagePress, &mut s);
        assert_eq!(calls(&f), ["pause false"], "and plays");
        // a double click: the first toggled, the second puts it back and goes fullscreen
        send(&mut v, Msg::Engine(VideoEvent::Paused(false)), &mut s);
        v.last_press = None;
        send(&mut v, Msg::StagePress, &mut s);
        send(&mut v, Msg::StagePress, &mut s);
        assert_eq!(
            calls(&f),
            ["pause true", "pause false"],
            "net: still playing"
        );
        assert!(v.fullscreen);
        // the click that closes a menu closes it only
        v.last_press = None;
        send(&mut v, Msg::Menu(Menu::Speed), &mut s);
        send(&mut v, Msg::StagePress, &mut s);
        assert!(v.menu.is_none() && calls(&f).is_empty());
    }

    /// AC-UXF-5: the wheel is the volume (with an indicator that goes by itself), Shift+wheel
    /// seeks.
    #[test]
    fn ac_uxf_5_the_wheel_is_the_volume_and_shift_seeks() {
        use iced::mouse::ScrollDelta;
        let mut s = Settings::default();
        s.player.volume = 50;
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        v.position = 50.0;
        let up = ScrollDelta::Lines { x: 0.0, y: 1.0 };
        let fx = send(&mut v, Msg::Wheel(up), &mut s);
        assert_eq!(s.player.volume, 55);
        assert!(fx.save && v.volume_note.is_some(), "saved, and shown");
        assert_eq!(calls(&f), ["volume 55"], "no seek");
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -3.0 }),
            &mut s,
        );
        assert_eq!(s.player.volume, 40);
        f.take();
        // it goes by itself, and a beat is wanted until then
        assert!(v.needs_beat());
        let at = v.volume_note.unwrap();
        send(&mut v, Msg::Beat(at + VOLUME_NOTE_FOR), &mut s);
        assert!(v.volume_note.is_none());
        // Shift: seek, volume untouched
        send(
            &mut v,
            Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
            &mut s,
        );
        send(&mut v, Msg::Wheel(up), &mut s);
        assert_eq!(calls(&f), ["seek 55 true"]);
        assert_eq!(s.player.volume, 40);
    }

    /// AC-UXF-5 (break B4): a hostile wheel delta (NaN, infinity, huge) neither panics nor
    /// poisons the position, the volume or the pixel remainder.
    #[test]
    fn ac_uxf_5_a_hostile_wheel_delta_changes_nothing_dangerous() {
        use iced::mouse::ScrollDelta::{Lines, Pixels};
        let mut s = Settings::default();
        s.player.volume = 50;
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        v.position = 50.0;
        send(
            &mut v,
            Msg::Wheel(Lines {
                x: 0.0,
                y: f32::INFINITY,
            }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(Lines {
                x: 0.0,
                y: f32::NAN,
            }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(Pixels {
                x: 0.0,
                y: f32::NAN,
            }),
            &mut s,
        );
        send(&mut v, Msg::Wheel(Pixels { x: 0.0, y: 1e30 }), &mut s);
        assert!(s.player.volume <= 100);
        send(
            &mut v,
            Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(Pixels {
                x: 0.0,
                y: f32::NAN,
            }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(Pixels {
                x: 0.0,
                y: f32::INFINITY,
            }),
            &mut s,
        );
        send(&mut v, Msg::Wheel(Lines { x: 0.0, y: 1e30 }), &mut s);
        assert!(v.position.is_finite() && (0.0..=100.0).contains(&v.position));
        assert!(v.wheel_px.is_finite(), "the remainder stays a number");
    }

    /// AC-UXF-5 (break B6): a double click on an ended film or over the resume card does not
    /// replay or throw the saved place away: the second click puts both back.
    #[test]
    fn ac_uxf_5_a_double_click_keeps_the_ended_state_and_the_resume_card() {
        let mut s = Settings::default();
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Position(100.0)), &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
        assert!(v.ended);
        v.last_press = None;
        send(&mut v, Msg::StagePress, &mut s);
        assert!(!v.ended, "one click replays");
        send(&mut v, Msg::StagePress, &mut s);
        assert!(v.ended && v.fullscreen, "a double click is fullscreen only");
        // the resume card
        let mut s = Settings::default();
        s.video.remember("/films/r.mkv", Some(60.0));
        let (mut v, _f) = playing("r.mkv", 100.0, &mut s);
        assert!(v.resume_shown());
        send(&mut v, Msg::StagePress, &mut s);
        send(&mut v, Msg::StagePress, &mut s);
        assert!(v.resume_shown() && v.fullscreen, "the card stays");
    }

    /// AC-UXF-5 (break B9): a film with no audio or subtitle track still takes the remembered
    /// speed.
    #[test]
    fn ac_uxf_5_a_silent_film_takes_the_remembered_speed() {
        let mut s = Settings::default();
        s.video.speed = 1.5;
        let (mut v, f) = playing("silent.mkv", 100.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Tracks(vec![track(TrackKind::Video, 1, true)])),
            &mut s,
        );
        assert!((v.speed - 1.5).abs() < 1e-9);
        assert!(
            calls(&f).iter().any(|c| c.starts_with("speed")),
            "the engine is told"
        );
    }

    /// AC-UXF-5: subtitles on / off, the preferred languages and the speed are remembered and
    /// applied to the next film.
    #[test]
    fn ac_uxf_5_the_choices_carry_to_the_next_film() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        let lang = |mut t: Track, l: &str| {
            t.lang = Some(l.into());
            t
        };
        let tracks = |sub: Option<i64>, aud: i64| {
            vec![
                track(TrackKind::Video, 1, true),
                lang(track(TrackKind::Audio, 1, aud == 1), "eng"),
                lang(track(TrackKind::Audio, 2, aud == 2), "ara"),
                lang(track(TrackKind::Subtitle, 1, sub == Some(1)), "eng"),
                lang(track(TrackKind::Subtitle, 2, sub == Some(2)), "ara"),
            ]
        };
        send(
            &mut v,
            Msg::Engine(VideoEvent::Tracks(tracks(None, 1))),
            &mut s,
        );
        f.take();
        let fx = send(&mut v, Msg::Subtitle(Some(2)), &mut s);
        send(&mut v, Msg::Audio(Some(2)), &mut s);
        send(&mut v, Msg::Speed(1.5), &mut s);
        assert!(fx.save);
        assert!(s.video.subtitles);
        assert_eq!(
            (
                s.video.sub_lang.as_str(),
                s.video.audio_lang.as_str(),
                s.video.speed
            ),
            ("ara", "ara", 1.5)
        );
        // the next film: its tracks arrive with the first ones selected; ours are chosen
        let (mut next, g) = playing("b.mkv", 100.0, &mut s);
        send(
            &mut next,
            Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 1))),
            &mut s,
        );
        assert_eq!(calls(&g), ["sid Some(2)", "aid Some(2)", "speed 1.5"]);
        // a second tracks event of the same film does not override a later choice
        send(
            &mut next,
            Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 1))),
            &mut s,
        );
        assert!(calls(&g).is_empty());
        // subtitles off are remembered too
        send(&mut next, Msg::Subtitle(None), &mut s);
        assert!(!s.video.subtitles);
        let (mut third, h) = playing("c.mkv", 100.0, &mut s);
        send(
            &mut third,
            Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 2))),
            &mut s,
        );
        assert_eq!(calls(&h), ["sid None", "speed 1.5"]);
    }

    /// Review: AC-VIDEO-4 — the wheel over the stage seeks 5 s a notch, Ctrl 1 s; a touchpad's
    /// pixels add up to notches.
    #[test]
    fn review_the_wheel_over_the_stage_seeks() {
        use iced::mouse::ScrollDelta;
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        v.position = 50.0;
        // (AC-UXF-5: the plain wheel is the volume; the seek is Shift+wheel)
        send(
            &mut v,
            Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -2.0 }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Modifiers(iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y: 30.0 }),
            &mut s,
        );
        send(
            &mut v,
            Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y: 30.0 }),
            &mut s,
        );
        assert_eq!(
            calls(&f),
            [
                "seek 55 true",
                "seek 45 true",
                "seek 46 true",
                "seek 47 true"
            ]
        );
        // the global listener sends the wheel only when no widget took it
        let wheel = iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: 1.0 },
        });
        let id = window::Id::unique();
        assert!(on_event(wheel.clone(), iced::event::Status::Ignored, id).is_some());
        assert!(on_event(wheel, iced::event::Status::Captured, id).is_none());
    }

    /// Review nit: two non-UTF-8 names never share a resume entry.
    #[cfg(unix)]
    #[test]
    fn review_resume_keys_are_lossless() {
        use std::os::unix::ffi::OsStrExt;
        let a = key(Path::new(std::ffi::OsStr::from_bytes(b"/f/\xff.mkv")));
        let b = key(Path::new(std::ffi::OsStr::from_bytes(b"/f/\xfe.mkv")));
        assert_ne!(a, b);
        assert!(a.starts_with("raw:"));
        assert_eq!(key(Path::new("/f/فيلم.mkv")), "/f/فيلم.mkv");
    }

    /// Review: AC-VIDEO-11 — the sleep hold goes with the end, an error and the close.
    #[test]
    fn review_the_sleep_hold_is_released_on_end_error_and_close() {
        let held = cfg!(any(windows, target_os = "macos"));
        let mut s = Settings::default();
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        assert_eq!(v.awake.is_some(), held);
        send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
        assert!(v.awake.is_none(), "end");
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(
            &mut v,
            Msg::Engine(VideoEvent::Failed {
                path: "/films/a.mkv".into(),
                message: "x".into(),
            }),
            &mut s,
        );
        assert!(v.awake.is_none(), "error");
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        let _ = v.close(&mut s);
        assert!(v.awake.is_none(), "close");
        // a refused hold (Linux) is not asked again on every message
        let (v, _f) = playing("a.mkv", 100.0, &mut s);
        assert_eq!(v.awake_refused, !held);
    }

    /// Breaker 5: on the CPU renderer the newest frame becomes an image (rows without their
    /// padding, opaque), at most one per `CPU_FRAME_EVERY`; a skipped one is drawn on pause.
    #[test]
    fn breaker5_frames_become_images_on_the_cpu_renderer() {
        let mut s = Settings::default();
        let (mut v, f) = playing("a.mkv", 100.0, &mut s);
        let mut back = lucidra_player::Frame::default();
        back.reserve(2, 2);
        back.data.fill(7);
        f.frames.loaded();
        f.frames.publish(&mut back);
        v.cpu_frame(false);
        let Some(Handle::Rgba {
            width,
            height,
            pixels,
            ..
        }) = v.cpu_frame.as_ref().cloned()
        else {
            panic!("an image");
        };
        assert_eq!((width, height), (2, 2));
        assert_eq!(&pixels[..8], &[7, 7, 7, 255, 7, 7, 7, 255]);
        // a frame right after: taken (the next wake-up needs it), drawn later
        back.reserve(2, 2);
        back.data.fill(9);
        f.frames.publish(&mut back);
        v.cpu_frame(false);
        assert!(v.cpu_stale);
        send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
        let Some(Handle::Rgba { pixels, .. }) = v.cpu_frame.as_ref().cloned() else {
            panic!()
        };
        assert_eq!(pixels[0], 9, "the skipped frame shows once paused");
        // re-review 7: the next image reuses those bytes (nothing else holds them)
        let before = pixels.as_ptr();
        drop(pixels);
        back.reserve(2, 2);
        back.data.fill(5);
        f.frames.publish(&mut back);
        v.cpu_frame(true);
        let Some(Handle::Rgba { pixels, .. }) = v.cpu_frame.as_ref() else {
            panic!()
        };
        assert_eq!(pixels[0], 5);
        assert_eq!(pixels.as_ptr(), before, "no allocation per frame");
    }
}
