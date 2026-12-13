// SPDX-License-Identifier: GPL-3.0-or-later
//! The image viewer's state and logic in the app (docs/specs/image-viewer.md, ADR 0011): the
//! opened image and its folder, the ±2 window of decoded neighbours (an LRU with a byte budget),
//! the decode pool (started on the first open) and its one channel back to iced, the view
//! (zoom, pan, quarter turns, flip), the chrome's auto-hide, zen, fullscreen and the info panel.
//!
//! Nothing here reads the disk or decodes on the UI thread: the folder listing runs on a thread
//! of its own, every decode on the pool, and each level reaches the screen through
//! `image::allocate` (iced uploads it off the render thread) before it replaces the shown one.
pub mod zoom;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use iced::futures::channel::{mpsc, oneshot};
use iced::futures::{Stream, StreamExt};
use iced::widget::image::Handle;
use iced::{Point, Size, Subscription, Task, Vector, window};
use iced_runtime::image::{Allocation, allocate};
use lucidra_core::settings;
use lucidra_kit::anim::Slide;
use lucidra_kit::motion::Moving;

use crate::hover::Hover;
use crate::library::Cover;
use lucidra_kit::info_panel::Histogram;
use lucidra_media::image::cache::ByteLru;
use lucidra_media::image::folder::{self, Siblings};
use lucidra_media::image::{self as media, Error, Header, Meta, Pool, Step, Ticket};

/// Images decoded on each side of the current one (AC-VIEW-3).
pub const NEIGHBOURS: usize = 2;
/// Decoded pixels kept for going back (the window itself is never evicted).
pub const BUDGET: usize = 256 << 20;
/// The chrome hides after this long without pointer movement (`CHROME_IDLE`).
pub const IDLE: Duration = lucidra_kit::motion::IDLE;
/// In zen, a move into this band at the bottom brings the toolbar back.
pub const ZEN_EDGE: f32 = 80.0;
/// Pointer movement under this many px does not wake the chrome.
const MOVE_SLOP: f32 = 3.0;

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
}

/// One image the Viewer holds (the current one, a neighbour, or one kept for going back).
#[derive(Debug, Default)]
pub struct Slot {
    generation: u64,
    ticket: Option<Ticket>,
    full_ticket: Option<Ticket>,
    /// The stage size (device px) the screen level was asked for.
    asked: (u32, u32),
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
}

impl Slot {
    /// The small copy the chrome's glass frosts: the drawn level's, else (the full level) the
    /// screen level's kept beside it.
    pub fn backdrop(&self) -> Option<&Handle> {
        let own = self.level.as_ref().and_then(|l| l.backdrop.as_ref());
        own.or_else(|| self.spare.as_ref().and_then(|l| l.backdrop.as_ref()))
    }

    /// Its jobs stop (queued ones are skipped, running ones stop between stages, results in
    /// flight are dropped) and an error is forgotten: the next visit tries again (breaker 8).
    fn cancel(&mut self) {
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

/// The view's quarter turns and flip of one image (this session; never written to the file).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Turn {
    pub quarters: u8,
    pub flip: bool,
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
    Left,
    Right,
    Home,
    End,
    ZoomIn,
    ZoomOut,
    Fit,
    Actual,
    Double,
    RotateCw,
    RotateCcw,
    Info,
    Zen,
    Fullscreen,
    /// Space / Shift+Space: the next / previous photo (never mirrored: not an arrow).
    NextPhoto,
    PreviousPhoto,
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
    // ponytail: no gesture sends this since AC-UXF-3 (a double-click is fullscreen); the zoom
    // menu, the keys and the wheel zoom. Drop it with the glide tests that use it if the zoom
    // toggle stays unbound.
    Toggle(Point),
    /// A double-click on the photo: full screen (AC-UXF-3).
    DoubleClick,
    /// The zoom menu's Lock zoom: the zoom stays across photos.
    LockZoom,
    /// A click on a fitted photo: the controls hide on purpose (zen), or come back (AC-UXF-2).
    Click,
    /// The second press of a double click: the first one's hide or show is taken back, so a
    /// double click is full screen only (AC-UXF-3).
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
    CopyPath,
}

/// What an update asks of the app beyond its task.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Effects {
    /// Save `settings.viewer`.
    pub save: bool,
}

/// The photo a step has just left, kept to be drawn while it fades and drifts out (`SLIDE`,
/// AC-ML-5): its texture, its size, how it was shown.
#[derive(Debug, Clone)]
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
    pub view: zoom::View,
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
    window: Option<window::Id>,
    pool: Option<Pool>,
    to_app: Option<mpsc::UnboundedSender<Done>>,
    /// The pool's channel id (the subscription's key).
    channel: u64,
    next_generation: u64,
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
            view: zoom::View::default(),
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
            window: None,
            pool: None,
            to_app: None,
            channel: 0,
            next_generation: 0,
        }
    }
}

