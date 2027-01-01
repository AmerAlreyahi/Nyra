// SPDX-License-Identifier: GPL-3.0-or-later
//! The video engine's contract (ADR 0012, docs/specs/video-player.md): what the app asks of it,
//! what it reports back, and [`Frames`], where the render thread leaves the newest frame for the
//! app's video surface. No toolkit here (PLAN.md §3 dependency rule).
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use lucidra_core::film::{Gains, Look, Speakers, SubStyle};

use crate::disc::{Disc, Pick};

/// Video file extensions (lower case) the Player opens (AC-VIDEO-1). The installers and the
/// `.desktop` file declare the same list (a test keeps them equal).
pub const EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "mov", "webm", "avi", "wmv", "flv", "ts", "m2ts", "mts", "mpg", "mpeg",
    "ogv", "3gp", "vob", "asf", "divx", "mxf", "rm", "rmvb", "3g2", "f4v", "m2v", "m1v", "mpe",
    "ogm", "dv", "mk3d", "qt", "tp", "trp",
];

/// The MIME type of a video extension in [`EXTENSIONS`] (the `.desktop` file's list).
pub fn mime(ext: &str) -> &'static str {
    match ext {
        "mkv" => "video/x-matroska",
        "mk3d" => "video/x-matroska-3d",
        "mp4" | "f4v" => "video/mp4",
        "m4v" => "video/x-m4v",
        "mov" | "qt" => "video/quicktime",
        "webm" => "video/webm",
        "avi" | "divx" => "video/x-msvideo",
        "wmv" => "video/x-ms-wmv",
        "asf" => "video/x-ms-asf",
        "flv" => "video/x-flv",
        "ts" | "m2ts" | "mts" | "tp" | "trp" => "video/mp2t",
        "mpg" | "mpeg" | "mpe" | "vob" | "m2v" | "m1v" => "video/mpeg",
        "ogv" => "video/ogg",
        "ogm" => "video/x-ogm+ogg",
        "3gp" => "video/3gpp",
        "3g2" => "video/3gpp2",
        "mxf" => "application/mxf",
        "rm" | "rmvb" => "application/vnd.rn-realmedia",
        "dv" => "video/dv",
        _ => "application/octet-stream",
    }
}

/// Subtitle file extensions (a drop of one on the Player adds it, AC-VIDEO-7).
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "sup", "idx"];

fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| list.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// A video file by its extension (no read).
pub fn is_video(path: &Path) -> bool {
    has_extension(path, EXTENSIONS)
}

/// A subtitle file by its extension (no read).
pub fn is_subtitle(path: &Path) -> bool {
    has_extension(path, SUBTITLE_EXTENSIONS)
}

/// The options the video engine starts with (and that Settings › Player changes).
#[derive(Debug, Clone)]
pub struct VideoOptions {
    /// Hardware decoding (AC-VIDEO-12): copy-back decoders on the software render path.
    pub hwdec: bool,
    /// 0–100 (%).
    pub volume: u8,
    pub muted: bool,
    /// Where the sound plays (mpv's name; empty: the system's choice).
    pub audio_device: String,
    /// Interlaced video is cleaned up.
    pub smooth: bool,
    /// Keep the frames on the graphics card where this PC can (ADR 0029); else, and by default, the
    /// software renderer's bytes.
    pub card: bool,
    /// Where mpv keeps the drawing programs it compiled for the card, so that the next film starts
    /// without that (`None`: compiled for every film).
    pub shaders: Option<std::path::PathBuf>,
    /// mpv's audio output (`None`: its default). Tests and `--self-test-video` use `"null"`.
    pub audio_out: Option<String>,
    /// Where a server's film (`lucidra_core::remote`) is. Asked on the engine's own thread as the film opens
    /// (it may block); its error is the failure's words.
    pub server: Option<FindFile>,
    /// What a page's link (`lucidra_core::tube`) plays, found before the film was asked for: this only looks
    /// it up. `None`: nothing was.
    pub page: Option<fn(&Path) -> Option<Page>>,
}

