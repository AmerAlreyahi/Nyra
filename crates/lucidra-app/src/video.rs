// SPDX-License-Identifier: GPL-3.0-or-later
//! The video Player's state and logic in the app (docs/specs/video-player.md, ADR 0012): the
//! film shown, the engine (made on the first video open, dropped when the Player closes), the
//! chrome's auto-hide, the menus, the resume card, the error card, fullscreen and the sleep hold.
//!
//! Nothing here reads the disk or waits on mpv on the UI thread: the engine is made on a worker
//! thread, every engine call queues and returns, and frames reach the screen through the video
//! surface (`view::surface`), which uploads the newest one when iced draws.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::futures::Stream;
use iced::futures::channel::mpsc;
use iced::widget::image::Handle;
use iced::{Point, Size, Subscription, Task, window};
use lucidra_core::settings::{Player, Settings};

use crate::hover::Hover;
use lucidra_kit::anim::Glide;
use lucidra_platform::awake::Awake;
use lucidra_player::mpv;
use lucidra_player::mpv::video::VideoMpv;
use lucidra_player::{
    Frames, Track, TrackKind, VideoEngine, VideoEvent, VideoOptions, VideoSize, View,
};

/// The chrome hides after this long without pointer movement (design spec §9.2).
pub const IDLE: Duration = lucidra_kit::motion::IDLE;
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
pub const SEEK_LONG: f64 = JUMP_SECS as f64;
/// Ctrl+arrow in a film without chapters (s).
const MINUTE: f64 = 60.0;
/// Within this of a chapter's start, Ctrl+← goes to the one before (s).
const CHAPTER_START: f64 = 3.0;
/// A live link is wound no nearer than this to its newest picture (s).
const LIVE_EDGE: f64 = 1.0;
/// The figure on the bar's two jump buttons.
pub const JUMP_SECS: u8 = 10;
/// Volume keys step (%).
pub const VOLUME_STEP: u8 = 5;
/// Speed: `[` / `]` step and the range (AC-VIDEO-6).
pub const SPEED_STEP: f64 = 0.25;
pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 4.0;
/// The speed menu's rows (the design's).
pub const SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// The Player's smallest window (owner, 2026-12-15, AC-NV-5); the library's is `Window::MIN`.
pub const PLAYER_MIN: Size = Size::new(480.0, 270.0);
/// A film is offered to resume when it was left after this (s) and before this share of it.
pub const RESUME_FROM: f64 = 30.0;
pub const WATCHED: f64 = 0.95;
/// The resume card resumes by itself after this (AC-VIDEO-9).
pub const RESUME_AFTER: Duration = lucidra_kit::motion::RESUME_AFTER;
/// Two presses on the stage within this are a double-click (fullscreen).
pub use lucidra_kit::motion::WAIT_SHOWN;
/// One press of the subtitle timing's − or +, and its ends (s).
const SUB_DELAY_STEP: f64 = 0.1;
const SUB_DELAY_MAX: f64 = 60.0;
const DOUBLE_CLICK: Duration = lucidra_kit::motion::DOUBLE_CLICK;
/// How long the volume indicator stays after the last wheel notch.
pub const VOLUME_NOTE_FOR: Duration = lucidra_kit::motion::VOLUME_NOTE_FOR;
/// The Up next card counts down this long before the next film starts (AC-NV-2).
pub const NEXT_AFTER: Duration = lucidra_kit::motion::NEXT_AFTER;
/// Under this width the list is a sheet above the bar and the bar folds volume, speed and
/// subtitles into `⋯` (owner, 2026-12-15, AC-NV-5; design `player/narrow`).
pub const NARROW: f32 = 800.0;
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
/// What the error card says of a film whose data stopped before its first picture (a damaged file, a web server that
/// cannot be asked for a part of a file).
pub const NOTHING_CAME: &str = "it ended before its first picture";
pub const NO_PICTURE: &str = "the file has no video track (audio only)";
/// The CPU renderer's frame rate cap (it copies every frame it shows into an image).
// ponytail: ~12 fps of copied frames on the CPU renderer (no shader there); a CPU blit widget
// that draws the frame buffer without a copy would give it full rate.
pub const CPU_FRAME_EVERY: Duration = lucidra_kit::motion::CPU_FRAME_EVERY;