/// The pool's results for the subscription to pick up: (channel id, receiver).
static DONE: Mutex<Option<(u64, mpsc::UnboundedReceiver<Done>)>> = Mutex::new(None);
/// Channel ids, unique in the process (a test may make several Viewers).
static NEXT_CHANNEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Viewer {
    /// The current image's path.
    pub fn current(&self) -> Option<&PathBuf> {
        self.files.get(self.index)
    }

    /// The current image's slot.
    pub fn slot(&self) -> Option<&Slot> {
        self.images.peek(self.current()?)
    }

    /// The current image's turn.
    pub fn turn(&self) -> Turn {
        self.current()
            .and_then(|p| self.turns.get(p))
            .copied()
            .unwrap_or_default()
    }

    /// The current image's size as the view turns it (`None` until its header is read).
    pub fn turned(&self) -> Option<Size> {
        let h = self.slot()?.header?;
        let size = Size::new(h.width as f32, h.height as f32);
        Some(match self.turn().quarters % 2 {
            1 => Size::new(size.height, size.width),
            _ => size,
        })
    }

    /// The zoom shown (device px per image px), once the size is known (`None` over the error
    /// card: the zoom is dimmed there).
    pub fn zoom(&self) -> Option<f32> {
        let image = self.turned()?;
        let slot = self.slot()?;
        slot.level.as_ref()?;
        if slot.error.is_some() {
            return None;
        }
        Some(self.view.zoom(image, self.viewport, self.scale))
    }

    /// The view as drawn now: mid-glide, a frame of it; else the view itself.
    pub fn shown_view(&self) -> zoom::View {
        self.drawn.unwrap_or(self.view)
    }

    /// A zoom glide runs (the frame clock is wanted, only then).
    pub fn gliding(&self) -> bool {
        self.glide.is_some()
    }

    /// How many quarter turns the drawn photo is still short of its turn at `now` (0 at rest).
    pub fn spin_at(&self, now: Instant) -> f32 {
        self.spin.get(0, now)
    }

    /// A quarter turn is gliding (the frame clock is wanted, only then).
    pub fn spinning(&self, now: Instant) -> bool {
        lucidra_kit::motion::Moving::moving(&self.spin, now)
    }

    /// A step between two photos is sliding (the frame clock is wanted, only then).
    pub fn sliding(&self, now: Instant) -> bool {
        self.ghost.is_some() && self.slide.moving(now)
    }

    /// Lets go of the leaving photo once its slide is over (a frame of the clock).
    pub fn prune_slide(&mut self, now: Instant) {
        if !self.slide.moving(now) {
            self.ghost = None;
        }
    }

    /// The photo on the stage as it is now, to be drawn as the leaving one by the next step.
    fn ghost_now(&self) -> Option<Ghost> {
        let slot = self.slot()?;
        let level = slot.level.as_ref().filter(|_| slot.error.is_none())?;
        let h = slot.header?;
        Some(Ghost {
            handle: level.handle.clone(),
            image: Size::new(h.width as f32, h.height as f32),
            view: self.shown_view(),
            turns: self.turn().quarters,
        })
    }

    /// The glide ends at its target: drawn is the view (a new image, a rotate, a menu choice).
    fn snap(&mut self) {
        self.glide = None;
        self.drawn = None;
    }

    /// The stage changed under a glide (a resize, a scale change): a set zoom stays where it is
    /// drawn, so the picture does not jump; Fit and Fill are re-fitted to the new stage.
    fn stage_changed(&mut self) {
        match self.view.mode {
            zoom::Mode::Scale(_) => self.take_over(),
            _ => self.snap(),
        }
    }

    /// The user takes over mid-glide (a drag, a trackpad pinch): the view is what is drawn now,
    /// nothing jumps.
    fn take_over(&mut self) {
        if let Some(drawn) = self.drawn {
            self.view = drawn;
        }
        self.snap();
    }

    /// A zoom step: `change` moves `view` to its new target; the drawing glides there from
    /// where it is now over `ZOOM` (a step during a glide turns it from where it is; instant
    /// with reduced motion and on the CPU renderer).
    fn glide_step(&mut self, change: impl FnOnce(&mut zoom::View, Size, Size, f32)) {
        let Some(image) = self.turned() else { return };
        let (stage, sf) = (self.viewport, self.scale);
        let now = Instant::now();
        let from = self.shown_view().pose(image, stage, sf);
        // ponytail: a step during a glide restarts from the drawn position only (the speed is
        // not carried over: `Glide` has one spring per step); carry it when a held key feels stepped.
        // (a step of the ladder is taken from the target: quick wheel notches add up)
        change(&mut self.view, image, stage, sf);
        let to = self.view.pose(image, stage, sf);
        self.glide = zoom::Glide::new(from, to, now);
        self.drawn = self.glide.map(|g| zoom::View::posed(g.at(now)));
    }

    /// Something held the chrome and let go (a menu, a panel, a dialog closed): its idle clock
    /// starts again (AC-UXF-1).
    pub fn touch(&mut self) {
        self.last_move = Instant::now();
    }

    /// The chrome may hide by itself now (spec §9.2, AC-UXF-1): the pointer is over none of its
    /// regions, no menu / panel / dialog / focus holds it (`held`), no pan is going.
    pub fn may_hide(&self, held: bool) -> bool {
        self.shown
            && self.chrome
            && !self.zen
            && !self.over.any()
            && !self.panning
            && !self.menu
            && !held
            && self.slot().is_none_or(|s| s.error.is_none())
            && !self.files.is_empty()
    }

    /// The window opened: fullscreen and the scale factor act on it.
    pub fn opened_window(&mut self, id: window::Id) -> Task<Msg> {
        self.window = Some(id);
        window::scale_factor(id).map(Msg::Scale)
    }

    /// The pool's results, while the pool exists.
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        self.pool
            .is_some()
            .then(|| Subscription::run_with(self.channel, results).map(Msg::Done))
    }

    /// The Viewer comes up (a new open): chrome shown, zoom to fit.
    fn begin(&mut self, window: Size) -> u64 {
        crate::trace::start("photo asked for");
        if !self.shown && window.width > 0.0 && window.height > 0.0 {
            self.viewport = window;
        }
        self.shown = true;
        self.zen = false;
        self.menu = false;
        // (a region the pointer was on when the last Viewer closed never said it left; nor a
        // pan's button-up)
        self.over.clear();
        self.panning = false;
        // (a stop focused on the last page is not on this one)
        lucidra_kit::focus::release();
        self.chrome = true;
        self.last_move = Instant::now();
        self.view = zoom::View::default();
        self.snap();
        self.next_generation += 1;
        self.opened = self.next_generation;
        self.opened
    }

    /// Shows the first image of the folder `dir` (listed off the UI thread; an empty folder
    /// shows the empty state).
    pub fn open_folder(&mut self, dir: PathBuf, window: Size) -> Task<Msg> {
        let opened = self.begin(window);
        self.files.clear();
        self.index = 0;
        Task::perform(
            blocking(move || {
                folder::images_in(&dir)
                    .map(|files| Siblings { files, index: 0 })
                    .map_err(|e| e.to_string())
            }),
            move |r| Msg::Listed(opened, r.unwrap_or_else(|| Err("no thread".into()))),
        )
    }

    /// Shows `files[index]` with `files` as the sequence ← / → step through (the library's
    /// Timeline or folder order, AC-LIB-12); no folder listing.
    /// `cover` is the grid's thumbnail of that photo, drawn from the first frame (scaled up,
    /// the photo's own levels replace it as they arrive).
    pub fn open_list(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        window: Size,
        cover: Option<Cover>,
    ) -> Task<Msg> {
        if files.is_empty() {
            return Task::none();
        }
        let _ = self.begin(window);
        self.index = index.min(files.len() - 1);
        self.files = files;
        if let Some(cover) = cover {
            self.put_cover(cover);
        }
        self.want()
    }

    /// The current photo's slot starts with `cover` as its level (nothing to decode or upload:
    /// the grid already drew it, so its texture is on the GPU). Not for a flipped photo (the
    /// cover is not mirrored).
    fn put_cover(&mut self, cover: Cover) {
        let Some(path) = self.current().cloned() else {
            return;
        };
        if self.images.contains(&path) || self.turns.get(&path).is_some_and(|t| t.flip) {
            return;
        }
        self.next_generation += 1;
        let level = Level {
            stage: Stage::Thumb,
            width: cover.w,
            height: cover.h,
            // (the thumbnail is also the glass's backdrop until the photo's own copy is made)
            backdrop: Some(cover.handle.clone()),
            handle: cover.handle,
            flipped: false,
            alloc: None,
        };
        let bytes = level.bytes();
        let slot = Slot {
            generation: self.next_generation,
            level: Some(level),
            ..Slot::default()
        };
        self.images.insert(path, slot, bytes);
        crate::trace::mark("cover (grid thumbnail) set as the first level");
    }

    /// Shows the file `path` (the window size until the stage reports its own).
    pub fn open(&mut self, path: PathBuf, window: Size) -> Task<Msg> {
        let opened = self.begin(window);
        // the image first, its folder after (the listing never delays the first pixels)
        self.files = vec![path.clone()];
        self.index = 0;
        let decode = self.want();
        let list = Task::perform(
            blocking(move || folder::siblings(&path).map_err(|e| e.to_string())),
            move |r| Msg::Listed(opened, r.unwrap_or_else(|| Err("no thread".into()))),
        );
        Task::batch([decode, list])
    }

    /// Back to the library: every job cancelled, every image let go (idle RAM, AC-VIEW-7).
    pub fn close(&mut self) -> Task<Msg> {
        self.snap();
        self.spin = lucidra_kit::anim::Glide::new([0.0], Instant::now());
        self.shown = false;
        self.menu = false;
        self.over.clear();
        self.panning = false;
        self.note = None;
        self.ghost = None;
        self.zen = false;
        for (_, slot) in self.images.iter_mut() {
            slot.cancel();
        }
        self.images = ByteLru::new(BUDGET);
        self.files.clear();
        self.index = 0;
        // the pool stays (threads asleep on a condvar cost nothing); its channel too
        // (leaving the Viewer any way leaves full screen: the library is not a full-screen page)
        match self.fullscreen {
            true => self.set_fullscreen(false),
            false => Task::none(),
        }
    }

    pub fn update(
        &mut self,
        msg: Msg,
        settings: &mut settings::Viewer,
        rtl: bool,
    ) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        // any action on the chrome or the photo restarts the idle clock (AC-UXF-1)
        let acts = matches!(
            msg,
            Msg::Go(_)
                | Msg::Key(_)
                | Msg::ZoomIn
                | Msg::ZoomOut
                | Msg::Zoom(_)
                | Msg::Menu
                | Msg::MenuClose
                | Msg::Wheel { .. }
                | Msg::Toggle(_)
                | Msg::DoubleClick
                | Msg::Click
                | Msg::UndoClick
                | Msg::LockZoom
                | Msg::Pan(_)
                | Msg::Rotate(_)
                | Msg::Flip
                | Msg::Info
                | Msg::CloseInfo
                | Msg::Zen
                | Msg::Fullscreen
                | Msg::Press(_)
                | Msg::ShowInFolder
                | Msg::CopyPath
        );
        if acts {
            self.last_move = Instant::now();
        }
        let task = self.step(msg, settings, rtl, &mut fx);
        // a region that went away under the pointer never says it left
        if !self.minimap_shown() {
            self.over.set(region::MINIMAP, false);
        }
        if self.files.len() < 2 {
            self.over.set(region::SIDES, false);
        }
        (task, fx)
    }

    /// The minimap is on screen: the image is larger than the stage and not turned a quarter (the
    /// map shows the image as stored).
    pub fn minimap_shown(&self) -> bool {
        let Some(image) = self.turned() else {
            return false;
        };
        self.turn().quarters.is_multiple_of(2)
            && self
                .shown_view()
                .overflows(image, self.viewport, self.scale)
            && self.slot().is_some_and(|s| s.level.is_some())
    }

    fn step(
        &mut self,
        msg: Msg,
        settings: &mut settings::Viewer,
        rtl: bool,
        fx: &mut Effects,
    ) -> Task<Msg> {
        match msg {
            Msg::Open(path) => return self.open(path, self.viewport),
            Msg::Listed(generation, result) => {
                if generation != self.opened {
                    return Task::none();
                }
                match result {
                    Ok(s) if !s.files.is_empty() => {
                        // keep the current image current (it may have been the only one so far)
                        let current = self.current().cloned();
                        self.index = current
                            .and_then(|c| s.files.iter().position(|f| *f == c))
                            .unwrap_or(s.index.min(s.files.len() - 1));
                        self.files = s.files;
                        return self.want();
                    }
                    // an empty folder: the empty state; an unreadable one keeps the single file
                    Ok(_) => {
                        if self.files.is_empty() {
                            self.index = 0;
                        }
                    }
                    Err(e) => eprintln!("lucidra: listing the folder: {e}"),
                }
            }
            Msg::Done(done) => return self.done(done),
            Msg::Allocated(path, generation, level) => self.allocated(&path, generation, level),
            Msg::Go(go) => return self.go(go, settings),
            Msg::Key(key) => return self.key(key, settings, rtl, fx),
            Msg::ZoomIn | Msg::ZoomOut => {
                let up = matches!(msg, Msg::ZoomIn);
                let centre = Point::new(self.viewport.width / 2.0, self.viewport.height / 2.0);
                self.glide_step(|v, image, stage, sf| v.step(up, centre, image, stage, sf));
                self.menu = false;
                return self.want();
            }
            Msg::Zoom(mode) => {
                self.snap();
                match mode {
                    zoom::Mode::Scale(z) => {
                        if let Some(image) = self.turned() {
                            let centre =
                                Point::new(self.viewport.width / 2.0, self.viewport.height / 2.0);
                            self.view
                                .zoom_to(z, centre, image, self.viewport, self.scale);
                        }
                    }
                    other => self.view.set(other),
                }
                self.menu = false;
                return self.want();
            }
            Msg::Menu => self.menu = !self.menu && self.zoom().is_some(),
            Msg::MenuClose => self.menu = false,
            Msg::Wheel { notches, at } => {
                // (a NaN or infinite delta would make the zoom NaN: ignored)
                if self.turned().is_some()
                    && notches.is_finite()
                    && at.x.is_finite()
                    && at.y.is_finite()
                {
                    let notch = notches.abs() >= 1.0;
                    // a trackpad's continuous zoom stays direct (no easing); a notch glides
                    if !notch {
                        self.take_over();
                    }
                    self.glide_step(|v, image, stage, sf| {
                        let z = v.zoom(image, stage, sf);
                        let to = match notch {
                            true => zoom::step_from(z, notches > 0.0),
                            false => z * 2f32.powf(notches / 2.0),
                        };
                        v.zoom_to(to, at, image, stage, sf);
                    });
                    if !notch {
                        self.snap();
                    }
                    return self.want();
                }
            }
            Msg::Toggle(at) => {
                if self.turned().is_some() {
                    self.glide_step(|v, image, stage, sf| v.toggle(at, image, stage, sf));
                    return self.want();
                }
            }
            Msg::Frame(now) => match self.glide {
                Some(g) if !g.done(now) => self.drawn = Some(zoom::View::posed(g.at(now))),
                _ => self.snap(),
            },
            Msg::DoubleClick => return self.set_fullscreen(!self.fullscreen),
            // the click that closes the zoom menu does only that (as in the Player)
            Msg::Click if self.menu => {
                self.menu = false;
                // (nothing of the controls changed: a double click has nothing to take back)
                self.before_click = None;
            }
            Msg::Click => {
                self.before_click = Some((self.zen, self.chrome));
                // visible: hide on purpose; hidden (idle or zen): show
                let hide = self.chrome && !self.zen;
                self.zen = hide;
                self.chrome = !hide;
                self.menu = false;
                self.over.clear();
            }
            Msg::UndoClick => {
                if let Some((zen, chrome)) = self.before_click.take() {
                    (self.zen, self.chrome) = (zen, chrome);
                }
            }
            Msg::Pan(by) => {
                self.panning = true;
                self.take_over();
                if let Some(image) = self.turned() {
                    self.view.pan_by(by, image, self.viewport, self.scale);
                }
            }
            Msg::Viewport(size) => {
                if size != self.viewport && size.width > 0.0 && size.height > 0.0 {
                    self.stage_changed();
                    self.viewport = size;
                    return self.want();
                }
            }
            Msg::Scale(s) => {
                if s.is_finite() && s > 0.0 && s != self.scale {
                    self.stage_changed();
                    self.scale = s;
                    return self.want();
                }
            }
            Msg::Rotate(cw) => {
                if let Some(path) = self.current().cloned() {
                    // the photo turns from where it is drawn (size and place glide with the
                    // turn; instant with reduced motion and on the CPU renderer)
                    let now = Instant::now();
                    let carried = self.spin_at(now);
                    let from = self
                        .turned()
                        .map(|im| self.shown_view().pose(im, self.viewport, self.scale));
                    let t = self.turns.entry(path).or_default();
                    t.quarters = (t.quarters + if cw { 1 } else { 3 }) % 4;
                    self.view.set(self.mode_kept(settings.lock_zoom));
                    self.snap();
                    if let (Some(from), Some(image)) = (from, self.turned()) {
                        let to = self.view.pose(image, self.viewport, self.scale);
                        self.glide = zoom::Glide::new(from, to, now);
                        self.drawn = self.glide.map(|g| zoom::View::posed(g.at(now)));
                    }
                    // (the turn itself; none with reduced motion or on the CPU renderer)
                    self.spin = lucidra_kit::anim::Glide::new([0.0], now);
                    if !lucidra_kit::motion::reduced() && !lucidra_kit::fade::cpu() {
                        // (a turn while one glides carries on from where it is drawn)
                        // (never more than a quarter turn behind: a held key does not pile up)
                        let by = (carried - if cw { 1.0 } else { -1.0 }).clamp(-1.0, 1.0);
                        self.spin = lucidra_kit::anim::Glide::with(
                            [by],
                            lucidra_kit::motion::Move::spring(lucidra_kit::motion::GLIDE),
                            now,
                        );
                        self.spin.set([0.0], now);
                    }
                }
            }
            // ponytail: the flip swaps when the mirrored texture arrives (a decode, no tween);
            // keep the old level as a leaving copy and crossfade (`Ghost`) when it feels abrupt.
            Msg::Flip => {
                if let Some(path) = self.current().cloned() {
                    let t = self.turns.entry(path.clone()).or_default();
                    t.flip = !t.flip;
                    return self.flip_shown(&path);
                }
            }
            Msg::Info => {
                settings.info = !settings.info;
                fx.save = true;
                // (the panel is chrome: asking for it leaves zen, never both at once)
                self.zen = false;
                self.chrome = true;
            }
            Msg::CloseInfo => {
                settings.info = false;
                fx.save = true;
            }
            Msg::Zen => {
                self.zen = !self.zen;
                self.chrome = !self.zen;
                self.over.clear();
                self.menu = false;
                self.last_move = Instant::now();
            }
            Msg::Fullscreen => return self.set_fullscreen(!self.fullscreen),
            Msg::Moved(at) => self.moved(at),
            Msg::Press(up) => self.panning &= !up,
            Msg::Over(region, over) => {
                self.over.set(region, over);
                if over {
                    self.chrome = !self.zen || self.chrome;
                }
                self.last_move = Instant::now();
            }
            Msg::LockZoom => {
                settings.lock_zoom = !settings.lock_zoom;
                fx.save = true;
                self.menu = false;
            }
            Msg::Beat(now) => {
                if self
                    .note
                    .is_some_and(|(at, _)| now.saturating_duration_since(at) >= NOTE_FOR)
                {
                    self.note = None;
                }
                if self.may_hide(self.held) && now.saturating_duration_since(self.last_move) >= IDLE
                {
                    self.chrome = false;
                    self.over.clear();
                }
            }
            Msg::Library => return self.close(),
            // (the app does these: it owns the failure line and the Copied note)
            Msg::ShowInFolder | Msg::CopyPath => {}
        }
        Task::none()
    }

    /// Esc (spec flow 1 step 10, AC-UXF-3): the menu, then the info panel, then zen, then full
    /// screen, then the Viewer itself closes to the library.
    pub fn escape(&mut self, settings: &mut settings::Viewer) -> (Task<Msg>, Effects) {
        if self.menu {
            self.menu = false;
        } else if settings.info {
            settings.info = false;
            return (Task::none(), Effects { save: true });
        } else if self.zen {
            self.zen = false;
            self.chrome = true;
            self.last_move = Instant::now();
        } else if self.fullscreen {
            return (self.set_fullscreen(false), Effects::default());
        } else {
            return (self.close(), Effects::default());
        }
        (Task::none(), Effects::default())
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

    fn moved(&mut self, at: Point) {
        let far = self.last_at.is_none_or(|p| p.distance(at) > MOVE_SLOP);
        self.last_at = Some(at);
        if !far {
            return;
        }
        self.last_move = Instant::now();
        if self.zen {
            // zen: only the bottom band brings the toolbar back (spec §9.2)
            if at.y >= self.viewport.height - ZEN_EDGE {
                self.zen = false;
                self.chrome = true;
            }
        } else {
            self.chrome = true;
        }
    }

    fn key(
        &mut self,
        key: Key,
        settings: &mut settings::Viewer,
        rtl: bool,
        fx: &mut Effects,
    ) -> Task<Msg> {
        let msg = match key {
            // ← / → as seen: in RTL the next image is on the left
            Key::Left => Msg::Go(if rtl { Go::Next } else { Go::Previous }),
            Key::Right => Msg::Go(if rtl { Go::Previous } else { Go::Next }),
            Key::Home => Msg::Go(Go::First),
            Key::End => Msg::Go(Go::Last),
            Key::ZoomIn => Msg::ZoomIn,
            Key::ZoomOut => Msg::ZoomOut,
            Key::Fit => Msg::Zoom(zoom::Mode::Fit),
            Key::Actual => Msg::Zoom(zoom::Mode::Scale(1.0)),
            Key::Double => Msg::Zoom(zoom::Mode::Scale(2.0)),
            Key::RotateCw => Msg::Rotate(true),
            Key::RotateCcw => Msg::Rotate(false),
            Key::Info => Msg::Info,
            Key::Zen => Msg::Zen,
            Key::Fullscreen => Msg::Fullscreen,
            Key::NextPhoto => Msg::Go(Go::Next),
            Key::PreviousPhoto => Msg::Go(Go::Previous),
        };
        self.step(msg, settings, rtl, fx)
    }

    /// The index `go` leads to (`None`: there is nothing that way). With `wrap` (Settings ›
    /// Viewer › Loop at folder ends) Next on the last photo leads to the first and Previous on
    /// the first to the last (AC-UXF-4); without, AC-VIEW-2's no-wrap.
    pub fn target(&self, go: Go, wrap: bool) -> Option<usize> {
        let last = self.files.len().checked_sub(1)?;
        let to = match go {
            Go::Next if self.index < last => self.index + 1,
            Go::Next => wrap.then_some(0)?,
            Go::Previous if self.index > 0 => self.index - 1,
            Go::Previous => wrap.then_some(last)?,
            Go::First => 0,
            Go::Last => last,
        };
        (to != self.index).then_some(to)
    }

    fn go(&mut self, go: Go, settings: &settings::Viewer) -> Task<Msg> {
        let Some(to) = self.target(go, settings.loop_ends) else {
            return Task::none();
        };
        // a step past an end says where it came to (AC-UXF-4)
        self.note = match (go, to.cmp(&self.index)) {
            (Go::Next, Ordering::Less) => Some((Instant::now(), Wrap::First)),
            (Go::Previous, Ordering::Greater) => Some((Instant::now(), Wrap::Last)),
            _ => None,
        };
        // the photo it leaves slides out while the new one slides in (AC-ML-5); the new one is
        // current at once, and a step that finds a slide still going (a held key) skips it
        let now = self.clock.unwrap_or_else(Instant::now);
        let forward = match go {
            Go::Next => true,
            Go::Previous => false,
            Go::First | Go::Last => to > self.index,
        };
        // (a held key is told by the time since the last step, not by the slide still going: a
        // skipped step leaves the slide idle, and the next repeat would slide again)
        let held = self
            .last_step
            .is_some_and(|t| now.saturating_duration_since(t) < lucidra_kit::motion::SLIDE);
        self.last_step = Some(now);
        self.ghost = match held || to == self.index {
            true => None,
            false => self.ghost_now(),
        };
        self.slide = Slide::idle(now);
        // (a step shows the next photo as it was left: no turn in flight)
        self.spin = lucidra_kit::anim::Glide::new([0.0], now);
        if self.ghost.is_some() {
            self.slide.start(forward, now);
            self.prune_slide(now);
        }
        self.index = to;
        // fit and fill are kept, a set zoom resets (flow 1 step 6) unless it is locked
        self.view.set(self.mode_kept(settings.lock_zoom));
        self.snap(); // (next / previous is instant)
        self.menu = false;
        self.want()
    }

    /// The zoom mode a step or a turn keeps: fit and fill stay, a set zoom resets unless locked.
    fn mode_kept(&self, locked: bool) -> zoom::Mode {
        match (self.view.mode, locked) {
            (zoom::Mode::Scale(_), false) => zoom::Mode::Fit,
            (m, _) => m,
        }
    }

    /// The paths of the ±2 window with their priority (current 0, ±1 1, ±2 2).
    fn window(&self) -> Vec<(PathBuf, u8)> {
        let mut out = Vec::new();
        if let Some(p) = self.current() {
            out.push((p.clone(), 0));
        }
        for d in 1..=NEIGHBOURS {
            for i in [self.index.checked_add(d), self.index.checked_sub(d)]
                .into_iter()
                .flatten()
            {
                if let Some(p) = self.files.get(i) {
                    out.push((p.clone(), d as u8));
                }
            }
        }
        out
    }

    /// The stage in device px (what the screen level must cover).
    fn room(&self) -> (u32, u32) {
        (
            (self.viewport.width * self.scale).ceil().max(1.0) as u32,
            (self.viewport.height * self.scale).ceil().max(1.0) as u32,
        )
    }

    /// Asks the pool for what the window lacks, cancels what left it, trims the LRU.
    fn want(&mut self) -> Task<Msg> {
        if !self.shown {
            return Task::none();
        }
        let window = self.window();
        let room = self.room();
        let current = self.current().cloned();
        // what left the window: cancelled (queued jobs are skipped, running ones stop); the
        // neighbours keep no full level
        for (path, slot) in self.images.iter_mut() {
            if !window.iter().any(|(p, _)| p == path) {
                slot.cancel();
            }
            if current.as_ref() != Some(path) {
                slot.leave_full();
            }
        }
        // what left the window holding no pixels is let go (holding → through a big folder
        // left one empty entry per image, review should-fix 7)
        self.images
            .retain(|p, slot| slot.level.is_some() || window.iter().any(|(w, _)| w == p));
        self.images.reweigh(Slot::bytes);
        let mut jobs = Vec::new();
        for (path, priority) in &window {
            if !self.images.contains(path) {
                self.next_generation += 1;
                let slot = Slot {
                    generation: self.next_generation,
                    ..Slot::default()
                };
                self.images.insert(path.clone(), slot, 0);
            }
            let Some(slot) = self.images.get_mut(path) else {
                continue;
            };
            if slot.error.is_some() || slot.ticket.is_some() {
                continue;
            }
            if *priority > 0 && slot.preview_missing {
                continue;
            }
            if slot.stale {
                self.next_generation += 1;
                slot.generation = self.next_generation;
                slot.stale = false;
            }
            let fit = slot
                .header
                .map(|h| media::decode::fit_size(h.width, h.height, room));
            let screen = slot.level.as_ref().filter(|l| l.stage >= Stage::Screen);
            let covered = match (screen, fit) {
                (Some(l), Some(f)) => l.width.max(l.height) as f32 >= 0.98 * f.0.max(f.1) as f32,
                _ => false,
            };
            // (a screen level decoded for this stage already: never asked again, even if a
            // decoder gave fewer pixels than the fit; a preview alone is always followed up)
            let asked_enough = slot.asked.0 >= room.0 && slot.asked.1 >= room.1;
            if covered || (screen.is_some() && asked_enough) {
                continue;
            }
            slot.asked = room;
            jobs.push((path.clone(), slot.generation, *priority));
        }
        for (path, generation, priority) in jobs {
            let ticket = self.submit_open(&path, generation, priority, room);
            if let Some(slot) = self.images.get_mut(&path) {
                slot.ticket = Some(ticket);
                slot.open_allows_develop = priority == 0;
                slot.open_is_raw = media::Format::of_path(&path) == Some(media::Format::Raw);
            }
        }
        // the full level, when the zoom asks for more pixels than the screen level has
        if let Some(path) = current
            && self.needs_full()
            && let Some(slot) = self.images.get_mut(&path)
            && !slot.full_asked
            && slot.error.is_none()
        {
            slot.full_asked = true;
            let generation = slot.generation;
            let ticket = self.submit_full(&path, generation);
            if let Some(slot) = self.images.get_mut(&path) {
                slot.full_ticket = Some(ticket);
            }
        }
        let keep: Vec<PathBuf> = window.into_iter().map(|(p, _)| p).collect();
        self.images.trim(|p| keep.contains(p));
        Task::none()
    }

    /// The zoom shows more image pixels than the drawn level has.
    fn needs_full(&self) -> bool {
        let (Some(slot), Some(image)) = (self.slot(), self.turned()) else {
            return false;
        };
        let (Some(level), Some(h)) = (&slot.level, slot.header) else {
            return false;
        };
        // (a preview alone says nothing: the screen level is on its way; the full one is never
        // asked for before it; nor when it would give no more pixels than the screen level. For
        // RAW, Stage::Screen is the embedded JPEG preview, so zooming past its resolution still
        // triggers a full RAW develop even when the preview matches sensor dimensions.)
        let long = level.width.max(level.height);
        let at_full_res = h.format != media::Format::Raw
            && (long >= h.width.max(h.height) || long >= media::decode::full_long_side(&h));
        if level.stage != Stage::Screen || slot.error.is_some() || at_full_res {
            return false;
        }
        let z = self.view.zoom(image, self.viewport, self.scale);
        let have = level.width.max(level.height) as f32 / h.width.max(h.height) as f32;
        z > have * 1.05
    }

    /// The pool, its channel and its subscription key, made on the first decode.
    fn pool(&mut self) -> (&Pool, mpsc::UnboundedSender<Done>) {
        if self.pool.is_none() {
            let (to, from) = mpsc::unbounded();
            self.channel = NEXT_CHANNEL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            *DONE.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.channel, from));
            self.to_app = Some(to);
            self.pool = Some(Pool::new(Pool::threads_for_this_machine()));
        }
        let to = self.to_app.clone().expect("made with the pool");
        (self.pool.as_ref().expect("made above"), to)
    }

    fn submit_open(
        &mut self,
        path: &Path,
        generation: u64,
        priority: u8,
        room: (u32, u32),
    ) -> Ticket {
        let flip = self.turns.get(path).is_some_and(|t| t.flip);
        let (pool, to) = self.pool();
        let (path, failed_path) = (path.to_path_buf(), path.to_path_buf());
        let failed_to = to.clone();
        let allow_raw_develop = priority == 0;
        pool.submit(
            priority,
            move |ticket| {
                crate::trace::mark("decode job started");
                let mut sent_level = false;
                let mut failed = false;
                media::open_with(&path, room, allow_raw_develop, ticket, |step| {
                    if crate::trace::on() {
                        let n = match &step {
                            Ok(Step::Header(_)) => "header read",
                            Ok(Step::Meta(_)) => "facts read",
                            Ok(Step::Preview(_)) => "preview decoded",
                            Ok(Step::Screen(_)) => "screen level decoded",
                            Ok(Step::Full(_)) => "full level decoded",
                            Err(_) => "decode failed",
                        };
                        crate::trace::mark(format_args!("{n} ({})", path.display()));
                    }
                    let done = match step {
                        Ok(Step::Header(h)) => Done::Header(path.clone(), generation, h),
                        Ok(Step::Meta(m)) => Done::Meta(path.clone(), generation, m),
                        Ok(Step::Preview(px)) => {
                            level(&path, generation, Stage::Preview, px, flip, false)
                        }
                        Ok(Step::Screen(px)) => {
                            sent_level = true;
                            level(&path, generation, Stage::Screen, px, flip, true)
                        }
                        Ok(Step::Full(px)) => {
                            sent_level = true;
                            level(&path, generation, Stage::Full, px, flip, true)
                        }
                        Err(e) => {
                            failed = true;
                            Done::Failed(path.clone(), generation, e, Stage::Screen)
                        }
                    };
                    let _ = to.unbounded_send(done);
                });
                if !sent_level && !failed && !ticket.cancelled() {
                    let _ = to.unbounded_send(Done::Deferred(path, generation));
                }
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Failed(
                    failed_path,
                    generation,
                    Error::Crashed,
                    Stage::Screen,
                ));
            },
        )
    }

    fn submit_full(&mut self, path: &Path, generation: u64) -> Ticket {
        let flip = self.turns.get(path).is_some_and(|t| t.flip);
        let (pool, to) = self.pool();
        let (path, failed_path) = (path.to_path_buf(), path.to_path_buf());
        let failed_to = to.clone();
        pool.submit(
            3,
            move |ticket| {
                media::full(&path, ticket, |step| {
                    let done = match step {
                        Ok(Step::Full(px)) => {
                            level(&path, generation, Stage::Full, px, flip, false)
                        }
                        Ok(_) => return,
                        Err(e) => Done::Failed(path.clone(), generation, e, Stage::Full),
                    };
                    let _ = to.unbounded_send(done);
                });
            },
            move || {
                let _ = failed_to.unbounded_send(Done::Failed(
                    failed_path,
                    generation,
                    Error::Crashed,
                    Stage::Full,
                ));
            },
        )
    }

    /// Mirrors the shown level of `path` on the pool (the view's flip); the mirrored copy
    /// replaces it once allocated.
    fn flip_shown(&mut self, path: &Path) -> Task<Msg> {
        let want = self.turns.get(path).is_some_and(|t| t.flip);
        let Some(level) = self
            .images
            .peek(&path.to_path_buf())
            .and_then(|s| s.level.clone())
        else {
            return Task::none();
        };
        if level.flipped == want {
            return Task::none();
        }
        let generation = self
            .images
            .peek(&path.to_path_buf())
            .map_or(0, |s| s.generation);
        if let Some(slot) = self.images.get_mut(&path.to_path_buf()) {
            slot.flip_asked = true;
        }
        let (pool, to) = self.pool();
        let path = path.to_path_buf();
        pool.submit(
            0,
            move |_| {
                if let Some(level) = mirrored(&level) {
                    let _ = to.unbounded_send(Done::Level {
                        path,
                        generation,
                        level,
                        alpha: None,
                        histogram: None,
                    });
                }
            },
            || {},
        );
        Task::none()
    }

    fn done(&mut self, done: Done) -> Task<Msg> {
        match done {
            Done::Header(path, generation, header) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.header = Some(header);
                }
            }
            Done::Meta(path, generation, meta) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.meta = Some(meta);
                }
            }
            Done::Deferred(path, generation) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    slot.ticket = None;
                    slot.open_allows_develop = false;
                    slot.preview_missing = true;
                }
            }
            Done::Failed(path, generation, error, stage) => {
                if let Some(slot) = self.live_slot(&path, generation) {
                    eprintln!("lucidra: {}: {error}", path.display());
                    match stage {
                        // a failed full level keeps the screen level (it is still the image),
                        // and is not asked again for this visit
                        Stage::Full => slot.full_ticket = None,
                        // the open failed: the card, even over an embedded preview (it is not
                        // the photo; review should-fix 4); it is not asked again while shown
                        _ => {
                            slot.ticket = None;
                            slot.open_allows_develop = false;
                            if slot
                                .level
                                .as_ref()
                                .is_none_or(|l| l.stage <= Stage::Preview)
                            {
                                slot.error = Some(error);
                            }
                        }
                    }
                }
            }
            Done::Level {
                path,
                generation,
                level,
                alpha,
                histogram,
            } => {
                let want_flip = self.turns.get(&path).is_some_and(|t| t.flip);
                let Some(slot) = self.live_slot(&path, generation) else {
                    return Task::none();
                };
                if (level.stage == Stage::Screen || level.stage == Stage::Full) && alpha.is_some() {
                    slot.ticket = None;
                    slot.open_allows_develop = false;
                    slot.preview_missing = false;
                }
                if level.stage == Stage::Full {
                    slot.full_ticket = None;
                }
                if let Some(a) = alpha {
                    slot.alpha = a;
                }
                if histogram.is_some() {
                    slot.histogram = histogram;
                }
                if level.flipped != want_flip {
                    // flipped while it decoded: mirror it first
                    let (pool, to) = self.pool();
                    pool.submit(
                        0,
                        move |_| {
                            if let Some(level) = mirrored(&level) {
                                let _ = to.unbounded_send(Done::Level {
                                    path,
                                    generation,
                                    level,
                                    alpha: None,
                                    histogram: None,
                                });
                            }
                        },
                        || {},
                    );
                    return Task::none();
                }
                return allocate(level.handle.clone()).map(move |result| {
                    let mut level = level.clone();
                    match result {
                        Ok(a) => level.alloc = Some(a),
                        Err(e) => eprintln!("lucidra: uploading an image: {e}"),
                    }
                    Msg::Allocated(path.clone(), generation, level)
                });
            }
        }
        Task::none()
    }

    /// A level is on the GPU: it replaces the shown one unless that is better (a late preview
    /// never covers the screen level) or already mirrored as the view wants.
    fn allocated(&mut self, path: &PathBuf, generation: u64, level: Level) {
        crate::trace::mark(format_args!(
            "{:?} level uploaded ({}x{})",
            level.stage, level.width, level.height
        ));
        let want_flip = self.turns.get(path).is_some_and(|t| t.flip);
        let Some(slot) = self.live_slot(path, generation) else {
            return;
        };
        let better = match &slot.level {
            None => true,
            Some(shown) => {
                (level.flipped == want_flip && shown.flipped != want_flip)
                    || (level.flipped == want_flip && level.stage >= shown.stage)
            }
        };
        if better {
            slot.flip_asked = false;
            let old = slot.level.replace(level);
            let now = slot.level.as_ref().expect("just put");
            // the screen level stays beside the full one (same flip); anything else is let go
            slot.spare = match (now.stage, old) {
                (Stage::Full, Some(o)) if o.stage == Stage::Screen && o.flipped == now.flipped => {
                    Some(o)
                }
                (Stage::Full, _) => slot.spare.take().filter(|s| s.flipped == now.flipped),
                _ => None,
            };
            let bytes = slot.bytes();
            self.images.set_bytes(path, bytes);
            let _ = self.want();
        }
    }

    /// The slot of `path` if `generation` is still its generation and its jobs were not
    /// cancelled since (a result in flight at the cancel is dropped, breaker 9).
    fn live_slot(&mut self, path: &PathBuf, generation: u64) -> Option<&mut Slot> {
        self.images
            .get_mut(path)
            .filter(|s| s.generation == generation && !s.stale)
    }

    /// A test or a golden: `path` shown with `level` (as if decoded and uploaded), `header`,
    /// `meta`, the histogram of `pixels`.
    #[doc(hidden)]
    pub fn show_decoded(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        header: Header,
        pixels: (u32, u32, Vec<u8>),
        meta: Option<Meta>,
    ) {
        self.show_decoded_at(Stage::Screen, files, index, header, pixels, meta);
    }

    /// [`Self::show_decoded`] with the level at `stage` (the full level has no backdrop copy).
    #[doc(hidden)]
    pub fn show_decoded_at(
        &mut self,
        stage: Stage,
        files: Vec<PathBuf>,
        index: usize,
        header: Header,
        pixels: (u32, u32, Vec<u8>),
        meta: Option<Meta>,
    ) {
        self.shown = true;
        self.files = files;
        self.index = index;
        let path = self.files[index].clone();
        let alpha = pixels.2.as_chunks::<4>().0.iter().any(|p| p[3] != 255);
        let histogram = Some(Histogram::of_rgba(&pixels.2));
        let (w, h, px) = pixels;
        let px_copy = if stage == Stage::Full {
            px.clone()
        } else {
            Vec::new()
        };
        let backdrop = (stage != Stage::Full).then(|| lucidra_kit::glass::backdrop_copy(&px, w, h));
        let level = Level {
            stage,
            handle: Handle::from_rgba(w, h, px),
            width: w,
            height: h,
            flipped: false,
            alloc: None,
            backdrop,
        };
        // (the full level has the screen level beside it, as after a zoom past the fit)
        let spare = (stage == Stage::Full).then(|| Level {
            stage: Stage::Screen,
            backdrop: Some(lucidra_kit::glass::backdrop_copy(&px_copy, w, h)),
            ..level.clone()
        });
        let bytes = level.bytes();
        let slot = Slot {
            header: Some(header),
            spare,
            level: Some(level),
            meta,
            histogram,
            alpha,
            ..Slot::default()
        };
        self.images.insert(path, slot, bytes);
    }

    /// A test: the Flip button's effect on the shown level, at once (the pool's mirror job and the
    /// upload, in one step: the same `mirrored` and `allocated`).
    #[doc(hidden)]
    pub fn flip_now(&mut self) {
        let Some(path) = self.current().cloned() else {
            return;
        };
        let t = self.turns.entry(path.clone()).or_default();
        t.flip = !t.flip;
        let Some(slot) = self.images.peek(&path) else {
            return;
        };
        let generation = slot.generation;
        if let Some(level) = slot.level.as_ref().and_then(mirrored) {
            self.allocated(&path, generation, level);
        }
    }

    /// A test or a golden: `path` (current) failed with `error`, or has only its header.
    #[doc(hidden)]
    pub fn show_state(
        &mut self,
        files: Vec<PathBuf>,
        index: usize,
        header: Option<Header>,
        error: Option<Error>,
    ) {
        self.shown = true;
        self.files = files;
        self.index = index;
        let path = self.files[index].clone();
        let slot = Slot {
            header,
            error,
            ..Slot::default()
        };
        self.images.insert(path, slot, 0);
    }
}

