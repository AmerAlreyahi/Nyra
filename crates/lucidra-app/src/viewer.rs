// SPDX-License-Identifier: GPL-3.0-or-later
//! The image viewer's state and logic in the app (docs/specs/image-viewer.md, ADR 0011): the
//! opened image and its folder, the ±2 window of decoded neighbours (an LRU with a byte budget),
//! the decode pool (started on the first open) and its one channel back to iced, the view
//! (zoom, pan, quarter turns, flip), the chrome's auto-hide, zen, fullscreen and the info panel.
//!
//! Nothing here reads the disk or decodes on the UI thread: the folder listing runs on a thread
//! of its own, every decode on the pool, and each level reaches the screen through
//! `image::allocate` (iced uploads it off the render thread) before it replaces the shown one.
pub mod anim;
pub mod slideshow;
pub mod zoom;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use iced::widget::image::Handle;
use iced::{Point, Size, Subscription, Task, Vector, window};
use iced_runtime::image::Allocation;
use lucidra_core::settings;
use lucidra_kit::anim::Slide;
use lucidra_kit::motion::Moving;

use crate::hover::Hover;
use crate::library::Cover;
use lucidra_kit::info_panel::Histogram;
use lucidra_media::image::cache::ByteLru;
use lucidra_media::image::folder::{self, Siblings};
use lucidra_media::image::heic;
use lucidra_media::image::{self as media, Error, Header, Meta, Pool, Step, Ticket};

/// Images decoded on each side of the current one (AC-VIEW-3).
pub const NEIGHBOURS: usize = 2;
/// Decoded pixels kept for going back (the window itself is never evicted).
pub const BUDGET: usize = 256 << 20;
/// The chrome hides after this long without pointer movement (`CHROME_IDLE`).
pub const IDLE: Duration = lucidra_kit::motion::IDLE;

/// The chrome regions the pointer can rest on (`Msg::Over`; one bit each in `Viewer::over`).
pub mod region {
    pub const TOP: u8 = 0;
    pub const TOOLBAR: u8 = 1;
    pub const SIDES: u8 = 2;
    pub const MINIMAP: u8 = 3;
}

/// Which end a step wrapped to (the note `Viewer::note` shows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    First,
    Last,
}

/// How long the wrap note stays.
// motion-lively: move to motion.rs
pub const NOTE_FOR: Duration = lucidra_kit::motion::NOTE_FOR;

/// The levels of an image, worst to best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    /// The library grid's thumbnail, shown at once while the photo decodes (AC-FO-1).
    Thumb,
    Preview,
    Screen,
    Full,
}

/// A decoded level on its way to (or on) the GPU.
#[derive(Debug, Clone)]
pub struct Level {
    pub stage: Stage,
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
    /// Mirrored left to right (the view's flip).
    pub flipped: bool,
    /// Held while shown or cached: the texture stays on the GPU (ADR 0011 §5).
    alloc: Option<Allocation>,
    /// A small copy for the chrome's glass to frost (`glass::backdrop_copy`, made on the pool;
    /// the preview and screen levels: the full level shows the screen level's).
    pub backdrop: Option<Handle>,
}

impl Level {
    pub fn bytes(&self) -> usize {
        self.width as usize * self.height as usize * 4
    }
}

/// What the pool sends back (one channel, ADR 0011 §5).
#[derive(Debug, Clone)]
pub enum Done {
    Header(PathBuf, u64, Header),
    Level {
        path: PathBuf,
        generation: u64,
        level: Level,
        /// Screen level only: a pixel is not opaque (the checker stage).
        alpha: Option<bool>,
        histogram: Option<Histogram>,
    },
    Meta(PathBuf, u64, Meta),
    /// A neighbour RAW had no usable embedded preview (AC-RAW-5: never full-developed as a
    /// neighbour; will develop if it becomes current).
    Deferred(PathBuf, u64),
    /// A job failed: the open (`Stage::Screen`: header, preview, screen level) or the full level.
    Failed(PathBuf, u64, Error, Stage),
    /// The file is an animated GIF, WebP or APNG (`docs/specs/animated.md`, AC-AN-1).
    Animated(
        PathBuf,
        u64,
        media::anim::AnimInfo,
        media::decode::SharedSource,
    ),
    /// Pool result for active animated playback.
    Anim(anim::AnimDone),
}