/// The menus that open upward from the controls card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Subtitles,
    Audio,
    /// The narrow window's `⋯` (the end cluster's items).
    More,
    /// Video size: Fit, Fill, Stretch, 100 % (docs/specs/video-zoom.md AC-VZ-6), and its shape.
    VideoSize,
    /// Pages behind the others' rows (docs/specs/player-features.md).
    Picture,
    Equaliser,
    Output,
    Speakers,
    Second,
    /// The moments kept in the film (docs/specs/bookmarks.md).
    Marks,
    /// The titles of the disc that plays (docs/specs/discs.md).
    Disc,
    /// The TVs the film can play on (docs/specs/cast.md): they are looked for while it is open.
    Cast,
    /// "Save a copy", over the cutting bar.
    Copy,
    SubStyle,
}

impl Menu {
    /// The page this one was opened from (`None`: a button of the bar).
    pub fn parent(self) -> Option<Menu> {
        match self {
            Menu::Subtitles | Menu::More | Menu::Copy => None,
            Menu::Audio
            | Menu::VideoSize
            | Menu::Picture
            | Menu::Marks
            | Menu::Disc
            | Menu::Cast => Some(Menu::More),
            Menu::Equaliser | Menu::Output | Menu::Speakers => Some(Menu::Audio),
            Menu::Second | Menu::SubStyle => Some(Menu::Subtitles),
        }
    }

    /// The bar's button it belongs to.
    pub fn root(self) -> Menu {
        self.parent().map_or(self, Menu::root)
    }
}

/// Why the error card shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// libmpv is not on this computer (what was tried).
    Missing(String),
    /// mpv would not start (its message).
    Start(String),
    /// A disc whose copy protection nothing here opens, or one of a kind the engine here cannot read.
    Locked(lucidra_player::disc::Kind, String),
    NoDiscs(lucidra_player::disc::Kind, String),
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

/// The film an engine was made for, as it was asked for.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub path: PathBuf,
    pub start: f64,
    pub paused: bool,
}

/// The engine, as a message can carry it, and the film it opens already (held paused: neither sound
/// nor time runs before the window shows it).
#[derive(Clone)]
pub struct Engine(pub Arc<dyn VideoEngine>, pub Option<Asked>);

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
    /// C: subtitles on or off.
    Captions,
    /// Ctrl+← / →: a chapter back or on (a film without chapters: a minute).
    Chapter {
        forward: bool,
    },
    /// 0–9: that many tenths into the film.
    Tenth(u8),
    /// I: the small floating player (over the cutting bar: the part starts here).
    Mini,
    /// X: the cutting bar; O in it: the part ends here.
    Cut,
    CutEnd,
    /// Ctrl+R: record the live link, or stop (docs/specs/record-live.md).
    Record,
    /// G: the disc's own menu (docs/specs/discs.md).
    DiscMenu,
    NextSubtitle,
    AudioMenu,
    Fullscreen,
    /// H: the controls away, or back.
    Hide,
    /// B: set A, set B, clear (AC-AB-1).
    AbLoop,
    /// Shift+B: keep this moment (docs/specs/bookmarks.md).
    Bookmark,
    /// Shift+L: toggle loop this video (AC-AB-3).
    LoopFile,
    /// Shift+S: the picture on screen as a file.
    SavePicture,
    /// Ctrl+T: the clock takes a time to go to (AC-PF-17).
    GoTo,
    /// T: the window stays above the others (AC-PF-18).
    OnTop,
    /// R / Shift+R: the picture a quarter turn (AC-PF-22).
    Turn {
        clockwise: bool,
    },
    /// Enter: the resume card's Resume.
    Enter,
    /// Del (macOS: Cmd+Backspace too): this video to the OS trash (`State::trash_film`).
    Trash,
    /// N / Shift+N: the next / previous video in the folder (AC-NV-1).
    Step {
        forward: bool,
    },
    /// Z, Alt+= / Alt+− / Alt+0, Alt+arrows (docs/specs/video-zoom.md AC-VZ-1, AC-VZ-2).
    Zoom(ZoomKey),
}