/// The Viewer's keys and the pointer while it is shown (a plain `fn`: `listen_with` keys its
/// subscription by it). Keys a widget took (a focused button's Enter / Space) are not the
/// Viewer's; ← / → with a modifier are the shell's.
pub fn on_event(event: iced::Event, status: iced::event::Status, _: window::Id) -> Option<Msg> {
    use iced::keyboard::{self, Key as K, key::Named};
    let free = status == iced::event::Status::Ignored;
    match event {
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) if free => {
            let plain = modifiers.is_empty();
            let shift = modifiers == keyboard::Modifiers::SHIFT;
            let k = match key.as_ref() {
                K::Named(Named::ArrowLeft) if plain => Key::Left,
                K::Named(Named::ArrowRight) if plain => Key::Right,
                K::Named(Named::Space) if plain => Key::NextPhoto,
                K::Named(Named::Space) if shift => Key::PreviousPhoto,
                K::Named(Named::F11) if plain => Key::Fullscreen,
                K::Named(Named::Home) if plain => Key::Home,
                K::Named(Named::End) if plain => Key::End,
                K::Character(c) if !modifiers.command() && !modifiers.alt() => match (c, shift) {
                    ("+" | "=", _) => Key::ZoomIn,
                    ("-" | "_", _) => Key::ZoomOut,
                    ("0", false) => Key::Fit,
                    ("1", false) => Key::Actual,
                    ("2", false) => Key::Double,
                    ("r", false) => Key::RotateCw,
                    ("R" | "r", true) => Key::RotateCcw,
                    ("i", false) => Key::Info,
                    ("z" | "h", false) => Key::Zen,
                    ("f", false) => Key::Fullscreen,
                    _ => return None,
                },
                _ => return None,
            };
            Some(Msg::Key(k))
        }
        iced::Event::Mouse(iced::mouse::Event::CursorMoved { position }) => {
            Some(Msg::Moved(position))
        }
        iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Msg::Press(false)),
        iced::Event::Mouse(iced::mouse::Event::ButtonReleased(_)) => Some(Msg::Press(true)),
        _ => None,
    }
}