/// One image the Viewer holds (the current one, a neighbour, or one kept for going back).
#[derive(Debug, Default)]
pub struct Slot {
    generation: u64,
    ticket: Option<Ticket>,
    full_ticket: Option<Ticket>,
    /// The stage size (device px) the screen level was asked for.
    asked: (u32, u32),
    /// The screen level asked for is decoded, and on its way to the card.
    coming: bool,
    full_asked: bool,
    flip_asked: bool,
    /// Neighbour RAW had no ≥ 640 px preview: skip neighbour retries until it becomes current.
    preview_missing: bool,
    /// `ticket` was submitted as current (`allow_raw_develop = true`): if it becomes a neighbour
    /// before delivering a level, `leave_full()` cancels it when it is a RAW so a preview-less RAW
    /// develop never keeps running for a neighbour (review should-fix 4, re-review LOW).
    open_allows_develop: bool,
    /// Path extension names a RAW format (used by `leave_full()` when `header` has not arrived yet
    /// so non-RAW opens are never cancelled as neighbours).
    open_is_raw: bool,
    /// Its jobs were cancelled: results still in flight are dropped, and the next request gets
    /// a new generation.
    stale: bool,
    pub header: Option<Header>,
    /// The best level on the GPU (what is drawn).
    pub level: Option<Level>,
    /// The screen level, kept while the full level is drawn: the slot goes back to it when it
    /// stops being current (review should-fix 6).
    spare: Option<Level>,
    pub meta: Option<Meta>,
    pub histogram: Option<Histogram>,
    pub alpha: bool,
    pub error: Option<Error>,
    /// Present only for multi-frame GIF / WebP / APNG files (`None` for still images).
    pub anim_info: Option<media::anim::AnimInfo>,
}

impl Slot {
    /// The small copy the chrome's glass frosts: the drawn level's, else (the full level) the
    /// screen level's kept beside it.
    pub fn backdrop(&self) -> Option<&Handle> {
        let own = self.level.as_ref().and_then(|l| l.backdrop.as_ref());
        own.or_else(|| self.spare.as_ref().and_then(|l| l.backdrop.as_ref()))
    }

    /// The image's display size: the header's dimensions when known, else the decoded level's.
    pub fn image_size(&self) -> Option<Size> {
        let level = self.level.as_ref()?;
        Some(
            self.header
                .map_or(Size::new(level.width as f32, level.height as f32), |h| {
                    Size::new(h.width as f32, h.height as f32)
                }),
        )
    }

    /// Its jobs stop (queued ones are skipped, running ones stop between stages, results in
    /// flight are dropped) and an error is forgotten: the next visit tries again (breaker 8).
    fn cancel(&mut self) {
        self.coming = false;
        for t in [self.ticket.take(), self.full_ticket.take()]
            .into_iter()
            .flatten()
        {
            t.cancel();
        }
        self.full_asked = false;
        self.flip_asked = false;
        self.preview_missing = false;
        self.open_allows_develop = false;
        self.open_is_raw = false;
        self.stale = true;
        self.error = None;
    }

    /// Not current any more: no full-level job (including an in-flight direct RAW develop started
    /// while current, review should-fix 4), and the full level gives way to the screen level (or
    /// to none: the window asks for the screen level again).
    fn leave_full(&mut self) {
        if let Some(t) = self.full_ticket.take() {
            t.cancel();
        }
        self.full_asked = false;
        let is_raw = self
            .header
            .map_or(self.open_is_raw, |h| h.format == media::Format::Raw);
        if self.open_allows_develop && self.level.is_none() && is_raw {
            if let Some(t) = self.ticket.take() {
                t.cancel();
            }
            self.open_allows_develop = false;
            self.stale = true;
        }
        if self.level.as_ref().is_some_and(|l| l.stage == Stage::Full) {
            self.level = self.spare.take();
            self.asked = (0, 0);
        }
    }