/// The zoom keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomKey {
    In,
    Out,
    /// Alt+0: the free zoom only.
    Reset,
    /// Alt+arrows: pan the picture this way (-1, 0 or 1 on each axis).
    Pan(i8, i8),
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
    /// A page's video was found, or a playlist's videos (or why not).
    Found(PathBuf, Result<(), lucidra_sources::tube::Trouble>),
    Listed(
        PathBuf,
        Result<Vec<lucidra_sources::tube::Row>, lucidra_sources::tube::Trouble>,
    ),
    Engine(VideoEvent),
    Key(Key),
    PlayPause,
    /// The scrubber: a press or a drag moves (to a keyframe), and the gesture's end (exact).
    Seek(f32),
    SeekDone(f32),
    Hover(Option<f32>),
    /// A seek preview was made (or could not be).
    SeekThumb(SeekMade),
    Volume(u8),
    Mute,
    Menu(Menu),
    CloseMenu,
    Speed(f64),
    AbLoop(abloop::Action),
    Audio(Option<i64>),
    Subtitle(Option<i64>),
    /// "Load file…": the dialog; what it picked.
    LoadSubtitle,
    SubtitlePicked(Option<PathBuf>),
    /// "Load a sound file…": the dialog; what it picked.
    LoadSound,
    SoundPicked(Option<PathBuf>),
    GoTo(GoTo),
    Marks(Marks),
    Cut(Cut),
    /// The window above the others, or among them again.
    OnTop,
    Fullscreen,
    /// The controls away on purpose, or back (H, the picture's menu).
    Hide,
    /// The subtitles later (`true`) or earlier by a step, and their size.
    SubDelay(bool),
    SubSize(lucidra_core::settings_v02::SubSize),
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
    /// ⏮ ⏭, N / Shift+N, "Play now" (AC-NV-1): the previous or the next film of the folder.
    Step(bool),
    /// A row of Up next: that film of the list (AC-NV-4).
    PlayAt(usize),
    /// The Up next card's Cancel, and Esc over it: the film stays at its end (AC-NV-2).
    CancelNext,
    /// Settings › Player › Play the next video automatically (AC-NV-2).
    AutoNext(bool),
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
    /// The wheel over the stage (a widget did not take it): the volume; Shift seeks 5 s a notch,
    /// Ctrl+Shift 1 s (AC-VIDEO-4); Ctrl zooms (AC-VZ-1). Up is forward, never mirrored.
    Wheel(iced::mouse::ScrollDelta),
    /// The keyboard's modifiers (the wheel's Ctrl).
    Modifiers(iced::keyboard::Modifiers),
    /// The primary button went up (a zoomed picture's drag ends; a press without a drag was a
    /// click).
    StageRelease,
    /// A frame of the zoom's glide.
    Frame(Instant),
    /// A Video size row (menus).
    Size(VideoSize),
    /// The menus' other settings.
    Tune(Tune),
    /// Recording a live link.
    Rec(Rec),
    Disc(disc::Act),
    Cast(Cast),
}