/// `px` as a level on its way to the GPU (on the pool: the histogram and the alpha scan too).
fn level(
    path: &Path,
    generation: u64,
    stage: Stage,
    px: media::Rgba,
    flip: bool,
    screen: bool,
) -> Done {
    let (alpha, histogram) = match screen {
        true => (
            Some(media::decode::has_alpha(&px)),
            Some(Histogram::of_rgba(&px.pixels)),
        ),
        false => (None, None),
    };
    let px = match flip {
        true => mirror(px),
        false => px,
    };
    // the chrome's glass frosts a small copy (≤ 1024 px: ~1 ms for a screen level, here on the
    // pool); the full level keeps showing the screen level's
    let backdrop = (stage != Stage::Full)
        .then(|| lucidra_kit::glass::backdrop_copy(&px.pixels, px.width, px.height));
    Done::Level {
        path: path.to_path_buf(),
        generation,
        level: Level {
            stage,
            width: px.width,
            height: px.height,
            handle: Handle::from_rgba(px.width, px.height, px.pixels),
            flipped: flip,
            alloc: None,
            backdrop,
        },
        alpha,
        histogram,
    }
}

/// The picture on screen for Copy image (owner 2026-12-12): the drawn level's size and its
/// RGBA bytes (shared with the texture: a reference count, no copy). `None`: nothing decoded
/// yet, or an error card.
// ponytail: the level on screen (screen-sized unless the zoom asked for the full level), upright
// and mirrored as drawn, without the view's quarter turns; decode the full level for the copy
// (within the decode budget) and apply the turn if full resolution is wanted.
pub fn picture(v: &Viewer) -> Option<(u32, u32, impl AsRef<[u8]> + Send + 'static)> {
    let slot = v.slot()?;
    if slot.error.is_some() {
        return None;
    }
    // (the grid's thumbnail is not the picture)
    let level = slot.level.as_ref().filter(|l| l.stage > Stage::Thumb)?;
    match &level.handle {
        Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } => Some((*width, *height, pixels.clone())),
        _ => None,
    }
}