/// What a page's link plays: the picture's address, the sound's where it is apart, and who asks for them.
#[derive(Debug, Clone)]
pub struct Page {
    pub picture: Source,
    pub sound: Option<Source>,
    pub agent: String,
}

/// Where a page's picture or sound is read from.
#[derive(Debug, Clone)]
pub enum Source {
    /// mpv reads the address itself.
    Address(String),
    /// The app reads it, where asking for the whole file is answered slowly. The address is for a libmpv that
    /// cannot take the app's bytes.
    Pieces(std::sync::Arc<dyn Pieces>, String),
}

/// A file of a known size the app reads for the engine.
pub trait Pieces: Send + Sync + std::fmt::Debug {
    fn size(&self) -> u64;
    /// Its bytes from `at` on. Called and read on a thread of the engine's own: it may block.
    fn read_from(&self, at: u64) -> Box<dyn std::io::Read + Send>;
}

/// See [`VideoOptions::server`].
pub type FindFile = fn(&Path) -> Result<std::sync::Arc<dyn Pieces>, String>;

impl Default for VideoOptions {
    fn default() -> Self {
        VideoOptions {
            hwdec: true,
            volume: 80,
            muted: false,
            audio_device: String::new(),
            smooth: true,
            card: false,
            shaders: None,
            audio_out: None,
            server: None,
            page: None,
        }
    }
}

/// mpv's `hwdec` for the setting: the software renderer needs every frame in memory (ADR 0012 §4),
/// the card's keeps them there where it can.
pub fn hwdec_value(on: bool, card: bool) -> &'static str {
    match (on, card) {
        (true, true) => "auto-safe",
        (true, false) => "auto-copy-safe",
        (false, _) => "no",
    }
}

/// A track's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
}

/// One of the file's tracks (mpv's `track-list`).
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub kind: TrackKind,
    /// mpv's id for its kind (`aid` / `sid`).
    pub id: i64,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    /// Audio: its channel count.
    pub channels: Option<i64>,
    /// A file beside the video (auto-loaded or added), not inside it.
    pub external: bool,
    /// That file.
    pub file: Option<PathBuf>,
    pub selected: bool,
}

/// [`VideoEvent::Failed`]'s message when this player library has no part that reads such a disc.
pub const NO_DISCS: &str = "disc: this player library cannot read it";

/// The same for a disc whose copy protection nothing here opens.
pub const LOCKED: &str = "disc: copy protected";

/// What the engine reports (from its own threads, through the callback it was made with).
#[derive(Debug, Clone, PartialEq)]
pub enum VideoEvent {
    /// The file the app loaded is open (paused or playing); its length when known.
    Loaded {
        path: PathBuf,
        duration: Option<f64>,
    },
    /// The length became known or changed.
    Duration(f64),
    /// The position (s): about once a second while playing and wanted, once after a seek.
    Position(f64),
    Paused(bool),
    /// The playback speed changed (1.0 = normal).
    Speed(f64),
    /// The file's tracks (and which are selected) changed.
    Tracks(Vec<Track>),
    /// The film's chapters, in order: where each starts (s) and its title, if it has one.
    Chapters(Vec<(f64, Option<String>)>),
    /// The sound outputs there are: mpv's name and the one to show.
    Devices(Vec<(String, String)>),
    /// A picture was saved: where, and the quarter turns clockwise it is shown with (the file has it as
    /// the film stores it); or why not.
    PictureSaved(Result<(PathBuf, u8), String>),
    /// What plays is a live link: it has no end, and [`VideoEvent::Duration`] is how far it came.
    Live,
    /// A recording ended and its file is whole as far as it goes; or what mpv said against it.
    Recorded(Result<(), String>),
    /// The film waits for its data: a seek is under way, or a slow source has not kept up.
    Waiting(bool),
    /// What is opening is a disc: what is on it, which part plays, and whether its own menu can be shown.
    Disc {
        disc: Disc,
        pick: Pick,
        menu: bool,
    },
    /// The disc went to another title by itself or from its menu ([`Disc::edition`]).
    DiscTitle(i64),
    /// The disc's own menu is on screen: arrows, Enter and the mouse are its ([`VideoEngine::disc_key`]).
    DiscMenu(bool),
    /// The file played to its end (the last frame stays, paused).
    Ended,
    /// The file could not be played (mpv's own message).
    Failed {
        path: PathBuf,
        message: String,
    },
    /// A new frame is in [`Frames`] (at most one outstanding: see [`Frames::take`]).
    Frame,
}