/// What an update asks of the app beyond its task.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Effects {
    /// Save the settings (volume, a resume position).
    pub save: bool,
    /// This film was watched to its end.
    pub seen: Option<PathBuf>,
    /// A copy was written while the Player does not cover the window (or why not): a toast says so.
    pub wrote: Option<Result<(tune::Wrote, PathBuf), &'static str>>,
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
    /// A page's video is looked for: the playing one's, the next one's, and the list it is in (`page`).
    finding: Option<page::Looking>,
    ahead: Option<page::Looking>,
    listing: Option<page::Looking>,
    /// The film is open in the engine (from `Loaded` to a failure or the close).
    pub loaded: bool,
    /// When it loaded: until its place moves it has shown nothing.
    still_since: Option<Instant>,
    pub paused: bool,
    pub ended: bool,
    pub position: f64,
    /// When `position` was true (`position_now` counts on from it).
    position_at: Option<Instant>,
    pub duration: Option<f64>,
    pub speed: f64,
    /// Session-only A-B loop points and file-loop toggle (AC-AB-1..4).
    pub abloop: abloop::AbLoop,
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
    /// The film's folder as a list, made from the library when the film is opened (AC-NV-1).
    pub list: playlist::Playlist,
    /// The Up next card counts down to the next film since this moment (AC-NV-2).
    pub next_card: Option<Instant>,
    pub failure: Option<Failure>,
    pub details: bool,
    /// A scrubber drag is under way (positions from mpv do not move the handle then).
    pub scrubbing: bool,
    pub hover: Option<f32>,
    /// The scrubber's seek previews (made on the first hover).
    pub seek: SeekThumbs,
    pub viewport: Size,
    window: Option<window::Id>,
    last_press: Option<Instant>,
    /// The controls are hidden on purpose (a click, H), and where: `crate::hide`.
    pub away: bool,
    by_hand: crate::hide::ByHand,
    /// `(away, chrome)` as the first click of a possible double click found them.
    before_click: Option<(bool, bool)>,
    /// The volume indicator: when the wheel last changed the volume (AC-UXF-5).
    // ponytail: appears and goes without a fade; motion-lively animates it.
    pub volume_note: Option<Instant>,
    /// What the note says instead of the volume (a key's answer: "+5 s · 0:41:12").
    pub said: Option<String>,
    /// The film's chapters: where each starts (s) and its title.
    pub chapters: Vec<(f32, Option<String>)>,
    /// Since when the engine waits for the film's data (an open, a seek, a starved source), and
    /// since when a playing film has not moved on: the loading sign shows after `WAIT_SHOWN`.
    waiting: Option<Instant>,
    stalled: Option<Instant>,
    /// The subtitles' delay (s, this film's) and size (every film's), and what the engine has.
    pub sub_delay: f64,
    sub_scale: f64,
    sub_sent: (f64, f64),
    /// The second subtitle's track.
    pub second: Option<i64>,
    /// The menus' other settings, and what the engine has of them.
    tune: Tuned,
    tune_sent: Tuned,
    /// The sound outputs there are (mpv's name, the one to show), once a menu asked.
    pub outputs: Vec<(String, String)>,
    /// Quarter turns clockwise the user gave this film's picture.
    pub turn: u8,
    /// The clock is a field, and this is in it.
    pub goto: Option<String>,
    /// The moments kept in this film.
    pub marks: Marking,
    /// The part being cut, and the copy on its way.
    pub cut: Cutting,
    /// A live link, and its recording.
    pub rec: Recorder,
    /// The DVD or Blu-ray that plays.
    pub disc: disc::Playing,
    /// The TV it plays on.
    pub cast: Casting,
    /// The window is kept above the others while a film is open.
    pub on_top: bool,
    /// The note of a picture just saved.
    pub saved: Option<Saved>,
    /// This film's remembered tracks and speed are applied (once, when its tracks arrive).
    prefs_done: bool,
    /// The sleep hold while playing (AC-VIDEO-11).
    awake: Option<Awake>,
    /// Settings › Player › Keep the screen awake while playing (a copy: `sync` has no settings).
    keep_awake: bool,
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
    /// The size preset (kept for the session, across films) and the free zoom (AC-VZ-1, AC-VZ-6).
    pub size: VideoSize,
    /// The picture's width and height on their way to a new size preset (`None`: there).
    size_glide: Option<Glide<2>>,
    pub zoom: zoom::Zoom,
    /// What the engine was last told (`sync` tells it again only when this changes).
    sent: View,
    /// A press on a zoomed stage: where, and whether it became a drag (else it is a click).
    pressed: Option<(Point, bool)>,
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
            finding: None,
            ahead: None,
            listing: None,
            loaded: false,
            still_since: None,
            paused: false,
            ended: false,
            position: 0.0,
            position_at: None,
            duration: None,
            speed: 1.0,
            abloop: abloop::AbLoop::default(),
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
            list: playlist::Playlist::default(),
            next_card: None,
            failure: None,
            details: false,
            scrubbing: false,
            hover: None,
            seek: SeekThumbs::default(),
            viewport: Size::new(1280.0, 800.0),
            window: None,
            last_press: None,
            away: false,
            by_hand: crate::hide::ByHand::default(),
            before_click: None,
            volume_note: None,
            said: None,
            chapters: Vec::new(),
            waiting: None,
            stalled: None,
            sub_delay: 0.0,
            sub_scale: 1.0,
            sub_sent: (0.0, 1.0),
            second: None,
            tune: Tuned::default(),
            tune_sent: Tuned::default(),
            outputs: Vec::new(),
            turn: 0,
            goto: None,
            marks: Marking::default(),
            cut: Cutting::default(),
            rec: Recorder::default(),
            disc: disc::Playing::default(),
            cast: Casting::default(),
            on_top: false,
            saved: None,
            prefs_done: false,
            awake: None,
            keep_awake: true,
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
            size: VideoSize::Fit,
            size_glide: None,
            zoom: zoom::Zoom::default(),
            sent: View::default(),
            pressed: None,
            still: None,
        }
    }
}