/// `px` mirrored left to right (in place).
fn mirror(mut px: media::Rgba) -> media::Rgba {
    media::orient::mirror(&mut px.pixels, px.width);
    px
}

/// A mirrored copy of `level` (its pixels are read back from the handle; `None`: not RGBA).
fn mirrored(level: &Level) -> Option<Level> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = &level.handle
    else {
        return None;
    };
    let px = mirror(media::Rgba {
        width: *width,
        height: *height,
        pixels: pixels.to_vec(),
    });
    // (a full level too: it has no screen level beside it that is mirrored with it, and without
    // a copy the chrome's glass drops to its flat cool fill; the pool pays ~10 ms, not the UI)
    let backdrop = Some(lucidra_kit::glass::backdrop_copy(
        &px.pixels, px.width, px.height,
    ));
    Some(Level {
        stage: level.stage,
        handle: Handle::from_rgba(px.width, px.height, px.pixels),
        width: px.width,
        height: px.height,
        flipped: !level.flipped,
        alloc: None,
        backdrop,
    })
}

/// The pool's results for the subscription keyed `channel` (an empty stream once taken).
fn results(channel: &u64) -> impl Stream<Item = Done> + use<> {
    let mut slot = DONE.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((c, rx)) if c == *channel => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}

/// Runs `f` on a thread of its own once awaited (the folder listing, the file manager).
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (to, from) = oneshot::channel();
    std::thread::Builder::new()
        .name("lucidra-viewer-job".into())
        .spawn(move || {
            let _ = to.send(f());
        })
        .ok()?;
    from.await.ok()
}

#[cfg(test)]
#[path = "viewer_tests.rs"]
mod tests;