    fn bytes(&self) -> usize {
        [&self.level, &self.spare]
            .into_iter()
            .flatten()
            .map(Level::bytes)
            .sum()
    }
}

/// The view's quarter turns and flip of one image, on top of the pixels as first decoded. The
/// turns are written to the file as well (`files::turn`), the flip is the view's only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Turn {
    pub quarters: u8,
    pub flip: bool,
    /// The quarters the file has gained since its photo was first decoded: a decode of it now
    /// takes them back off, so `quarters` still holds.
    pub saved: u8,
}

/// Where to go in the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Next,
    Previous,
    First,
    Last,
}

/// The Viewer's keys (`on_event`; they act only while the Viewer is shown with no dialog).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// ← and → as pressed (mirrored in RTL: → is previous there).
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    ZoomIn,
    ZoomOut,
    Fit,
    Fill,
    Actual,
    Double,
    RotateCw,
    RotateCcw,
    Info,
    Zen,
    Fullscreen,
    /// F5: start / stop the slideshow (AC-SS-1).
    Slideshow,
    /// Space / Shift+Space: the next / previous photo (never mirrored: not an arrow).
    /// While an animation is shown, Space toggles play/pause and Shift+Space still steps.
    NextPhoto,
    PreviousPhoto,
    /// `,` / `.`: step one animation frame backward / forward while paused (AC-AN-2).
    PrevFrame,
    NextFrame,
    /// Del (macOS: Cmd+Backspace): the shown photo to the OS trash.
    Trash,
    /// F2: rename the shown photo.
    Rename,
    /// Ctrl+Z: take back the last trash or rename (while its toast shows).
    Undo,
    /// Ctrl+D: the shown photo is a favourite, or no longer (AC-FAV-1).
    Favourite,
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// Show this file (from the command line, the dialog, a drop).
    Open(PathBuf),
    /// The folder of the opened file was listed (`generation` of the open).
    Listed(u64, Result<Siblings, String>),
    Done(Done),
    /// A level is on the GPU.
    Allocated(PathBuf, u64, Level),
    Go(Go),
    Key(Key),
    ZoomIn,
    ZoomOut,
    Zoom(zoom::Mode),
    Menu,
    MenuClose,
    Wheel {
        notches: f32,
        at: Point,
    },
    /// A double click on the photo: closer about that point, or back to the whole photo (owner
    /// 2026-12-23: "make it zoom"; it was full screen).
    Toggle(Point),
    /// The zoom menu's Lock zoom: the zoom stays across photos.
    LockZoom,
    /// A click on a fitted photo: the controls hide on purpose (zen), or come back (AC-UXF-2).
    Click,
    /// The second press of a double click: the first one's hide or show is taken back, so a
    /// double click only zooms.
    UndoClick,
    Pan(Vector),
    Viewport(Size),
    Scale(f32),
    Rotate(bool),
    Flip,
    Info,
    CloseInfo,
    Zen,
    Fullscreen,
    /// The pointer moved (window coordinates).
    Moved(Point),
    /// The pointer entered / left one of the chrome's regions (it never hides then).
    Over(u8, bool),
    /// A mouse button went down (`false`) or up (`true`) anywhere: activity, and a pan ends.
    Press(bool),
    Beat(Instant),
    /// A frame of the zoom glide's clock (only while one runs).
    Frame(Instant),
    /// Back to the library.
    Library,
    ShowInFolder,
    /// "Get the extension" on the missing-HEIC-decoder card (opens the Store on the click).
    GetDecoder,
    CopyPath,
    /// ♥ on or off for the shown photo (Ctrl+D, the toolbar, the menu): the app does it, it owns
    /// the library (AC-FAV-1).
    Favourite,
    Slideshow(slideshow::Msg),
    /// Animated GIF / WebP / APNG playback (`docs/specs/animated.md`).
    Anim(anim::Msg),
    /// Move to trash, Undo and rename (docs/specs/trash-rename.md).
    Files(files::Act),
}