/// The engine's events for the subscription to pick up: (generation, receiver).
static EVENTS: crate::jobs::Slot<VideoEvent> = crate::jobs::Slot::new();

/// The engine's options from the settings.
pub fn options(s: &Settings) -> VideoOptions {
    VideoOptions {
        hwdec: s.player.hwdec,
        volume: s.player.film_volume(),
        muted: s.player.muted,
        audio_device: s.video.audio_device.clone(),
        smooth: s.video.smooth,
        card: crate::view::surface::may_stay_on_card(),
        shaders: lucidra_core::paths::cache_dir()
            .map(|d| lucidra_library::thumbs::film_shaders(&d)),
        audio_out: None,
        server: Some(crate::servers::film),
        page: Some(page::addresses),
    }
}

/// The path as the resume list keys it: the path itself when it is Unicode; else its bytes
/// in hex after a `raw:` mark (lossless: two non-UTF-8 names never share a key).
pub(crate) fn key(path: &Path) -> String {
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

// One part of the video Player per file (ADR 0019); the children see this file's items and imports.
pub mod abloop;
pub mod cast;
pub mod cut;
pub mod disc;
mod engine;
mod events;
pub mod goto;
mod info;
mod keys;
pub mod m3u;
pub mod marks;
mod open;
pub mod page;
pub mod playlist;
pub mod record;
mod seek;
mod step;
mod tracks;
pub mod tune;
pub mod zoom;
mod zoom_step;

pub use self::cast::{Cast, Casting};
pub use self::cut::{Cut, Cutting};
pub use self::events::on_event;
use self::events::*;
pub use self::goto::GoTo;
pub use self::marks::{Marking, Marks, Noted};
pub use self::record::{Rec, Recorder};
pub use self::seek::{Made as SeekMade, SeekThumbs, make as seek_job};
pub use self::tracks::label;
use self::tracks::*;
use self::tune::Tuned;
pub use self::tune::{Knob, Saved, Tune};

#[cfg(test)]
#[path = "video/next_tests.rs"]
mod next_tests;
#[cfg(test)]
#[path = "video/set2_tests.rs"]
mod set2_tests;
#[cfg(test)]
#[path = "video_tests.rs"]
pub mod tests;
#[cfg(test)]
#[path = "video/zoom_tests.rs"]
mod zoom_tests;