/// A video engine (mpv in the app; a recording fake in tests). Every call returns at once: work
/// is queued to the engine's threads, results come back as [`VideoEvent`]s.
pub trait VideoEngine: Send + Sync {
    /// Plays `path` (replacing what plays) from `start` seconds, paused or not.
    fn load(&self, path: &Path, start: f64, paused: bool) {
        self.load_part(path, Pick::Film, start, paused);
    }
    /// The same for one part of a disc; of a file it is the whole.
    fn load_part(&self, path: &Path, pick: Pick, start: f64, paused: bool);
    /// A key or the mouse for the disc's own menu.
    fn disc_key(&self, key: crate::disc::Key);
    fn set_paused(&self, paused: bool);
    /// Seeks to `secs`; `exact` (a click, a key, the drag's release) or to a keyframe (while
    /// dragging: fast).
    fn seek(&self, secs: f64, exact: bool);
    /// One frame forward (`true`) or back; pauses.
    fn frame_step(&self, forward: bool);
    fn set_speed(&self, speed: f64);
    /// Sets mpv's A-B loop points (`ab-loop-a`, `ab-loop-b`; `None` clears the point).
    fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>);
    /// Toggles single-file looping (`loop-file`: `"inf"` / `"no"`).
    fn set_loop_file(&self, on: bool);
    fn set_volume(&self, percent: u8);
    fn set_muted(&self, muted: bool);
    /// The audio track (`None`: no audio).
    fn set_audio(&self, id: Option<i64>);
    /// The subtitle track (`None`: off).
    fn set_subtitle(&self, id: Option<i64>);
    /// Adds a subtitle file and selects it.
    fn add_subtitle(&self, path: &Path);
    /// Adds a sound file (a dub, a commentary) to the film and plays it.
    fn add_sound(&self, path: &Path);
    /// Which speakers the sound goes to.
    fn set_speakers(&self, to: Speakers);
    /// Quiet parts made louder, loud ones not.
    fn set_even_sound(&self, on: bool);
    fn set_hwdec(&self, on: bool);
    /// The subtitles' place, % of the picture's height from its top (mpv `sub-pos`; 100 = its
    /// default, at the bottom): raised over the controls card while it shows.
    fn set_subtitle_position(&self, percent: u32);
    /// The subtitles' delay (s): positive shows them later (mpv `sub-delay`).
    fn set_subtitle_delay(&self, secs: f64);
    /// The subtitles' size, 1.0 as the film or mpv has it (mpv `sub-scale`).
    fn set_subtitle_scale(&self, scale: f64);
    /// A second subtitle at the picture's other end (`None`: off).
    fn set_second_subtitle(&self, id: Option<i64>);
    fn set_subtitle_style(&self, style: &SubStyle);
    /// The picture's settings and shape; `smooth`: interlaced video is cleaned up.
    fn set_look(&self, look: &Look, smooth: bool);
    /// The equaliser's curve (`None`: off).
    fn set_equaliser(&self, gains: Option<Gains>);
    /// The sound's delay (s): positive plays it later.
    fn set_audio_delay(&self, secs: f64);
    /// Where the sound plays, as [`VideoEvent::Devices`] names it (empty: the system's choice).
    fn set_audio_device(&self, name: &str);
    /// Asks for [`VideoEvent::Devices`], now and on every change.
    fn watch_devices(&self);
    /// The film's frame on screen, whole, as the PNG file `to` ([`VideoEvent::PictureSaved`] says how it
    /// went). `to` is written over: give a name nothing has.
    fn save_picture(&self, to: &Path);
    /// Writes the live link that plays into `to`, from the picture on screen until [`VideoEngine::record_stop`] or
    /// its end ([`VideoEvent::Recorded`] says it is whole). The ending of `to` is the kind of file.
    fn record(&self, to: &Path);
    fn record_stop(&self);
    /// The film's size preset, zoom and pan (docs/specs/video-zoom.md). Anything but Fit at 100 %
    /// makes the engine render at the stage's size, so the stage is filled by mpv itself.
    fn set_view(&self, view: crate::video_view::View);
    /// Whether position events are wanted (the chrome is shown).
    fn want_position(&self, wanted: bool);
    /// Stops playback (the engine stays).
    fn stop(&self);
    /// Where the frames arrive.
    fn frames(&self) -> Arc<Frames>;
}