/// What an update asks of the app beyond its task.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Effects {
    /// Save `settings.viewer`.
    pub save: bool,
    /// Files that left, came back or were renamed: the library follows.
    pub changed: Vec<files::Change>,
    /// Files the Viewer trashed and the place each had in its list: the app's one Undo stack
    /// takes them (they stay undoable after the Viewer closes).
    pub trashed: Vec<(std::path::PathBuf, usize)>,
    /// Del asked to trash this photo (and its place): the app shows the delete card first.
    pub ask_trash: Option<(std::path::PathBuf, usize)>,
}

/// The photo a step has just left, kept to be drawn while it fades and drifts out (`SLIDE`,
/// AC-ML-5): its texture, its size, how it was shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Ghost {
    pub handle: Handle,
    pub image: Size,
    pub view: zoom::View,
    pub turns: u8,
}

pub struct Viewer {
    /// The Viewer covers the window.
    pub shown: bool,
    /// The opened image's folder, in natural order, and where the current one is.
    pub files: Vec<PathBuf>,
    pub index: usize,
    /// The generation of the last open (a late folder listing for an older one is dropped).
    opened: u64,
    images: ByteLru<PathBuf, Slot>,
    turns: HashMap<PathBuf, Turn>,
    /// The stage (device px) the app's window opens at, for this long: a window that opens maximised
    /// says for a moment that it is as small as the one it returns to.
    opening: Option<((u32, u32), Instant)>,
    saves: files::Saves,
    pub view: zoom::View,
    /// Non-blocking snap dwell state for Fit/Fill during zoom gestures.
    pub(crate) zoom_snap: zoom::Snap,
    /// The zoom mode a photo opens at: `settings.viewer.zoom_mode` at start and when it is changed
    /// in Settings; the Viewer's own Fit / Fill / Actual size replace it until Nyra closes (AC-FW-3).
    pub default_mode: zoom::Mode,
    /// A zoom step gliding to `view` (AC-MR-4), and the view as drawn mid-glide; both `None` at
    /// rest, when `view` is what is drawn.
    pub glide: Option<zoom::Glide>,
    pub drawn: Option<zoom::View>,
    /// The stage (logical px) and the display's scale factor.
    pub viewport: Size,
    pub scale: f32,
    pub chrome: bool,
    pub(crate) last_move: Instant,
    last_at: Option<Point>,
    pub over: Hover,
    /// A pan (a drag of the photo) is in progress: the chrome stays.
    panning: bool,
    /// `(zen, chrome)` as a click on the photo found them: a double click puts them back.
    before_click: Option<(bool, bool)>,
    /// Where the controls were hidden on purpose (`zen`): `crate::hide`.
    by_hand: crate::hide::ByHand,
    /// The app holds the chrome up (the info panel, a menu or dialog over it, keyboard focus in
    /// a chrome control): set by the app before each update (AC-UXF-1).
    pub held: bool,
    pub menu: bool,
    /// "Back to the first photo": a step wrapped round the folder (AC-UXF-4), and when.
    // ponytail: appears and goes without a fade; motion-lively animates it.
    pub note: Option<(Instant, Wrap)>,
    /// The step in flight between two photos (AC-ML-5) and the photo it leaves.
    pub slide: Slide,
    pub ghost: Option<Ghost>,
    /// When the last step was taken: a step soon after it is a held key (no slide, AC-ML-5).
    last_step: Option<Instant>,
    /// The clock a step reads, when set (tests drive time with it: no sleeps); the wall clock if not.
    pub clock: Option<Instant>,
    /// A quarter turn in flight (`GLIDE`, AC-ML-5): how many quarter turns the photo is still
    /// short of the turn it was given (-1 at a clockwise press, gliding to 0).
    pub spin: lucidra_kit::anim::Glide<1>,
    pub zen: bool,
    pub fullscreen: bool,
    pub slideshow: slideshow::Slideshow,
    /// Animated GIF / WebP / APNG playback state (`active == false` for still images).
    pub anim: anim::AnimState,
    /// Del, Undo and the name field (docs/specs/trash-rename.md).
    pub edits: files::Edits,
    /// The OS's wallpaper (docs/specs/wallpaper.md): nothing until the app installs the real one at
    /// start, so a test never changes a machine's wallpaper; tests put the fake here.
    pub desktop: std::sync::Arc<dyn lucidra_platform::wallpaper::Desktop>,
    /// The photo whose card first said what the OS lacks for HEIC (AC-HC-5): the full text and
    /// the link show there; later HEIC photos get the short line.
    pub decoder_hint: Vec<(heic::Missing, PathBuf)>,
    /// The OS has a Store to send the user to (Windows); a test sets it to draw that card.
    pub decoder_store: bool,
    window: Option<window::Id>,
    pool: Option<Pool>,
    to_app: Option<mpsc::UnboundedSender<Done>>,
    /// The pool's channel id (the subscription's key).
    channel: u64,
    next_generation: u64,
    /// The levels held while a page grows in or a photo slides (`upload`).
    hold: upload::Hold,
}