/// How much light a film's picture holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Range {
    #[default]
    Standard,
    Hdr10,
    Hlg,
}

/// One rendered frame: `rgb0` rows (`R, G, B, x` bytes), `stride` bytes apart.
#[derive(Debug, Default)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub stride: usize,
    /// Increases with every published frame (the surface uploads a frame once).
    pub seq: u64,
    /// Quarter turns clockwise the picture is shown with (0..=3): the film's rotation flag.
    /// mpv's software renderer does not apply it, so `data` is as stored and the surface turns it.
    pub turns: u8,
    /// The rows; empty when the picture is on the graphics card ([`Frame::card`]).
    pub data: Vec<u8>,
    pub card: Option<CardFrame>,
}

/// A frame that stayed on the graphics card (ADR 0029).
#[derive(Debug, Clone)]
pub struct CardFrame {
    pub ring: Arc<CardRing>,
    /// Which of the ring's textures holds it.
    pub slot: usize,
    /// It is finished when the ring's fence reaches this.
    pub value: u64,
}

/// Textures of one size the video engine fills in turn and the app opens on its own device.
#[derive(Debug)]
pub struct CardRing {
    /// Process-unique: the app opens each ring once.
    pub id: u64,
    pub width: u32,
    pub height: u32,
    /// The system's handles of the textures and of the fence (Windows: NT handles, closed with it).
    pub textures: [isize; CardRing::LEN],
    pub fence: isize,
    last: AtomicU8,
    shown: AtomicU8,
}

impl CardRing {
    /// One shown, one newest, one free to draw into.
    pub const LEN: usize = 3;

    pub fn new(
        width: u32,
        height: u32,
        textures: [isize; CardRing::LEN],
        fence: isize,
    ) -> CardRing {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        CardRing {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            textures,
            fence,
            last: AtomicU8::new(0),
            shown: AtomicU8::new(0),
        }
    }

    /// The texture to draw the next frame into: neither the newest frame's nor the one shown.
    pub fn next(&self) -> usize {
        let taken = [
            self.last.load(Ordering::Acquire),
            self.shown.load(Ordering::Acquire),
        ];
        let free = (0..Self::LEN as u8)
            .find(|s| !taken.contains(s))
            .unwrap_or_default();
        self.last.store(free, Ordering::Release);
        usize::from(free)
    }

    /// The app draws from this texture from now on.
    pub fn show(&self, slot: usize) {
        self.shown.store(slot as u8, Ordering::Release);
    }
}

#[cfg(windows)]
impl Drop for CardRing {
    fn drop(&mut self) {
        for h in self.textures.into_iter().chain([self.fence]) {
            // SAFETY: handles this ring owns, closed once.
            let _ = unsafe {
                windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(
                    h as *mut std::ffi::c_void,
                ))
            };
        }
    }
}

impl Frame {
    /// Hands `put` the picture as tightly packed `RGBA` rows, turned by [`Frame::turns`] (the CPU
    /// renderer's copy: it has no shader to turn it); the size it makes. Pixels are copied as
    /// they are (the fourth byte is not touched).
    pub fn pack_turned(&self, mut put: impl FnMut(&[u8])) -> (u32, u32) {
        if self.data.is_empty() {
            return (0, 0);
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let px = |x: usize, y: usize| &self.data[y * self.stride + x * 4..][..4];
        match self.turns % 4 {
            0 => (0..h).for_each(|y| put(&self.data[y * self.stride..][..w * 4])),
            // (the turned picture's pixel (x, y) is the stored one the clockwise turn put there)
            1 => (0..w).for_each(|y| (0..h).for_each(|x| put(px(y, h - 1 - x)))),
            2 => (0..h).for_each(|y| (0..w).for_each(|x| put(px(w - 1 - x, h - 1 - y)))),
            _ => (0..w).for_each(|y| (0..h).for_each(|x| put(px(w - 1 - y, x)))),
        }
        match self.turns % 2 {
            1 => (self.height, self.width),
            _ => (self.width, self.height),
        }
    }

    /// Makes room for `w × h` (rows of 64-byte multiples); reuses the buffer when it fits.
    pub fn reserve(&mut self, w: u32, h: u32) {
        let stride = (w as usize * 4).next_multiple_of(64);
        let len = stride * h as usize;
        self.width = w;
        self.height = h;
        self.stride = stride;
        if self.data.len() != len {
            // (only when the size changes: a resize, another film; never per frame)
            self.data.resize(len, 0);
            // a much smaller size (fullscreen 4K left) gives the rest back
            if self.data.capacity() > len.saturating_mul(2) {
                self.data.shrink_to_fit();
            }
        }
    }
}

/// What the video surface uploaded last: which [`Frames`] (each engine makes its own) and its
/// frame's `seq`. A new `Frames` starts its `seq` again, so the pair is what says "seen".
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    frames: u64,
    seq: u64,
}

#[derive(Default)]
struct Wake {
    /// mpv asked for a render (its update callback).
    update: bool,
    /// The target size changed: render the current frame again.
    resized: bool,
    /// Until then nothing mpv draws is shown ([`Frames::quiet`]).
    quiet: Option<std::time::Instant>,
    stop: bool,
}

/// The hand-over between the render thread and the app's video surface (ADR 0012 §4): the
/// newest frame (the front of two reused buffers), the size the surface wants, and the render
/// thread's wake-up. The surface reads under the lock; the render thread only swaps under it.
pub struct Frames {
    /// This instance's id (process-unique): the surface's [`Seen`] belongs to one `Frames`.
    id: u64,
    /// Frames were rendered at 2 × 2 while nobody took them (minimised): the next take asks the
    /// render thread for the current frame again, so a paused film shows its real picture.
    unseen: AtomicBool,
    /// A file is loading: frames still rendered from the file it replaces are not published
    /// (set with the blank frame under the `front` lock; cleared when the new file loaded).
    loading: AtomicBool,
    front: Mutex<Frame>,
    /// The surface's size in physical px (`w << 32 | h`; 0: not drawn yet).
    target: AtomicU64,
    /// The video's display size (`w << 32 | h`; 0: no video yet), from mpv's `dwidth`/`dheight`
    /// (as stored: mpv does not swap it for a rotated film).
    video: AtomicU64,
    /// Render at the target's size (a size preset or a zoom is set: mpv fills the stage itself).
    full: AtomicBool,
    /// The film's rotation flag in quarter turns clockwise (0..=3), from mpv's
    /// `video-dec-params/rotate`: an iPhone's portrait film is stored sideways and flagged 90.
    turns: AtomicU8,
    /// What the user turned the film by, on top of its flag ([`Frames::turn`]).
    extra: AtomicU8,
    /// The film's range of light ([`Range`]), from mpv's `video-params/gamma`.
    range: AtomicU8,
    /// A [`VideoEvent::Frame`] is out and no frame was taken since (one wake-up at a time).
    pending: AtomicBool,
    /// Published frames, ever (`--self-test-video`, the perf numbers).
    published: AtomicU64,
    /// The shortest time between two published frames (µs; 0: every frame). The floating
    /// player's small card and a hidden window ask for fewer (each published frame costs the app
    /// an update, a view and a redraw).
    gap_us: AtomicU64,
    /// The app cannot open the card's textures: frames come as bytes.
    read_back: AtomicBool,
    wake: Mutex<Wake>,
    cv: Condvar,
}