impl Viewer {
    /// The card for `missing` on the current photo carries the full text and the link (AC-HC-5):
    /// no photo has claimed that kind yet (the first card shown is the one), or this one did.
    pub fn hint_here(&self, missing: heic::Missing) -> bool {
        match self.decoder_hint.iter().find(|(m, _)| *m == missing) {
            None => true,
            Some((_, p)) => Some(p) == self.current(),
        }
    }

    /// The photo on screen claims the hint of its own failure, once per kind: a prefetched
    /// neighbour or a stale job never does.
    pub(crate) fn claim_hint(&mut self) {
        let Some(Error::NoDecoder(m)) = self.slot().and_then(|s| s.error.as_ref()) else {
            return;
        };
        let m = *m;
        if self.decoder_hint.iter().all(|(k, _)| *k != m)
            && let Some(p) = self.current().cloned()
        {
            self.decoder_hint.push((m, p));
        }
    }
}

impl Default for Viewer {
    fn default() -> Self {
        Viewer {
            shown: false,
            files: Vec::new(),
            index: 0,
            opened: 0,
            images: ByteLru::new(BUDGET),
            turns: HashMap::new(),
            opening: None,
            saves: files::Saves::default(),
            view: zoom::View::default(),
            zoom_snap: zoom::Snap::default(),
            default_mode: zoom::Mode::Fit,
            glide: None,
            drawn: None,
            viewport: Size::new(1280.0, 800.0),
            scale: 1.0,
            chrome: true,
            last_move: Instant::now(),
            last_at: None,
            over: Hover::default(),
            panning: false,
            before_click: None,
            by_hand: crate::hide::ByHand::default(),
            held: false,
            menu: false,
            note: None,
            slide: Slide::idle(Instant::now()),
            ghost: None,
            last_step: None,
            clock: None,
            spin: lucidra_kit::anim::Glide::new([0.0], Instant::now()),
            zen: false,
            fullscreen: false,
            slideshow: slideshow::Slideshow::default(),
            anim: anim::AnimState::default(),
            edits: files::Edits::default(),
            desktop: std::sync::Arc::new(lucidra_platform::wallpaper::Unavailable),
            decoder_hint: Vec::new(),
            decoder_store: cfg!(windows),
            window: None,
            pool: None,
            to_app: None,
            channel: 0,
            next_generation: 0,
            hold: upload::Hold::default(),
        }
    }
}

/// The pool's results for the subscription to pick up: (channel id, receiver).
static DONE: Mutex<Option<(u64, mpsc::UnboundedReceiver<Done>)>> = Mutex::new(None);
/// Channel ids, unique in the process (a test may make several Viewers).
static NEXT_CHANNEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

// One part of the Viewer per file (ADR 0019); the children see this file's items and imports.
mod decode;
mod events;
pub mod files;
mod open;
mod pictures;
mod pose;
mod remote;
mod step;
pub(crate) mod upload;

pub use self::events::on_event;
use self::events::*;
pub use self::pictures::picture;
use self::pictures::*;

#[cfg(test)]
#[path = "viewer_tests.rs"]
mod tests;