impl Default for Frames {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Frames {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            loading: AtomicBool::new(false),
            unseen: AtomicBool::new(false),
            front: Mutex::default(),
            target: AtomicU64::default(),
            video: AtomicU64::default(),
            full: AtomicBool::default(),
            turns: AtomicU8::default(),
            extra: AtomicU8::default(),
            range: AtomicU8::default(),
            pending: AtomicBool::default(),
            published: AtomicU64::default(),
            gap_us: AtomicU64::default(),
            read_back: AtomicBool::default(),
            wake: Mutex::default(),
            cv: Condvar::new(),
        }
    }
}

fn pack(w: u32, h: u32) -> u64 {
    (u64::from(w) << 32) | u64::from(h)
}

fn unpack(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

impl Frames {
    pub fn new() -> Arc<Frames> {
        Arc::new(Frames::default())
    }

    /// Publishes at most `fps` frames a second (`None`: every frame mpv makes). Frames in
    /// between are still rendered (mpv needs them taken) but at 2 × 2 and not published.
    pub fn set_max_rate(&self, fps: Option<u32>) {
        let gap = fps
            .filter(|f| *f > 0)
            .map_or(0, |f| 1_000_000 / u64::from(f));
        self.gap_us.store(gap, Ordering::Relaxed);
    }

    /// The shortest time between two published frames (zero: no limit).
    pub fn gap(&self) -> std::time::Duration {
        std::time::Duration::from_micros(self.gap_us.load(Ordering::Relaxed))
    }

    /// A frame came on the graphics card and the app cannot use it there (its window is drawn by
    /// another card, or by the processor): the current frame again, and every later one, as bytes.
    pub fn refuse_card(&self) {
        if !self.read_back.swap(true, Ordering::Relaxed) {
            self.signal(|w| w.resized = true);
        }
    }

    pub fn reads_back(&self) -> bool {
        self.read_back.load(Ordering::Relaxed)
    }

    /// The surface's size (physical px): the next render fits the video into it.
    pub fn set_target(&self, w: u32, h: u32) {
        let v = pack(w, h);
        if self.target.swap(v, Ordering::Relaxed) != v {
            self.signal(|w| w.resized = true);
        }
    }

    /// Render at the target's size (`true`) or the video's fitted size (`false`, the default).
    pub fn set_full(&self, full: bool) {
        if self.full.swap(full, Ordering::Relaxed) != full {
            self.signal(|w| w.resized = true);
        }
    }

    pub fn full(&self) -> bool {
        self.full.load(Ordering::Relaxed)
    }

    pub fn target(&self) -> (u32, u32) {
        unpack(self.target.load(Ordering::Relaxed))
    }

    /// The video's display size (the engine's event thread; tests).
    pub fn set_video(&self, w: u32, h: u32) {
        let v = pack(w, h);
        if self.video.swap(v, Ordering::Relaxed) != v {
            self.signal(|w| w.resized = true);
        }
    }

    pub fn video(&self) -> (u32, u32) {
        unpack(self.video.load(Ordering::Relaxed))
    }

    /// The film's rotation flag, in degrees clockwise (mpv's `rotate`). Only the quarter turns
    /// are kept; any other angle shows as stored.
    pub fn set_rotate(&self, degrees: i64) {
        let turns = match degrees.rem_euclid(360) {
            d if d % 90 == 0 => (d / 90) as u8,
            _ => 0,
        };
        if self.turns.swap(turns, Ordering::Relaxed) != turns {
            self.signal(|w| w.resized = true);
        }
    }

    /// Turns the picture `quarters` clockwise on top of the film's own flag, until told otherwise (a new
    /// film does not change it).
    pub fn turn(&self, quarters: u8) {
        if self.extra.swap(quarters % 4, Ordering::Relaxed) != quarters % 4 {
            self.signal(|w| w.resized = true);
        }
    }

    /// Quarter turns clockwise the picture is shown with (0..=3).
    pub fn turns(&self) -> u8 {
        (self.turns.load(Ordering::Relaxed) + self.extra.load(Ordering::Relaxed)) % 4
    }

    /// The film's picture is in this range of light.
    pub fn range(&self) -> Range {
        match self.range.load(Ordering::Relaxed) {
            1 => Range::Hdr10,
            2 => Range::Hlg,
            _ => Range::Standard,
        }
    }

    /// From mpv's name of the film's transfer curve.
    #[doc(hidden)]
    pub fn set_range(&self, gamma: &str) {
        let range = match gamma {
            "pq" => 1,
            "hlg" => 2,
            _ => 0,
        };
        self.range.store(range, Ordering::Relaxed);
    }

    /// The size the picture is shown at: the video's, width and height swapped for a quarter turn
    /// (layout, fitting, the subtitle lift).
    pub fn display(&self) -> (u32, u32) {
        turned(self.video(), self.turns())
    }

    /// The newest frame, locked, if it is newer than `seen`; taking it allows the next wake-up.
    pub fn take(&self, seen: u64) -> Option<MutexGuard<'_, Frame>> {
        self.taken();
        let f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        (f.seq > seen).then_some(f)
    }

    /// The newest frame for the surface, if it has not uploaded it yet. A `Frames` other than
    /// the one `seen` belongs to (the Player was closed and opened again: a new engine) gives
    /// its front at once, blank or not, so the old film's texture is never drawn again.
    pub fn take_new(&self, seen: &mut Seen) -> Option<MutexGuard<'_, Frame>> {
        self.taken();
        let f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        let other = seen.frames != self.id;
        if !(other || f.seq > seen.seq) {
            return None;
        }
        *seen = Seen {
            frames: self.id,
            seq: f.seq,
        };
        Some(f)
    }

    /// A take: the next wake-up may come; after unseen renders, the current frame again.
    fn taken(&self) {
        self.pending.store(false, Ordering::Release);
        if self.unseen.swap(false, Ordering::AcqRel) {
            self.signal(|w| w.resized = true);
        }
    }

    /// The render thread rendered a frame at 2 × 2 that nobody will see (see `unseen`).
    pub(crate) fn mark_unseen(&self) {
        self.unseen.store(true, Ordering::Release);
    }

    /// A wake-up is out and no frame was taken since (the window does not draw: minimised).
    pub fn waiting(&self) -> bool {
        self.pending.load(Ordering::Acquire)
    }

    /// Frames published so far.
    pub fn published(&self) -> u64 {
        self.published.load(Ordering::Relaxed)
    }

    /// Nothing to show (a new file is loading): the surface draws the black stage.
    pub fn blank(&self) {
        let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
        f.width = 0;
        f.height = 0;
        f.seq += 1;
    }

    /// A new file is loading (AC-VIDEO-2): the stage goes black, the old video's size is
    /// forgotten (a resize does not render its frame again), and nothing is published until
    /// [`Frames::loaded`] — frames mpv still renders from the file being replaced never show.
    pub fn begin_load(&self) {
        {
            let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
            self.loading.store(true, Ordering::Release);
            f.width = 0;
            f.height = 0;
            f.seq += 1;
        }
        self.video.store(0, Ordering::Relaxed);
        self.turns.store(0, Ordering::Relaxed);
    }

    /// The film playing opens again (at another place): its last frame stays on screen until
    /// [`Frames::loaded`], and nothing in between is shown.
    pub fn hold(&self) {
        let _front = self.front.lock().unwrap_or_else(|e| e.into_inner());
        self.loading.store(true, Ordering::Release);
    }

    /// The file loaded: its frames are published again (and the current one rendered again,
    /// in case it came while the gate was shut).
    pub fn loaded(&self) {
        if self.loading.swap(false, Ordering::AcqRel) {
            self.signal(|w| w.resized = true);
        }
    }

    /// Swaps `back` in as the newest frame (no copy, no allocation); `true` when the app should
    /// be woken (no wake-up is outstanding). While a file loads nothing is published.
    pub fn publish(&self, back: &mut Frame) -> bool {
        {
            let mut f = self.front.lock().unwrap_or_else(|e| e.into_inner());
            if self.loading.load(Ordering::Acquire) {
                return false;
            }
            back.seq = f.seq + 1;
            std::mem::swap(&mut *f, back);
        }
        self.published.fetch_add(1, Ordering::Relaxed);
        !self.pending.swap(true, Ordering::AcqRel)
    }

    /// mpv's update callback (any thread; must not call mpv).
    pub(crate) fn mpv_update(&self) {
        self.signal(|w| w.update = true);
    }

    pub(crate) fn stop(&self) {
        self.signal(|w| w.stop = true);
    }

    fn signal(&self, f: impl FnOnce(&mut Wake)) {
        let mut w = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut w);
        self.cv.notify_one();
    }

    /// The last picture stays on screen for `length`, then the current frame is drawn again. mpv takes
    /// the numbers of a new geometry one at a time, and would draw the halves of a change too.
    pub(crate) fn quiet(&self, length: std::time::Duration) {
        let until = std::time::Instant::now() + length;
        self.signal(|w| w.quiet = Some(until));
    }

    /// The current frame is drawn again.
    pub(crate) fn again(&self) {
        self.signal(|w| w.resized = true);
    }

    pub(crate) fn is_quiet(&self) -> bool {
        let w = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        w.quiet.is_some()
    }

    /// The render thread's wait (it sleeps until mpv or the surface asks; a timeout only to end a
    /// [`Frames::quiet`]): `None` = stop, `Some(resized)` = render (`resized`: even without a new
    /// frame).
    pub(crate) fn wait(&self) -> Option<bool> {
        let mut w = self.wake.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if w.stop {
                return None;
            }
            let left = w
                .quiet
                .map(|t| t.saturating_duration_since(std::time::Instant::now()));
            if left.is_some_and(|l| l.is_zero()) {
                w.quiet = None;
                w.resized = true;
            }
            // (a resize waits for the end of the quiet, which draws the frame again anyway)
            if w.update || (w.resized && w.quiet.is_none()) {
                break;
            }
            w = match left {
                Some(l) if w.quiet.is_some() => {
                    let r = self.cv.wait_timeout(w, l);
                    r.unwrap_or_else(|e| e.into_inner()).0
                }
                _ => self.cv.wait(w).unwrap_or_else(|e| e.into_inner()),
            };
        }
        let resized = w.resized;
        w.update = false;
        w.resized = false;
        Some(resized)
    }
}

/// `size` as shown after `turns` quarter turns: width and height swap on an odd count.
pub fn turned(size: (u32, u32), turns: u8) -> (u32, u32) {
    match turns % 2 {
        1 => (size.1, size.0),
        _ => size,
    }
}

/// The render size: the video's display size fitted into the target, never larger than the
/// video (`None` while either is unknown).
pub fn fit(video: (u32, u32), target: (u32, u32)) -> Option<(u32, u32)> {
    let (vw, vh) = video;
    if vw == 0 || vh == 0 {
        return None;
    }
    // (before the surface has drawn: the video's own size, capped at 1920 × 1080)
    let (tw, th) = match target {
        (0, _) | (_, 0) => (1920, 1080),
        t => t,
    };
    let s = (f64::from(tw) / f64::from(vw))
        .min(f64::from(th) / f64::from(vh))
        .min(1.0);
    let w = ((f64::from(vw) * s).round() as u32).max(1);
    let h = ((f64::from(vh) * s).round() as u32).max(1);
    Some((w, h))
}

/// The size to render at: the stage's own when `full` and it is known, else [`fit`].
pub fn render_size(video: (u32, u32), target: (u32, u32), full: bool) -> Option<(u32, u32)> {
    match (full, target) {
        (true, (w, h)) if w > 0 && h > 0 && video.0 > 0 && video.1 > 0 => Some((w, h)),
        _ => fit(video, target),
    }
}

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;

/// A frame ready at `now` is held back: the last one was published less than `gap` before
/// (`Frames::set_max_rate`).
pub fn throttled(
    last: Option<std::time::Instant>,
    now: std::time::Instant,
    gap: std::time::Duration,
) -> bool {
    !gap.is_zero() && last.is_some_and(|t| now.saturating_duration_since(t) < gap)
}

#[cfg(test)]
#[path = "video_rate_tests.rs"]
mod rate_tests;
