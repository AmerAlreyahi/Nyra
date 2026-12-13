// SPDX-License-Identifier: GPL-3.0-or-later
//! The library in the app (docs/specs/library-1.md): the `lucidra-library` handle and its events
//! (one channel back to iced), the catalog snapshot the views draw, the Timeline's order and day
//! sections, the grid layouts (cached per width), the thumbnails (a pool, visible first, stale
//! requests cancelled, a byte-bounded LRU of textures) and the Folders view's choice. Nothing here
//! touches the disk on the UI thread: the catalog, the scans and the thumbnails all live on
//! library threads; this holds what they sent.
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iced::futures::channel::mpsc;
use iced::futures::{Stream, StreamExt};
use iced::widget::image::Handle;
use iced::{Subscription, Task};
use lucidra_core::settings::{self, GridLayout};
use lucidra_library::ident::Id;
use lucidra_library::{Catalog, Cmd, Event, Kind, Progress, Refusal, RootState, thumbs};
use lucidra_media::image::{Pool, Rgba, Ticket};

pub mod songs;

use crate::grid::{Grid, Metrics, Section};
use crate::zoom::shape::{Grouping, Shape};

/// The textures kept in memory (the rest are on disk: a cached thumbnail decodes in ~1 ms).
pub const THUMB_BUDGET: usize = 48 << 20;
/// Thumbnail threads (ADR 0013 §5: at most 3; the Viewer keeps its own pool).
pub const THUMB_THREADS: usize = 3;
/// Bytes the generator writes between two cache trims.
const TRIM_EVERY: u64 = 64 << 20;
/// The Timeline's grid: target row height / cell, gap, heading row (`LibraryTimeline.dc.html`:
/// rows of 168 px, 6 px apart, a 44 px heading line).
pub const TIMELINE: Metrics = Metrics {
    mode: GridLayout::Justified,
    target: 168.0,
    gap: 6.0,
    header: 44.0,
    label: 0.0,
    cell: 1.0,
    fill_last: false,
};
/// The Folders view's square grid (`LibraryFolders.dc.html`: 154 px cells, 10 px apart, names
/// under the tiles in a 26 px line; cells of the board's 154 × 136 shape).
pub const FOLDER: Metrics = Metrics {
    mode: GridLayout::Square,
    target: 150.0,
    gap: 10.0,
    header: 0.0,
    label: 26.0,
    cell: 154.0 / 136.0,
    fill_last: false,
};
/// Songs queued from one clicked in All songs.
pub const SONGS_QUEUED: usize = 500;
/// Photos the Viewer gets around the one opened from the Timeline (its sequence; ±500).
pub const VIEWER_SPAN: usize = 500;

/// Which media the Timeline shows (its chips).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Photos,
    Videos,
}

/// Where a tile was opened from (its sequence for the Viewer).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Timeline,
    Folder,
    /// A year card's cover: a click zooms to that year's months, it opens nothing.
    Cover,
}

/// A grid the view and the thumbnail requests share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Which {
    Timeline,
    Folder(u32),
    /// The Videos page: the library's videos, newest first, by day.
    Videos,
}

/// The Music page's list (its switch at the head's end; the design's tabs).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MusicTab {
    /// The library's songs (the default once there are any).
    #[default]
    Songs,
    Recent,
}

/// Items in a date order with their day sections (the Timeline's, the Videos page's).
#[derive(Debug, Clone, Default)]
pub struct Ordered {
    pub order: Vec<u32>,
    pub sections: Vec<Section>,
    /// Each section's day (days since 1970-01-01).
    pub days: Vec<i64>,
    /// The first section of each year, newest first (the year rail).
    pub years: Vec<(i64, u32)>,
    /// Months and Years levels (`zoom::groups`): per section, the items it stands for (empty: the
    /// section's length), where it begins in the full day order (empty: its own start), and
    /// whether the order holds covers only (a grid index is then not a day-order position).
    pub totals: Vec<u32>,
    pub starts: Vec<u32>,
    pub covers: bool,
}

impl Ordered {
    /// The catalog's Timeline items that `keep`, in order, sectioned by day.
    pub fn of(cat: &Catalog, keep: impl Fn(Kind) -> bool) -> Ordered {
        let mut o = Ordered::default();
        for &i in &cat.timeline {
            let it = &cat.items[i as usize];
            if !keep(it.kind) {
                continue;
            }
            let day = it.date.div_euclid(86_400);
            if o.days.last() != Some(&day) {
                let year = crate::view::library::civil(day).0;
                if o.years.last().is_none_or(|y| y.0 != year) {
                    o.years.push((year, o.days.len() as u32));
                }
                o.days.push(day);
                o.sections.push(Section {
                    start: o.order.len() as u32,
                    len: 0,
                });
            }
            if let Some(s) = o.sections.last_mut() {
                s.len += 1;
            }
            o.order.push(i);
        }
        o
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// From the library's threads (events, thumbnails, the cache's size).
    In(Inbox),
    /// A frame of the thumbnails' fade clock (only while one fades in).
    Frame(Instant),
    /// The Timeline / folder grid scrolled or was laid out: offset, viewport height and width.
    Scrolled(Which, f32, f32, f32),
    Filter(Filter),
    Layout(GridLayout),
    /// Open the item: an index into the catalog's items and its asset id (a catalog that came
    /// between the click's view and this message renumbered the items: the id finds it again).
    Open(u32, Id, From),
    /// The year rail: scroll the Timeline to `y`.
    Jump(f32),
    /// Settings / empty state / tree: the system's folder dialog; what it picked.
    PickFolder,
    Picked(Option<PathBuf>),
    Add(PathBuf),
    Remove(i64),
    Rescan(i64),
    SkipHidden(bool),
    CacheSize(u8),
    ClearCache,
    /// The Folders view: show a folder; open or close it in the tree.
    // ponytail: a folder index of the view that sent it; the state is remapped per catalog, but a
    // click built on the previous catalog picks the folder now at that index. Carry `dir_key`
    // when folders move under the pointer often enough to matter.
    Select(u32),
    Toggle(u32),
    /// A found standard folder ticked or unticked in the "Found on this computer" list.
    FoundToggle(PathBuf),
    /// "Add these folders": the ticked found folders (of `kind` only, when given) become library
    /// folders (the user's explicit action: nothing is scanned before it).
    AddFound(Option<lucidra_core::folders::Standard>),
    /// The Music page's switch (Songs / Recently played).
    MusicTab(MusicTab),
    /// The Music page's song list scrolled: offset and viewport height.
    SongsScrolled(f32, f32),
    /// A song of All songs was clicked: its index in `Catalog::songs` and its asset id (found
    /// again after a reload).
    PlaySong(u32, Id),
}

/// What the library threads send (one channel for all of it).
#[derive(Debug, Clone)]
pub enum Inbox {
    Event(Event),
    /// A thumbnail: the item's id, the picture (none: a placeholder tile), whether it is the
    /// final one (an EXIF preview comes first), and the bytes it wrote to the disk cache.
    Thumb(Id, Option<Arc<Rgba>>, bool, u64),
    /// A song row's cover (small square; none: no cover) and the bytes its thumbnail wrote to the
    /// disk cache.
    Row(Id, Option<Arc<Rgba>>, u64),
    /// The disk cache's size after a trim or a clear.
    CacheUsed(u64),
    /// The user's standard media folders that exist and hold something (`lucidra_core::folders`).
    Found(Vec<lucidra_core::folders::Found>),
}

/// What the app does for the library (it owns the Viewer, the Player and the settings).
#[derive(Debug, Default)]
pub struct Effects {
    pub save: bool,
    pub open: Option<Open>,
    /// The grid's thumbnail of the photo `open` asks for, if it has one in memory: the Viewer
    /// shows it at once while the photo decodes (AC-FO-1).
    pub cover: Option<Cover>,
}

/// A thumbnail on its way to the Viewer as the first picture of a photo being opened.
#[derive(Debug, Clone)]
pub struct Cover {
    pub handle: Handle,
    pub w: u32,
    pub h: u32,
}

/// An item to open.
#[derive(Debug, Clone, PartialEq)]
pub enum Open {
    /// Photos for the Viewer and which one.
    Photos(Vec<PathBuf>, usize),
    Video(PathBuf),
    /// Music for the player (played from the first).
    Music(Vec<PathBuf>),
}

/// A thumbnail in memory.
#[derive(Debug, Clone)]
pub enum Thumb {
    Picture {
        handle: Handle,
        w: u32,
        h: u32,
        final_: bool,
    },
    /// Nothing to show (video, audio without a cover, a file that does not decode).
    None,
}

/// The thumbnails in memory: a map with a byte budget, least recently used out first (trimmed to
/// 90 % when it passes the budget, so a trim's sort is paid once per many inserts). Lookups are
/// O(1) (the view peeks every tile it draws). What the grid asks for now (on screen and a screen
/// around it) is pinned: never evicted, so the budget is the larger of [`THUMB_BUDGET`] and what a
/// big screen shows (a 4K screen at 100 % shows ~530 tiles, ~160 MB: more than 48 MB).
#[derive(Debug)]
pub struct Thumbs {
    map: HashMap<Id, (Thumb, usize, u64)>,
    bytes: usize,
    budget: usize,
    clock: u64,
    pinned: HashSet<Id>,
}

impl Thumbs {
    pub fn new(budget: usize) -> Thumbs {
        Thumbs {
            map: HashMap::new(),
            bytes: 0,
            budget,
            clock: 0,
            pinned: HashSet::new(),
        }
    }

    /// The thumbnails the grid wants now (kept whatever the budget says).
    pub fn pin(&mut self, ids: HashSet<Id>) {
        self.pinned = ids;
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// The thumbnail of `id` (not marked used: the view only reads).
    pub fn peek(&self, id: &Id) -> Option<&Thumb> {
        self.map.get(id).map(|e| &e.0)
    }

    /// The thumbnail of `id`, marked as just used.
    pub fn get_mut(&mut self, id: &Id) -> Option<&mut Thumb> {
        self.clock += 1;
        let now = self.clock;
        self.map.get_mut(id).map(|e| {
            e.2 = now;
            &mut e.0
        })
    }

    /// Puts `thumb` (weighing `bytes`) under `id`; the oldest leave once past the budget.
    pub fn insert(&mut self, id: Id, thumb: Thumb, bytes: usize) {
        self.clock += 1;
        if let Some(old) = self.map.insert(id, (thumb, bytes, self.clock)) {
            self.bytes -= old.1;
        }
        self.bytes += bytes;
        if self.bytes > self.budget {
            let mut by_age: Vec<(u64, Id)> = self.map.iter().map(|(k, v)| (v.2, *k)).collect();
            by_age.sort_unstable();
            let goal = self.budget / 10 * 9;
            for (_, k) in by_age {
                if self.bytes <= goal {
                    break;
                }
                if self.pinned.contains(&k) {
                    continue;
                }
                if let Some(v) = self.map.remove(&k) {
                    self.bytes -= v.1;
                }
            }
        }
    }
}

/// What a cached cut of a grid's sections was made for: grid, catalog generation, filter, cut.
type GroupKey = (Which, u64, Filter, Grouping);

/// The cached layout of one grid.
struct Cached {
    key: (Which, u64, Filter, Shape, u32),
    grid: Rc<Grid>,
}

pub struct Library {
    handle: Option<lucidra_library::Library>,
    /// `start` is coming (the window is not open yet).
    expected: bool,
    /// `None` until the first catalog arrives (the views draw nothing yet: no empty state flashes).
    pub catalog: Option<Arc<Catalog>>,
    /// Bumped per catalog (the layout cache's key).
    pub generation: u64,
    /// The sidebar's counts, formatted once per catalog: Timeline, Folders, Music, Videos.
    pub counts: [String; 4],
    /// The catalog failed to open (its words), or was replaced (the notice shows once).
    pub notice: Option<String>,
    pub states: HashMap<i64, RootState>,
    pub progress: Option<Progress>,
    pub refusal: Option<Refusal>,
    pub filter: Filter,
    /// The Timeline's order (items of the filter, newest first) and its day sections.
    pub order: Vec<u32>,
    pub sections: Vec<Section>,
    /// Each section's day (days since 1970-01-01).
    pub days: Vec<i64>,
    /// The first section of each year, newest first (the year rail).
    pub years: Vec<(i64, u32)>,
    /// Today (days since 1970-01-01, UTC; set by `update`, never read from a clock in `view`).
    pub today: i64,
    /// Scroll offset, viewport height and width per grid.
    pub scroll: HashMap<Which, (f32, f32, f32)>,
    /// The Videos page's order and day sections.
    pub videos: Ordered,
    /// The standard media folders found on this computer (offered, never added on their own),
    /// those the user unticked, and whether they were looked for.
    pub found: Vec<lucidra_core::folders::Found>,
    pub unticked: HashSet<PathBuf>,
    found_asked: bool,
    /// The Music page's list and its song list's scroll (offset, viewport height).
    pub music_tab: MusicTab,
    pub songs_scroll: (f32, f32),
    /// The Folders view's folder and the tree's open folders.
    pub folder: Option<u32>,
    pub open_dirs: HashSet<u32>,
    pub thumbs: Thumbs,
    /// Thumbnails fading in (`motion::THUMB_IN`, AC-MR-6): when each arrived, and the last frame's
    /// time. Empty at rest: the frame clock is wanted only while it is not.
    fresh: HashMap<Id, lucidra_kit::motion::Shown>,
    /// The grid's tiles enter one after another on a screen enter, a filter or a layout change.
    pub stagger: lucidra_kit::anim::Stagger,
    /// A jump to a date (the year rail) glides the scroll offset (`GLIDE`) while this is set.
    jump: Option<Jump>,
    /// A folder's subfolders open and close by height (`EXPAND`): the folders that have been toggled.
    pub tree_x: HashMap<u32, lucidra_kit::anim::Expand>,
    /// The grid last scrolled (where a jump starts from).
    // ponytail: one offset for the Timeline and the Videos page (a page sliding out can report
    // after the new one); key it by grid when `Msg::Jump` carries which grid the rail is on.
    last_scrolled: Option<(Which, f32)>,
    fade_now: Instant,
    pending: HashMap<Id, Ticket>,
    /// Files whose thumbnail could not be made (a film mpv cannot play, a damaged photo): not asked
    /// again this session even after the LRU dropped their `Thumb::None`.
    failed: HashSet<Id>,
    /// The song rows' own requests (AC-SC-1): a row's small cover is a different picture from the
    /// grid's thumbnail of the same file, asked and kept apart from it.
    row_pending: HashMap<Id, Ticket>,
    /// The song rows' covers (`songs::ROW_PX` px squares, by the song's id): derived from the
    /// 320 px thumbnail, never stored as it, so a grid tile of the same song keeps its own.
    pub rows: Thumbs,
    pool: Option<Pool>,
    cache: Option<PathBuf>,
    pub cache_used: Option<u64>,
    written: u64,
    to_app: Option<mpsc::UnboundedSender<Inbox>>,
    channel: u64,
    layouts: RefCell<Vec<Cached>>,
    groups: RefCell<Vec<(GroupKey, Rc<Ordered>)>>,
    /// What was sent to the library (the unit tests).
    #[cfg(test)]
    sent: RefCell<Vec<Cmd>>,
}

impl Default for Library {
    fn default() -> Library {
        Library {
            handle: None,
            expected: false,
            catalog: None,
            generation: 0,
            counts: Default::default(),
            notice: None,
            states: HashMap::new(),
            progress: None,
            refusal: None,
            filter: Filter::All,
            order: Vec::new(),
            sections: Vec::new(),
            days: Vec::new(),
            years: Vec::new(),
            today: today(),
            scroll: HashMap::new(),
            videos: Ordered::default(),
            found: Vec::new(),
            unticked: HashSet::new(),
            found_asked: false,
            music_tab: MusicTab::Songs,
            songs_scroll: (0.0, 0.0),
            folder: None,
            open_dirs: HashSet::new(),
            thumbs: Thumbs::new(THUMB_BUDGET),
            fresh: HashMap::new(),
            stagger: lucidra_kit::anim::Stagger::new(),
            jump: None,
            tree_x: HashMap::new(),
            last_scrolled: None,
            fade_now: Instant::now(),
            pending: HashMap::new(),
            failed: HashSet::new(),
            row_pending: HashMap::new(),
            rows: Thumbs::new(THUMB_BUDGET),
            pool: None,
            cache: None,
            cache_used: None,
            written: 0,
            to_app: None,
            channel: 0,
            layouts: RefCell::new(Vec::new()),
            groups: RefCell::new(Vec::new()),
            #[cfg(test)]
            sent: RefCell::new(Vec::new()),
        }
    }
}

/// The library's events for the subscription to pick up: (channel id, receiver).
static INBOX: Mutex<Option<(u64, mpsc::UnboundedReceiver<Inbox>)>> = Mutex::new(None);
static NEXT_CHANNEL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Days since 1970-01-01 now (UTC).
// ponytail: "Today" turns at midnight UTC; use the local date once a zone offset is read (the
// same lookup the catalog's modified-time dates need).
pub fn today() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
        .div_euclid(86_400)
}

impl Library {
    /// Starts the library: the catalog in `data`, thumbnails in `cache` (both off the UI thread
    /// from here on). Called once, from `State::start`.
    pub fn start(&mut self, data: PathBuf, cache: Option<PathBuf>, s: &settings::Library) {
        let (to, from) = mpsc::unbounded();
        self.channel = NEXT_CHANNEL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        *INBOX.lock().unwrap_or_else(|e| e.into_inner()) = Some((self.channel, from));
        let events = to.clone();
        self.handle = Some(lucidra_library::Library::start(
            data,
            lucidra_library::Options {
                skip_hidden: s.skip_hidden,
                // the start's rescan waits for the first catalog to be shown (`event`): it never
                // competes with the first frame and the catalog load
                scan_on_start: false,
                ..lucidra_library::Options::default()
            },
            move |e| {
                let _ = events.unbounded_send(Inbox::Event(e));
            },
        ));
        if let Some(dir) = &cache {
            trim_later(dir.clone(), s.cache_bytes(), to.clone());
        }
        self.cache = cache;
        self.to_app = Some(to);
    }

    /// The library's channel, while it runs (no timer: it wakes only when something is sent).
    pub fn subscription(&self) -> Option<Subscription<Msg>> {
        (self.channel != 0).then(|| Subscription::run_with(self.channel, inbox).map(Msg::In))
    }

    /// Thumbnails into `cache` without a library thread (measurements and tests: the requests and
    /// the pool run as in the app; their results go to a channel nobody reads).
    pub fn attach_cache(&mut self, cache: PathBuf) {
        let (to, _from) = mpsc::unbounded();
        self.cache = Some(cache);
        self.to_app = Some(to);
    }

    /// Shows `catalog` (tests and goldens; the app gets it from the library).
    pub fn show(&mut self, catalog: Catalog) {
        self.set_catalog(Arc::new(catalog));
    }

    fn set_catalog(&mut self, cat: Arc<Catalog>) {
        self.generation += 1;
        self.today = today().max(self.today);
        // the chosen folder, the open ones and the folder's scroll follow their folders by path:
        // a new catalog (every second while indexing) numbers folders anew (a folder found
        // before them shifts them); a folder that is gone is no longer chosen
        if let Some(old) = self.catalog.clone() {
            let moved = |d: u32| dir_key(&old, d).and_then(|k| find_dir(&cat, &k));
            let was = self.folder;
            self.folder = was.and_then(moved);
            if let (Some(a), Some(b)) = (was, self.folder)
                && let Some(at) = self.scroll.remove(&Which::Folder(a))
            {
                self.scroll.insert(Which::Folder(b), at);
            }
            self.open_dirs = self.open_dirs.iter().filter_map(|&d| moved(d)).collect();
        }
        if self.folder.is_none() {
            self.folder = cat.root_dirs.first().copied();
        }
        if self.open_dirs.is_empty() || self.catalog.is_none() {
            self.open_dirs = cat.root_dirs.iter().copied().collect();
        }
        let g = |n: usize| crate::view::library::group(n as u64);
        self.counts = [
            g(cat.timeline.len()),
            g(cat.roots.len()),
            g(cat.audio as usize),
            g(cat.videos as usize),
        ];
        self.videos = Ordered::of(&cat, |k| k == Kind::Video);
        self.catalog = Some(cat);
        self.reorder();
    }

    /// The Timeline's order and sections for the filter.
    fn reorder(&mut self) {
        let Some(cat) = &self.catalog else {
            (self.order, self.sections, self.days, self.years) = Default::default();
            return;
        };
        let filter = self.filter;
        let o = Ordered::of(cat, |k| match filter {
            Filter::All => k != Kind::Audio,
            Filter::Photos => k == Kind::Image,
            Filter::Videos => k == Kind::Video,
        });
        (self.order, self.sections, self.days, self.years) = (o.order, o.sections, o.days, o.years);
    }

    /// The day sections and days of grid `which` (a folder has none).
    pub fn sections_of(&self, which: Which) -> (&[Section], &[i64]) {
        match which {
            Which::Timeline => (&self.sections, &self.days),
            Which::Videos => (&self.videos.sections, &self.videos.days),
            Which::Folder(_) => (&[], &[]),
        }
    }

    /// Whether the library has no root (the empty state shows only once the catalog says so, or
    /// when the library is off: `--no-settings`, no data folder).
    pub fn empty(&self) -> bool {
        match &self.catalog {
            Some(c) => c.roots.is_empty(),
            None => self.handle.is_none() && !self.expected,
        }
    }

    /// The catalog is on its way (started or about to, not loaded yet): the page waits, empty, no
    /// spinner.
    pub fn loading(&self) -> bool {
        self.catalog.is_none() && (self.handle.is_some() || self.expected)
    }

    /// The library will start (once the window is open).
    pub fn expect(&mut self) {
        self.expected = true;
    }

    /// The window changed size, so every grid's area did too. iced reports a scroll area's
    /// viewport only while its content overflows it (`scrollable::notify_viewport`): a grid that
    /// fits the new size never reports again and kept the viewport it last reported — after a
    /// tiny window, a height of ~0 that put no row in the visible range (a blank grid, its
    /// thumbnails never asked). Each grid's viewport size becomes `area` (no smaller than the
    /// real one: then a grid that fits is drawn and asked whole); its offset is kept. A grid that
    /// overflows reports its exact viewport on the next frame.
    pub fn resized(&mut self, area: iced::Size) {
        for v in self.scroll.values_mut() {
            (v.1, v.2) = (area.height, area.width);
        }
    }

    /// Grid `which`'s scroll offset and viewport height as the view draws it, in an area `area`
    /// high around content `content` high: the offset it last reported, kept inside the content
    /// (a grid that fits has none), and the area's own height — iced's report is stale once the
    /// content fits (see [`Library::resized`]); the area (`responsive`'s) is always current.
    pub fn viewport(&self, which: Which, content: f32, area: f32) -> (f32, f32) {
        let y = self.scroll.get(&which).map_or(0.0, |v| v.0);
        let area = area.max(0.0);
        (y.clamp(0.0, (content - area).max(0.0)), area)
    }

    /// The items of grid `which`, in order.
    pub fn items_of(&self, which: Which) -> &[u32] {
        match which {
            Which::Timeline => &self.order,
            Which::Videos => &self.videos.order,
            Which::Folder(d) => self
                .catalog
                .as_ref()
                .and_then(|c| c.dirs.get(d as usize))
                .map_or(&[][..], |d| &d.items[..]),
        }
    }

    /// The sections of grid `which` cut by `by` (the zoom levels: day, month, year), cached per
    /// catalog, filter and cut. A folder has none.
    pub fn ordered(&self, which: Which, by: Grouping) -> Rc<Ordered> {
        let key = (which, self.generation, self.filter, by);
        let mut cache = self.groups.borrow_mut();
        if let Some(c) = cache.iter().find(|c| c.0 == key) {
            return c.1.clone();
        }
        let day = match which {
            Which::Timeline => Ordered {
                order: self.order.clone(),
                sections: self.sections.clone(),
                days: self.days.clone(),
                years: self.years.clone(),
                ..Ordered::default()
            }
            .regrouped(by),
            Which::Videos => self.videos.regrouped(by),
            Which::Folder(_) => Ordered::default(),
        };
        // ponytail: the day cut is a copy of the Timeline's fields (some hundred KB at 100k);
        // hold the Timeline as one `Ordered` when more of the app reads it that way.
        let made = Rc::new(day);
        cache.retain(|c| c.0.0 != which);
        cache.push((key, made.clone()));
        made
    }

    /// The layout of grid `which` at `width` (cached: a relayout only when the catalog, the
    /// filter, the shape or the width changes). `shape`: the layout setting and the zoom level
    /// (a bare layout is the Medium level).
    pub fn layout(&self, which: Which, width: f32, shape: impl Into<Shape>) -> Rc<Grid> {
        let shape = shape.into();
        let width = width.max(1.0).floor();
        let key = (which, self.generation, self.filter, shape, width as u32);
        let mut cache = self.layouts.borrow_mut();
        if let Some(c) = cache.iter().find(|c| c.key == key) {
            return c.grid.clone();
        }
        let grid = match (&self.catalog, which) {
            (Some(cat), Which::Timeline | Which::Videos) => {
                let ord = self.ordered(which, shape.grouping());
                Grid::build(
                    ord.order.len(),
                    |i| cat.items[ord.order[i] as usize].aspect(),
                    &ord.sections,
                    width,
                    shape.metrics(),
                )
            }
            (Some(_), Which::Folder(_)) => {
                let items = self.items_of(which);
                Grid::build(items.len(), |_| 1.0, &[], width, FOLDER)
            }
            (None, _) => Grid::default(),
        };
        let grid = Rc::new(grid);
        // (one grid is on screen at a time; the Timeline, a folder and Videos stay cached)
        cache.retain(|c| c.key.0 != which);
        cache.push(Cached {
            key,
            grid: grid.clone(),
        });
        if cache.len() > 4 {
            cache.remove(0);
        }
        grid
    }

    /// The width of the layout cached for grid `which` (what the view last laid out).
    pub fn laid_width(&self, which: Which) -> Option<u32> {
        let cache = self.layouts.borrow();
        cache.iter().find(|c| c.key.0 == which).map(|c| c.key.4)
    }

    /// Whether the item's root is offline (its tile is dimmed).
    pub fn offline(&self, item: u32) -> bool {
        let Some(cat) = &self.catalog else {
            return false;
        };
        let Some(it) = cat.items.get(item as usize) else {
            return false;
        };
        let root = cat.dirs[it.dir as usize].root as usize;
        cat.roots
            .get(root)
            .is_some_and(|r| self.states.get(&r.id) == Some(&RootState::Offline))
    }

    /// How many commands were sent (the app's unit tests).
    #[cfg(test)]
    pub(crate) fn sent_count(&self) -> usize {
        self.sent.borrow().len()
    }

    pub fn send(&self, cmd: Cmd) {
        #[cfg(test)]
        self.sent.borrow_mut().push(cmd.clone());
        if let Some(h) = &self.handle {
            h.send(cmd);
        }
    }

    pub fn update(&mut self, msg: Msg, settings: &mut settings::Library) -> (Task<Msg>, Effects) {
        let mut fx = Effects::default();
        let task = match msg {
            Msg::In(Inbox::Event(e)) => {
                self.event(e);
                Task::none()
            }
            Msg::In(Inbox::Thumb(id, rgba, final_, wrote)) => {
                self.thumb(id, rgba, final_, wrote, settings.cache_bytes());
                Task::none()
            }
            Msg::In(Inbox::Row(id, rgba, wrote)) => {
                self.row(id, rgba, wrote, settings.cache_bytes());
                Task::none()
            }
            Msg::Frame(now) => {
                self.tick(now);
                self.step_jump(now)
            }
            Msg::In(Inbox::CacheUsed(n)) => {
                self.cache_used = Some(n);
                Task::none()
            }
            Msg::Scrolled(which, y, h, w) => {
                self.scroll.insert(which, (y, h, w));
                self.last_scrolled = Some((which, y));
                // the user took the wheel (or a key) mid-glide: the glide lets go
                if self.jump.as_ref().is_some_and(|j| !j.near(y)) {
                    self.jump = None;
                }
                Task::none()
            }
            Msg::Filter(f) => {
                if self.filter != f {
                    self.filter = f;
                    self.reorder();
                    self.scroll.remove(&Which::Timeline);
                    return (to_top(), fx);
                }
                Task::none()
            }
            Msg::Layout(l) => {
                settings.layout = l;
                fx.save = true;
                Task::none()
            }
            Msg::Open(item, id, from) => {
                fx.open = self.resolve(item, &id).and_then(|i| self.open(i, from));
                if let (Some(Open::Photos(..)), Some(Thumb::Picture { handle, w, h, .. })) =
                    (&fx.open, self.thumbs.peek(&id))
                {
                    fx.cover = Some(Cover {
                        handle: handle.clone(),
                        w: *w,
                        h: *h,
                    });
                }
                Task::none()
            }
            Msg::Jump(y) => {
                // the offset glides to the date; at once where nothing animates
                use lucidra_kit::motion::Moving;
                let now = Instant::now();
                let from = self.last_scrolled.map_or(y, |(_, at)| at);
                let jump = Jump::new(from, y, now);
                if !jump.glide.moving(now) {
                    self.jump = None;
                    return (scroll_both(y), fx);
                }
                self.jump = Some(jump);
                Task::none()
            }
            Msg::PickFolder => pick_folder(),
            Msg::Picked(Some(p)) | Msg::Add(p) => {
                self.refusal = None;
                self.send(Cmd::AddRoot(p));
                Task::none()
            }
            Msg::Picked(None) => Task::none(),
            Msg::Remove(id) => {
                self.refusal = None;
                self.send(Cmd::RemoveRoot(id));
                Task::none()
            }
            Msg::Rescan(id) => {
                self.send(Cmd::Rescan(Some(id)));
                Task::none()
            }
            Msg::SkipHidden(on) => {
                settings.skip_hidden = on;
                fx.save = true;
                self.send(Cmd::SkipHidden(on));
                Task::none()
            }
            Msg::CacheSize(gb) => {
                if settings::Library::CACHE_GB.contains(&gb) {
                    settings.thumb_cache_gb = gb;
                    fx.save = true;
                    if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                        trim_later(dir.clone(), settings.cache_bytes(), to.clone());
                    }
                }
                Task::none()
            }
            Msg::ClearCache => {
                if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                    let (dir, to) = (dir.clone(), to.clone());
                    let _ = std::thread::Builder::new()
                        .name("lucidra-cache-clear".into())
                        .spawn(move || {
                            thumbs::clear(&dir);
                            let _ = to.unbounded_send(Inbox::CacheUsed(0));
                        });
                }
                // (the textures on screen stay; new ones are made again from the files)
                Task::none()
            }
            Msg::Select(d) => {
                self.folder = Some(d);
                let mut at = d;
                // the chosen folder's parents open in the tree
                while let Some(p) = self
                    .catalog
                    .as_ref()
                    .and_then(|c| c.dirs.get(at as usize))
                    .and_then(|x| x.parent)
                {
                    self.open_dirs.insert(p);
                    at = p;
                }
                self.scroll.remove(&Which::Folder(d));
                Task::none()
            }
            Msg::Toggle(d) => {
                let open = !self.open_dirs.remove(&d);
                if open {
                    self.open_dirs.insert(d);
                }
                let now = Instant::now();
                let was = !open;
                self.tree_x
                    .entry(d)
                    .or_insert_with(|| lucidra_kit::anim::Expand::new(was, now))
                    .set(open, now);
                Task::none()
            }
            Msg::In(Inbox::Found(found)) => {
                // (only folders under the home folder start ticked)
                self.unticked
                    .extend(found.iter().filter(|f| !f.ticked).map(|f| f.path.clone()));
                self.found = found;
                Task::none()
            }
            Msg::FoundToggle(path) => {
                if !self.unticked.remove(&path) {
                    self.unticked.insert(path);
                }
                Task::none()
            }
            Msg::AddFound(kind) => {
                let offered = self.offered(kind);
                self.refusal = None;
                for path in offered.into_iter().filter(|p| !self.unticked.contains(p)) {
                    self.found.retain(|f| f.path != path);
                    self.send(Cmd::AddRoot(path));
                }
                Task::none()
            }
            Msg::MusicTab(t) => {
                self.music_tab = t;
                Task::none()
            }
            Msg::SongsScrolled(y, h) => {
                self.songs_scroll = (y, h);
                Task::none()
            }
            Msg::PlaySong(at, id) => {
                fx.open = self.songs_from(at, &id).map(Open::Music);
                Task::none()
            }
        };
        (task, fx)
    }

    fn event(&mut self, e: Event) {
        match e {
            Event::Opened(Ok(None)) => {}
            Event::Opened(Ok(Some(_))) => {
                self.notice = Some(crate::i18n::s().l_catalog_replaced.to_string());
            }
            Event::Opened(Err(why)) => {
                self.notice = Some(crate::i18n::fmt(crate::i18n::s().l_catalog_failed, &[&why]));
                // the library is off this run: no root, the empty state
                self.set_catalog(Arc::new(Catalog::default()));
            }
            Event::InUse => {
                self.notice = Some(crate::i18n::s().l_in_use.to_string());
                self.set_catalog(Arc::new(Catalog::default()));
            }
            Event::WriteFailed(why) => {
                self.notice = Some(crate::i18n::fmt(crate::i18n::s().l_write_failed, &[&why]));
            }
            Event::Catalog(c) => {
                let first = self.catalog.is_none();
                self.set_catalog(c);
                if first {
                    self.look_for_folders();
                }
                // no scan running: the old catalog and the scan's buffers are freed; give the
                // memory back to the system (glibc keeps it otherwise; docs/perf.md), off the UI
                // thread
                if self.progress.is_none() {
                    let _ = std::thread::Builder::new()
                        .name("lucidra-trim".into())
                        .spawn(lucidra_player::trim_heap);
                }
                // the incremental rescan on start (PLAN Phase 3), once the grid can show
                if first {
                    self.send(Cmd::Rescan(None));
                }
            }
            Event::Roots(states) => self.states = states.into_iter().collect(),
            Event::Progress(p) => self.progress = Some(p),
            Event::Idle => self.progress = None,
            Event::Refused(r) => self.refusal = Some(r),
        }
    }

    /// The item `item` was when its view was built: the same index if it still holds asset `id`,
    /// else the item that does (the catalog reloaded meanwhile); `None` once it is gone.
    fn resolve(&self, item: u32, id: &Id) -> Option<u32> {
        let cat = self.catalog.as_ref()?;
        if cat.items.get(item as usize).is_some_and(|it| it.id == *id) {
            return Some(item);
        }
        cat.items
            .iter()
            .position(|it| it.id == *id)
            .map(|i| i as u32)
    }

    /// What opening `item` means.
    fn open(&self, item: u32, from: From) -> Option<Open> {
        if from == From::Cover {
            return None;
        }
        let cat = self.catalog.as_ref()?;
        let it = cat.items.get(item as usize)?;
        let path = cat.path(item)?;
        match it.kind {
            Kind::Video => Some(Open::Video(path)),
            Kind::Audio => {
                // the folder's music in its order, from this song
                let dir = &cat.dirs[it.dir as usize];
                let songs: Vec<u32> = dir
                    .items
                    .iter()
                    .copied()
                    .filter(|&i| cat.items[i as usize].kind == Kind::Audio)
                    .collect();
                let at = songs.iter().position(|&i| i == item).unwrap_or(0);
                Some(Open::Music(
                    songs[at..].iter().filter_map(|&i| cat.path(i)).collect(),
                ))
            }
            Kind::Image => {
                let seq: &[u32] = match from {
                    From::Timeline => &self.order,
                    From::Folder | From::Cover => &cat.dirs[it.dir as usize].items,
                };
                let photos: Vec<u32> = seq
                    .iter()
                    .copied()
                    .filter(|&i| cat.items[i as usize].kind == Kind::Image)
                    .collect();
                let at = photos.iter().position(|&i| i == item).unwrap_or(0);
                // ponytail: the Viewer gets the ±500 photos around this one (its list is paths);
                // give it a lazy sequence over the whole order when people step that far.
                let lo = at.saturating_sub(VIEWER_SPAN);
                let hi = (at + VIEWER_SPAN + 1).min(photos.len());
                let paths: Vec<PathBuf> =
                    photos[lo..hi].iter().filter_map(|&i| cat.path(i)).collect();
                Some(Open::Photos(paths, at - lo))
            }
        }
    }

    /// A frame of the fade clock: the finished ones leave the list.
    /// One frame of a jump to a date: the grid scrolled to where the glide is now (and exactly to
    /// its end).
    fn step_jump(&mut self, now: Instant) -> Task<Msg> {
        use lucidra_kit::motion::Moving;
        let Some(j) = self.jump.as_mut() else {
            return Task::none();
        };
        let (y, moving) = (j.glide.get(0, now).max(0.0), j.glide.moving(now));
        let y = if moving { y } else { j.glide.target()[0] };
        j.sent(y);
        if !moving {
            self.jump = None;
        }
        scroll_both(y)
    }

    /// The year card (its section at the Years level) that shows catalog item `item` as a cover.
    pub fn year_of(&self, which: Which, item: u32) -> Option<u32> {
        let ord = self.ordered(which, Grouping::Year);
        let k = ord.order.iter().position(|&i| i == item)? as u32;
        Some(
            ord.sections
                .partition_point(|s| s.start <= k)
                .saturating_sub(1) as u32,
        )
    }

    /// Puts grid `which`'s scroll offset at `y` now (a zoom step keeps its anchor in place): the
    /// view draws from it at once and the scroll area is told. A glide to a date lets go.
    pub fn scroll_to(&mut self, which: Which, y: f32) -> Task<Msg> {
        if let Some(v) = self.scroll.get_mut(&which) {
            v.0 = y;
        }
        self.last_scrolled = Some((which, y));
        self.jump = None;
        scroll_both(y)
    }

    /// Where a jump to a date has the scroll offset at `now` (none when not jumping).
    pub fn jump_at(&self, now: Instant) -> Option<f32> {
        self.jump.as_ref().map(|j| j.glide.get(0, now))
    }

    pub fn tick(&mut self, now: Instant) {
        self.fade_now = now;
        self.fresh.retain(|_, shown| shown.moving(now));
    }

    /// Goldens: every fade now began at `at` (so a frame `ms` later is the same on every run).
    #[doc(hidden)]
    pub fn retime_fades(&mut self, at: Instant) {
        self.fade_now = at;
        self.fresh
            .values_mut()
            .for_each(|s| *s = lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, at));
    }

    /// Some thumbnail is fading in (the frame clock is wanted).
    pub fn fading(&self) -> bool {
        !self.fresh.is_empty() || self.jump.is_some()
    }

    /// Forgets the tree folders that have finished opening or closing (`animating` scans the rest).
    pub fn prune_tree(&mut self, now: Instant) {
        use lucidra_kit::motion::Moving;
        self.tree_x.retain(|_, x| x.moving(now));
    }

    /// A folder is opening or closing in the tree at `now`.
    pub fn tree_moving(&self, now: Instant) -> bool {
        use lucidra_kit::motion::Moving;
        self.tree_x.values().any(|x| x.moving(now))
    }

    /// `id`'s thumbnail opacity (0..1, `Soft`): 1 unless it arrived a moment ago.
    /// Whether `id`'s thumbnail failed this session (it is not asked again).
    pub fn failed(&self, id: &Id) -> bool {
        self.failed.contains(id)
    }

    /// Whether `id`'s thumbnail is being made now (asked, not yet in).
    pub fn asked(&self, id: &Id) -> bool {
        self.pending.contains_key(id)
    }

    pub fn thumb_alpha(&self, id: &Id) -> f32 {
        match self.fresh.get(id) {
            Some(shown) => shown.alpha(self.fade_now),
            None => 1.0,
        }
    }

    fn thumb(&mut self, id: Id, rgba: Option<Arc<Rgba>>, final_: bool, wrote: u64, cap: u64) {
        if final_ {
            self.pending.remove(&id);
        }
        let entry = match rgba {
            Some(px) => {
                // a preview never replaces a final picture
                if !final_
                    && matches!(
                        self.thumbs.peek(&id),
                        Some(Thumb::Picture { final_: true, .. })
                    )
                {
                    return;
                }
                let bytes = px.pixels.len();
                let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                let (w, h) = (px.width, px.height);
                (
                    Thumb::Picture {
                        handle: Handle::from_rgba(w, h, px.pixels),
                        w,
                        h,
                        final_,
                    },
                    bytes,
                )
            }
            None => {
                if final_ {
                    self.failed.insert(id);
                }
                (Thumb::None, 64)
            }
        };
        // AC-MR-6: a picture that turns up on a tile that had none fades in, if it was made just
        // now (a preview, or written to the cache: `wrote`); one read back from the disk cache
        // appears at once (it was "already cached"), and so does a final one after its preview.
        // ponytail: "cached" is the disk cache's, not "already in view at first paint"; track
        // the first frame's tiles if a freshly started grid should not fade its first screen.
        let first = matches!(entry.0, Thumb::Picture { .. })
            && !matches!(self.thumbs.peek(&id), Some(Thumb::Picture { .. }));
        if first && (wrote > 0 || !final_) {
            self.fade_in(id);
        }
        self.thumbs.insert(id, entry.0, entry.1);
        self.written += wrote;
        self.maybe_trim(cap);
    }

    /// `id`'s picture fades in from now (not with reduced motion or on the CPU renderer).
    fn fade_in(&mut self, id: Id) {
        if lucidra_kit::motion::reduced() || lucidra_kit::fade::cpu() {
            return;
        }
        let now = Instant::now();
        self.fade_now = now;
        self.fresh.insert(
            id,
            lucidra_kit::motion::Shown::opening(lucidra_kit::motion::THUMB, now),
        );
    }

    /// Trims the disk cache to `cap` once enough was written since the last trim.
    fn maybe_trim(&mut self, cap: u64) {
        if self.written >= TRIM_EVERY {
            self.written = 0;
            if let (Some(dir), Some(to)) = (&self.cache, &self.to_app) {
                trim_later(dir.clone(), cap, to.clone());
            }
        }
    }

    /// A song row's cover arrived (or none: the song has no cover). Fades in like a thumbnail made
    /// just now (`wrote`), appears at once when it came from the disk cache.
    fn row(&mut self, id: Id, rgba: Option<Arc<Rgba>>, wrote: u64, cap: u64) {
        self.row_pending.remove(&id);
        let entry = match rgba {
            Some(px) => {
                let bytes = px.pixels.len();
                let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                let (w, h) = (px.width, px.height);
                let picture = Thumb::Picture {
                    handle: Handle::from_rgba(w, h, px.pixels),
                    w,
                    h,
                    final_: true,
                };
                if wrote > 0 && !matches!(self.rows.peek(&id), Some(Thumb::Picture { .. })) {
                    self.fade_in(id);
                }
                (picture, bytes)
            }
            None => (Thumb::None, 64),
        };
        self.rows.insert(id, entry.0, entry.1);
        self.written += wrote;
        self.maybe_trim(cap);
    }

    /// Asks for the thumbnails of what `which` shows (and one screen ahead), cancels what left
    /// it (AC-LIB-6). Called after every update that may change what is on screen.
    pub fn want(&mut self, which: Option<Which>, shape: impl Into<Shape>, fallback_width: f32) {
        let shape = shape.into();
        let Some(which) = which else {
            self.cancel_all();
            self.thumbs.pin(HashSet::new());
            self.rows.pin(HashSet::new());
            return;
        };
        let Some(cat) = self.catalog.clone() else {
            return;
        };
        let Some(cache) = self.cache.clone() else {
            return;
        };
        let (y, h, w) = self
            .scroll
            .get(&which)
            .copied()
            .unwrap_or((0.0, 900.0, fallback_width));
        let grid = self.layout(which, w, shape);
        let screen = grid.items_in(y, y + h);
        let ahead = grid.items_in((y - h).max(0.0), y + 2.0 * h);
        let items: Vec<u32> = match which {
            Which::Folder(_) => self.items_of(which)[ahead.clone()].to_vec(),
            _ => self.ordered(which, shape.grouping()).order[ahead.clone()].to_vec(),
        };
        let urgent =
            screen.start.saturating_sub(ahead.start)..screen.end.saturating_sub(ahead.start);
        self.ask(&cat, cache, items, urgent, None);
    }

    /// Pins `items` (catalog indexes: what is on screen and around it), cancels the requests of
    /// what left it and asks for the thumbnails not made yet, the `urgent` positions first. With
    /// `row`, a picture is made that many px square (a song's cover in a list row) on the worker.
    fn ask(
        &mut self,
        cat: &Arc<Catalog>,
        cache: PathBuf,
        items: Vec<u32>,
        urgent: std::ops::Range<usize>,
        row: Option<u32>,
    ) {
        let wanted: HashSet<Id> = items.iter().map(|&i| cat.items[i as usize].id).collect();
        let rows = row.is_some();
        {
            let (store, pending) = match rows {
                true => (&mut self.rows, &mut self.row_pending),
                false => (&mut self.thumbs, &mut self.pending),
            };
            // what is on screen and around it stays in memory whatever the budget (it is asked
            // first, so it is the oldest: an unpinned LRU evicted the screen for the prefetch)
            store.pin(wanted.clone());
            // stale requests: cancelled before they start
            pending.retain(|id, t| {
                let keep = wanted.contains(id);
                if !keep {
                    t.cancel();
                }
                keep
            });
        }
        let Some(to) = self.to_app.clone() else {
            return;
        };
        if self.pool.is_none() {
            self.pool = Some(Pool::new(
                THUMB_THREADS.min(Pool::threads_for_this_machine()),
            ));
        }
        let pool = self.pool.as_ref().expect("made above");
        let (store, pending) = match rows {
            true => (&mut self.rows, &mut self.row_pending),
            false => (&mut self.thumbs, &mut self.pending),
        };
        for (k, &item) in items.iter().enumerate() {
            let it = &cat.items[item as usize];
            let has_final = matches!(
                store.get_mut(&it.id),
                Some(Thumb::None | Thumb::Picture { final_: true, .. })
            );
            if has_final || (!rows && self.failed.contains(&it.id)) || pending.contains_key(&it.id)
            {
                continue;
            }
            let Some(path) = cat.path(item) else { continue };
            let on_screen = urgent.contains(&k);
            let (id, kind, cache, to, to_panic) =
                (it.id, it.kind, cache.clone(), to.clone(), to.clone());
            let ticket = pool.submit(
                if on_screen { 0 } else { 1 },
                move |ticket| {
                    if ticket.cancelled() {
                        return;
                    }
                    let before = thumbs::file(&cache, &id).exists();
                    let preview_to = to.clone();
                    let made = thumbs::load_or_make(
                        &cache,
                        &id,
                        &path,
                        kind,
                        ticket,
                        |p| {
                            if row.is_none() {
                                let _ = preview_to.unbounded_send(Inbox::Thumb(
                                    id,
                                    Some(Arc::new(p)),
                                    false,
                                    0,
                                ));
                            }
                        },
                        &*crate::film_frames::source(ticket),
                    );
                    let wrote = match (&made, before) {
                        (thumbs::Made::Picture(_), false) => {
                            std::fs::metadata(thumbs::file(&cache, &id)).map_or(0, |m| m.len())
                        }
                        _ => 0,
                    };
                    let px = match made {
                        thumbs::Made::Picture(p) => Some(Arc::new(p)),
                        thumbs::Made::None => None,
                        // nothing final: the tile left the screen (its request is already out of
                        // `pending`); asked again when it comes back
                        thumbs::Made::Cancelled => return,
                    };
                    let _ = match row {
                        // (a list row's cover: shrunk here, off the UI thread, to a small texture
                        // of its own; the 320 px thumbnail stays the file's one cached picture)
                        Some(side) => to.unbounded_send(Inbox::Row(
                            id,
                            px.and_then(|p| {
                                lucidra_media::cover::row_from_thumb(&p, side).map(Arc::new)
                            }),
                            wrote,
                        )),
                        None => to.unbounded_send(Inbox::Thumb(id, px, true, wrote)),
                    };
                },
                move || {
                    let _ = match row {
                        Some(_) => to_panic.unbounded_send(Inbox::Row(id, None, 0)),
                        None => to_panic.unbounded_send(Inbox::Thumb(id, None, true, 0)),
                    };
                },
            );
            pending.insert(it.id, ticket);
        }
    }

    /// Looks for the user's standard media folders once, off the UI thread, when a page could
    /// offer one (no library folder yet, or no music or no videos in it): a few stats, no walk.
    fn look_for_folders(&mut self) {
        let Some(cat) = &self.catalog else { return };
        let wanted = cat.roots.is_empty() || cat.audio == 0 || cat.videos == 0;
        if self.found_asked || !wanted {
            return;
        }
        let Some(to) = self.to_app.clone() else {
            return;
        };
        self.found_asked = true;
        let _ = std::thread::Builder::new()
            .name("lucidra-folders".into())
            .spawn(move || {
                let _ = to.unbounded_send(Inbox::Found(lucidra_core::folders::detect()));
            });
    }

    /// The found folders a page offers: of `kind` (all kinds: `None`), not a library folder yet
    /// (nor inside one: it is indexed already, nor holding one: adding it would be refused).
    pub fn offered(&self, kind: Option<lucidra_core::folders::Standard>) -> Vec<PathBuf> {
        let roots: Vec<&std::path::Path> = self
            .catalog
            .as_ref()
            .map(|c| c.roots.iter().map(|r| r.path.as_path()).collect())
            .unwrap_or_default();
        self.found
            .iter()
            .filter(|f| kind.is_none_or(|k| f.kind == k))
            .filter(|f| !roots.iter().any(|r| overlaps(&f.path, r)))
            .map(|f| f.path.clone())
            .collect()
    }

    /// The songs of All songs from song `at` (asset `id`; found again after a reload) on, in the
    /// list's order, as paths for the player's queue.
    // ponytail: at most SONGS_QUEUED songs are queued from the clicked one; queue lazily (or the
    // album / artist) once the Music library has its own views.
    fn songs_from(&self, at: u32, id: &Id) -> Option<Vec<PathBuf>> {
        let cat = self.catalog.as_ref()?;
        let same = |i: usize| {
            cat.songs
                .get(i)
                .and_then(|s| cat.items.get(s.item as usize))
                .is_some_and(|it| it.id == *id)
        };
        let at = match same(at as usize) {
            true => at as usize,
            false => (0..cat.songs.len()).find(|&i| same(i))?,
        };
        Some(
            cat.songs[at..]
                .iter()
                .take(SONGS_QUEUED)
                .filter_map(|s| cat.path(s.item))
                .collect(),
        )
    }

    fn cancel_all(&mut self) {
        for (_, t) in self.pending.drain().chain(self.row_pending.drain()) {
            t.cancel();
        }
    }

    /// Where grid `which` scrolls to bring the photo at `path` into view after the Viewer
    /// closed (AC-UXF-4): `None` when it is on screen already, is not in the grid, or the grid
    /// was never laid out; else the offset that centres its row.
    // ponytail: a linear scan of the grid's items by file name (one user action, 100k names in
    // a few ms); an id -> position map when the Viewer carries ids instead of paths.
    // ponytail: a grid never scrolled has no viewport height on record: the window's stands in
    // for it (the grid is a little shorter); the real height when the grid reports it at open.
    pub fn reveal(&self, which: Which, path: &std::path::Path, window_h: f32) -> Option<f32> {
        let cat = self.catalog.as_ref()?;
        let name = path.file_name()?;
        let at = self.items_of(which).iter().position(|&i| {
            *cat.items[i as usize].name == *name && cat.path(i).as_deref() == Some(path)
        })?;
        let (y, h, w) = self.scroll.get(&which).copied().unwrap_or((0.0, 0.0, 0.0));
        // (the layout the rows are read from is the one this catalog, filter and width made: a
        // grid laid out before a reload, a filter or a resize has other rows)
        let grid = self
            .layouts
            .borrow()
            .iter()
            .find(|c| {
                c.key.0 == which
                    && c.key.1 == self.generation
                    && c.key.2 == self.filter
                    // (a year card lays out covers: its indexes are not day-order positions)
                    && c.key.3.grouping() != Grouping::Year
                    && (w <= 0.0 || c.key.4 == w.max(1.0).floor() as u32)
            })
            .map(|c| c.grid.clone())?;
        let row = grid.rows.iter().find(|r| match r.kind {
            crate::grid::Kind::Tiles { items } => {
                (items.0 as usize..items.1 as usize).contains(&at)
            }
            crate::grid::Kind::Header(_) => false,
        })?;
        let h = if h > 0.0 { h } else { window_h };
        if h <= 0.0 || (row.y >= y && row.y + row.h <= y + h) {
            return None;
        }
        Some((row.y + row.h / 2.0 - h / 2.0).max(0.0))
    }

    /// A grid's year rail: (year, y) for the first section of each year, newest first, at the
    /// level `shape` (the Years level has none).
    pub fn years(&self, which: Which, grid: &Grid, shape: impl Into<Shape>) -> Vec<(i64, f32)> {
        let shape = shape.into();
        if shape.zoom == lucidra_core::zoom::Zoom::Years || matches!(which, Which::Folder(_)) {
            return Vec::new();
        }
        let ord = self.ordered(which, shape.grouping());
        ord.years
            .iter()
            .filter_map(|&(year, s)| grid.section_y(s).map(|y| (year, y)))
            .collect()
    }
}

/// A folder by what it is, not by its place in one catalog: its root's id and the names down to
/// it.
fn dir_key(cat: &Catalog, d: u32) -> Option<(i64, Vec<std::ffi::OsString>)> {
    let mut names = Vec::new();
    let mut at = cat.dirs.get(d as usize)?;
    while let Some(p) = at.parent {
        names.push(at.name.clone());
        at = cat.dirs.get(p as usize)?;
    }
    names.reverse();
    Some((cat.roots.get(at.root as usize)?.id, names))
}

/// The folder `key` names in `cat` (its children searched by name, level by level).
fn find_dir(cat: &Catalog, key: &(i64, Vec<std::ffi::OsString>)) -> Option<u32> {
    let r = cat.roots.iter().position(|r| r.id == key.0)?;
    let mut at = *cat.root_dirs.get(r)?;
    for name in &key.1 {
        at = *cat
            .dirs
            .get(at as usize)?
            .children
            .iter()
            .find(|&&c| cat.dirs.get(c as usize).is_some_and(|d| d.name == *name))?;
    }
    Some(at)
}

/// The Timeline's scroll area (the rail scrolls it).
pub const TIMELINE_ID: &str = "library-timeline";
/// The Videos page's scroll area (its rail scrolls it).
pub const VIDEOS_ID: &str = "library-videos";
/// The Music page's song list.
pub const SONGS_ID: &str = "library-songs";

/// A jump to a date: the scroll offset's glide and the last two offsets sent (what a scroll
/// report that is not the user's can be).
struct Jump {
    glide: lucidra_kit::anim::Glide<1>,
    sent: [f32; 2],
}

impl Jump {
    fn new(from: f32, to: f32, now: Instant) -> Jump {
        let mut glide = lucidra_kit::anim::Glide::new([from], now);
        glide.set([to], now);
        Jump {
            glide,
            sent: [from, from],
        }
    }

    fn sent(&mut self, y: f32) {
        self.sent = [self.sent[1], y];
    }

    /// Is a scrolled-to `y` one of ours (between the last two offsets sent, a little over)?
    // ponytail: a wheel step inside that band is taken for ours; a glide of a few px per frame
    // makes the band thin, so a user's step (50 px and more) lets it go.
    fn near(&self, y: f32) -> bool {
        let (lo, hi) = (
            self.sent[0].min(self.sent[1]),
            self.sent[0].max(self.sent[1]),
        );
        y >= lo - 4.0 && y <= hi + 4.0
    }
}

/// Scrolls the Timeline's and the Videos page's grid to `y` (one dated grid is on screen at a time:
/// the other id finds no scroll area).
fn scroll_both(y: f32) -> Task<Msg> {
    let to = |id| {
        iced::widget::operation::scroll_to(
            id,
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
        )
    };
    Task::batch([to(TIMELINE_ID), to(VIDEOS_ID)])
}

fn to_top() -> Task<Msg> {
    iced::widget::operation::scroll_to(
        TIMELINE_ID,
        iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
    )
}

/// Trims the cache to `cap` on a thread of its own, then reports its size.
fn trim_later(dir: PathBuf, cap: u64, to: mpsc::UnboundedSender<Inbox>) {
    let _ = std::thread::Builder::new()
        .name("lucidra-cache-trim".into())
        .spawn(move || {
            let used = thumbs::trim(&dir, cap);
            let _ = to.unbounded_send(Inbox::CacheUsed(used));
        });
}

/// The library's events for the subscription keyed `channel` (an empty stream once taken).
fn inbox(channel: &u64) -> impl Stream<Item = Inbox> + use<> {
    let mut slot = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    let rx = match slot.take() {
        Some((c, rx)) if c == *channel => Some(rx),
        other => {
            *slot = other;
            None
        }
    };
    iced::futures::stream::iter(rx).flatten()
}

/// The system's folder dialog (rfd, as Ctrl+O's): the picked folder becomes a root.
// ponytail: the dialog has no parent window (not modal to Lucidra's), as Ctrl+O's.
fn pick_folder() -> Task<Msg> {
    let dialog = rfd::AsyncFileDialog::new().set_title(crate::i18n::s().dialog_add_folder);
    Task::perform(
        async move { dialog.pick_folder().await.map(|h| h.path().to_path_buf()) },
        Msg::Picked,
    )
}

/// `a` and `b` are the same folder, or one is inside the other (the library's `add` refuses
/// those as `Duplicate` and `Nested`; Windows' file systems ignore case).
fn overlaps(a: &std::path::Path, b: &std::path::Path) -> bool {
    let fold = |p: &std::path::Path| match cfg!(windows) {
        true => PathBuf::from(p.to_string_lossy().to_lowercase()),
        false => p.to_path_buf(),
    };
    let (a, b) = (fold(a), fold(b));
    a.starts_with(&b) || b.starts_with(&a)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use lucidra_library::db::Root;
    use lucidra_library::{Dir, Item};
    use std::ffi::OsString;

    /// A catalog of `n` photos (a few videos), one per hour back from day 20000.
    pub(crate) fn catalog(n: usize) -> Catalog {
        let mut cat = Catalog {
            roots: vec![Root {
                id: 1,
                path: PathBuf::from("/pics"),
                added_at: 0,
                last_scan_at: Some(0),
            }],
            root_dirs: vec![0],
            dirs: vec![Dir {
                root: 0,
                parent: None,
                name: OsString::new(),
                children: Vec::new(),
                items: Vec::new(),
                total: n as u32,
                bytes: 0,
            }],
            ..Catalog::default()
        };
        for i in 0..n {
            let kind = if i % 10 == 3 {
                Kind::Video
            } else {
                Kind::Image
            };
            cat.items.push(Item {
                id: {
                    let mut id = [0u8; 32];
                    id[..8].copy_from_slice(&(i as u64).to_le_bytes());
                    id
                },
                kind,
                dir: 0,
                name: OsString::from(format!("IMG_{i:05}.jpg")).into_boxed_os_str(),
                size: 1000,
                width: [4000, 3000, 1920][i % 3],
                height: [3000, 4000, 1080][i % 3],
                date: 20_000 * 86_400 - i as i64 * 3600,
                duration_ms: if kind == Kind::Video { 42_000 } else { 0 },
            });
            cat.dirs[0].items.push(i as u32);
            cat.timeline.push(i as u32);
        }
        cat
    }

    #[test]
    fn ac_lib_10_days_make_sections_and_the_filter_reorders() {
        let mut l = Library::default();
        l.show(catalog(100));
        assert_eq!(l.order.len(), 100);
        // one per hour: 24 a day, the first day starts at midnight
        assert_eq!(l.sections[0].len, 1);
        assert_eq!(l.sections[1].len, 24);
        assert_eq!(l.days[0] - l.days[1], 1);
        let mut s = settings::Library::default();
        let _ = l.update(Msg::Filter(Filter::Videos), &mut s);
        assert_eq!(l.order.len(), 10);
        assert!(l.order.iter().all(|&i| i % 10 == 3));
    }

    #[test]
    fn ac_lib_12_a_photo_opens_with_its_neighbours_a_video_alone() {
        let mut l = Library::default();
        l.show(catalog(2000));
        let Some(Open::Photos(paths, at)) = l.open(1500, From::Timeline) else {
            panic!("photos")
        };
        assert_eq!(paths[at], PathBuf::from("/pics/IMG_01500.jpg"));
        assert!(paths.len() <= 2 * VIEWER_SPAN + 1);
        assert!(
            paths
                .iter()
                .all(|p| !p.to_string_lossy().ends_with("3.jpg")),
            "photos only"
        );
        assert_eq!(
            l.open(3, From::Timeline),
            Some(Open::Video(PathBuf::from("/pics/IMG_00003.jpg")))
        );
    }

    /// A catalog with folders `names` under one root (each with one photo), in this order.
    fn folders(names: &[&str]) -> Catalog {
        let mut cat = catalog(0);
        for (k, n) in names.iter().enumerate() {
            let d = cat.dirs.len() as u32;
            cat.dirs.push(Dir {
                root: 0,
                parent: Some(0),
                name: OsString::from(n),
                children: Vec::new(),
                items: vec![k as u32],
                total: 1,
                bytes: 0,
            });
            cat.dirs[0].children.push(d);
            cat.items.push(Item {
                id: [n
                    .bytes()
                    .fold(7u8, |h, b| h.wrapping_mul(31).wrapping_add(b)); 32],
                kind: Kind::Image,
                dir: d,
                name: OsString::from(format!("{n}.jpg")).into_boxed_os_str(),
                size: 1,
                width: 4,
                height: 3,
                date: 0,
                duration_ms: 0,
            });
        }
        cat
    }

    /// Review (low): a folder's open / close motion is forgotten once it has finished.
    #[test]
    fn ac_ml_7_a_finished_tree_motion_is_pruned() {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let mut l = Library::default();
        l.show(folders(&["Amman", "Wadi Rum"]));
        let mut s = settings::Library::default();
        let _ = l.update(Msg::Toggle(1), &mut s);
        let now = Instant::now();
        assert_eq!(l.tree_x.len(), 1);
        l.prune_tree(now);
        assert_eq!(l.tree_x.len(), 1, "still opening");
        l.prune_tree(now + std::time::Duration::from_secs(3));
        assert!(l.tree_x.is_empty());
    }

    #[test]
    fn review_the_chosen_and_open_folders_follow_their_paths_across_catalogs() {
        let mut l = Library::default();
        l.show(folders(&["Amman", "Wadi Rum"]));
        let mut s = settings::Library::default();
        let _ = l.update(Msg::Select(2), &mut s); // Wadi Rum
        let _ = l.update(Msg::Toggle(1), &mut s); // Amman open
        let wadi_photo = l.catalog.as_ref().unwrap().items[1].id;
        // indexing found "Aqaba" first: every folder after it moved one place
        l.show(folders(&["Aqaba", "Amman", "Wadi Rum"]));
        let cat = l.catalog.clone().unwrap();
        let name = |d: u32| cat.dirs[d as usize].name.to_string_lossy().into_owned();
        assert_eq!(l.folder.map(name).as_deref(), Some("Wadi Rum"));
        assert!(l.open_dirs.iter().any(|&d| name(d) == "Amman"));
        assert!(l.open_dirs.iter().all(|&d| name(d) != "Aqaba"));
        // a click on a tile of the old catalog opens that photo, not the one now at its index
        let fx = l.update(Msg::Open(1, wadi_photo, From::Folder), &mut s).1;
        assert_eq!(
            fx.open,
            Some(Open::Photos(
                vec![PathBuf::from("/pics/Wadi Rum/Wadi Rum.jpg")],
                0
            ))
        );
    }

    #[test]
    fn ac_uxf_4_the_grid_scrolls_to_the_photo_the_viewer_showed() {
        let mut l = Library::default();
        l.show(catalog(5000));
        l.scroll.insert(Which::Timeline, (0.0, 900.0, 1200.0));
        let grid = l.layout(Which::Timeline, 1200.0, GridLayout::Justified);
        let cat = l.catalog.clone().unwrap();
        let far = l.order[4000];
        let y = l
            .reveal(Which::Timeline, &cat.path(far).unwrap(), 900.0)
            .expect("a photo far below is brought into view");
        assert!(y > 0.0 && y < grid.height, "{y} of {}", grid.height);
        // the photo's row is on screen at that offset
        let shown = grid.items_in(y, y + 900.0);
        assert!(shown.contains(&4000), "{shown:?}");
        // already on screen: nothing to do; a path that is not in the grid: nothing either
        let near = l.order[1];
        assert_eq!(
            l.reveal(Which::Timeline, &cat.path(near).unwrap(), 900.0),
            None
        );
        assert_eq!(
            l.reveal(Which::Timeline, std::path::Path::new("/no/such.jpg"), 900.0),
            None
        );
    }

    /// AC-UXF-4 (break B8): a grid never scrolled (no viewport on record) still reveals a far
    /// photo, by the window's height; a layout from before a reload or a resize is not trusted.
    #[test]
    fn ac_uxf_4_reveal_works_on_an_unscrolled_grid_and_trusts_only_a_fresh_layout() {
        let mut l = Library::default();
        l.show(catalog(5000));
        let _ = l.layout(Which::Timeline, 1200.0, GridLayout::Justified);
        let cat = l.catalog.clone().unwrap();
        let far = cat.path(l.order[4000]).unwrap();
        assert!(!l.scroll.contains_key(&Which::Timeline));
        assert!(
            l.reveal(Which::Timeline, &far, 900.0).is_some(),
            "no scroll on record: the window's height stands in"
        );
        // laid out at another width than the grid on screen was: its rows are not these rows
        l.scroll.insert(Which::Timeline, (0.0, 900.0, 800.0));
        assert_eq!(
            l.reveal(Which::Timeline, &far, 900.0),
            None,
            "a stale width"
        );
        // a catalog that came in since: the old layout is gone from trust
        l.scroll.remove(&Which::Timeline);
        l.show(catalog(5000));
        assert_eq!(
            l.reveal(Which::Timeline, &far, 900.0),
            None,
            "a stale catalog"
        );
    }

    #[test]
    fn review_tiles_on_screen_are_never_evicted_by_the_prefetch() {
        let mut l = Library::default();
        l.show(catalog(5000));
        // a budget for ~10 thumbnails: far less than a screen and its neighbours
        l.thumbs = Thumbs::new(10 * 320 * 320 * 4);
        let dir = std::env::temp_dir().join(format!("lucidra-app-pin-{}", std::process::id()));
        l.cache = Some(dir.clone());
        let (to, _from) = mpsc::unbounded();
        l.to_app = Some(to);
        l.scroll.insert(Which::Timeline, (0.0, 1440.0, 2560.0));
        l.want(Some(Which::Timeline), GridLayout::Justified, 2560.0);
        let grid = l.layout(Which::Timeline, 2560.0, GridLayout::Justified);
        let cat = l.catalog.clone().unwrap();
        let on_screen: Vec<Id> = l.order[grid.items_in(0.0, 1440.0)]
            .iter()
            .map(|&i| cat.items[i as usize].id)
            .collect();
        let asked: Vec<Id> = l.order[grid.items_in(0.0, 2880.0)]
            .iter()
            .map(|&i| cat.items[i as usize].id)
            .collect();
        assert!(on_screen.len() > 10);
        // the screen's thumbnails arrive first, then the prefetch's
        for id in &asked {
            let px = Rgba {
                width: 320,
                height: 320,
                pixels: vec![0; 320 * 320 * 4],
            };
            l.thumb(*id, Some(Arc::new(px)), true, 0, u64::MAX);
        }
        let gone = on_screen
            .iter()
            .filter(|id| l.thumbs.peek(id).is_none())
            .count();
        assert_eq!(
            gone, 0,
            "{gone} tiles on screen were evicted and stay blank"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn ac_lib_6_only_what_is_on_screen_and_ahead_is_asked_and_stale_is_cancelled() {
        let mut l = Library::default();
        l.show(catalog(5000));
        let dir = std::env::temp_dir().join(format!("lucidra-app-thumbs-{}", std::process::id()));
        l.cache = Some(dir.clone());
        let (to, _from) = mpsc::unbounded();
        l.to_app = Some(to);
        l.scroll.insert(Which::Timeline, (0.0, 900.0, 1200.0));
        l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
        let first: HashSet<Id> = l.pending.keys().copied().collect();
        assert!(
            !first.is_empty() && first.len() < 200,
            "{} asked",
            first.len()
        );
        // far down: the first screen's requests are cancelled, new ones asked
        let tickets: Vec<Ticket> = l.pending.values().cloned().collect();
        l.scroll.insert(Which::Timeline, (200_000.0, 900.0, 1200.0));
        l.want(Some(Which::Timeline), GridLayout::Justified, 1200.0);
        assert!(l.pending.keys().all(|id| !first.contains(id)));
        assert!(tickets.iter().all(Ticket::cancelled));
        // leaving the page cancels everything
        l.want(None, GridLayout::Justified, 1200.0);
        assert!(l.pending.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// AC-TZ-6: at every zoom level only the thumbnails on screen and one screen around them are
    /// asked (the cached 320 px ones, nothing else is decoded), and the Years level asks a few
    /// covers per year, not the library.
    #[test]
    fn ac_tz_6_every_level_asks_only_what_is_on_screen_and_the_year_cards_only_covers() {
        use lucidra_core::settings::GridLayout;
        use lucidra_core::zoom::Zoom;
        let mut cat = catalog(6000);
        for (i, it) in cat.items.iter_mut().enumerate() {
            it.date = (20_000 - 2 * i as i64) * 86_400 + 3600;
        }
        for zoom in Zoom::ALL {
            let mut l = Library::default();
            l.show(cat.clone());
            let dir = std::env::temp_dir()
                .join(format!("lucidra-app-tz6-{}-{zoom:?}", std::process::id()));
            l.cache = Some(dir.clone());
            let (to, _from) = mpsc::unbounded();
            l.to_app = Some(to);
            let shape = Shape {
                mode: GridLayout::Justified,
                zoom,
            };
            let grid = l.layout(Which::Timeline, 958.0, shape);
            let (y, h) = (grid.height / 3.0, 700.0);
            l.scroll.insert(Which::Timeline, (y, h, 958.0));
            l.want(Some(Which::Timeline), shape, 958.0);
            let ahead = grid.items_in((y - h).max(0.0), y + 2.0 * h);
            let ord = l.ordered(Which::Timeline, shape.grouping());
            let allowed: HashSet<Id> = ord.order[ahead.clone()]
                .iter()
                .map(|&i| l.catalog.as_ref().unwrap().items[i as usize].id)
                .collect();
            let asked: HashSet<Id> = l.pending.keys().copied().collect();
            assert!(!asked.is_empty(), "{zoom:?}: nothing asked");
            assert!(asked.is_subset(&allowed), "{zoom:?}: asked past the screen");
            assert!(asked.len() < 1500, "{zoom:?}: {} asked", asked.len());
            if zoom == Zoom::Years {
                assert!(
                    ord.order.len() <= crate::zoom::shape::COVERS * ord.sections.len()
                        && ord.order.len() < 300,
                    "covers only: {}",
                    ord.order.len()
                );
            }
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Bug (breaker, 6e63eaf): a tiny window's viewport (0 or 1 px high, 0 to 120 wide), then a
    /// window the grid fits in: iced reports no new viewport, and every tile's thumbnail must
    /// still be asked (none was: the visible range of a 0-high viewport is empty).
    #[test]
    fn bug_a_grid_that_fits_after_a_tiny_window_asks_every_thumbnail() {
        for tiny in [(0.0, 0.0, 0.0), (0.0, 1.0, 1.0), (900.0, 1.0, 120.0)] {
            for which in [Which::Timeline, Which::Folder(0)] {
                let mut l = Library::default();
                let mut cat = catalog(12);
                cat.dirs[0].items = (0..12).collect();
                l.show(cat);
                let dir = std::env::temp_dir()
                    .join(format!("lucidra-app-resized-{}", std::process::id()));
                l.cache = Some(dir.clone());
                let (to, _from) = mpsc::unbounded();
                l.to_app = Some(to);
                l.scroll.insert(which, tiny);
                l.resized(iced::Size::new(1458.0, 1000.0));
                let mode = match which {
                    Which::Timeline | Which::Videos => GridLayout::Justified,
                    Which::Folder(_) => GridLayout::Square,
                };
                l.want(Some(which), mode, 1458.0);
                // (the offset is kept: iced still holds it)
                assert_eq!(l.scroll[&which], (tiny.0, 1000.0, 1458.0));
                assert_eq!(l.pending.len(), 12, "{which:?} after {tiny:?}");
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    /// The view's viewport: the area's height, the offset inside the content (none when it fits),
    /// whatever was reported before; 0-high areas and no report at all.
    #[test]
    fn bug_the_drawn_viewport_is_the_area_and_an_offset_inside_the_content() {
        let mut l = Library::default();
        let t = Which::Timeline;
        assert_eq!(l.viewport(t, 3000.0, 800.0), (0.0, 800.0));
        l.scroll.insert(t, (900.0, 1.0, 120.0));
        // fits: no offset, whatever iced last said
        assert_eq!(l.viewport(t, 700.0, 800.0), (0.0, 800.0));
        // overflows: the offset, at most the content's end
        assert_eq!(l.viewport(t, 3000.0, 800.0), (900.0, 800.0));
        assert_eq!(l.viewport(t, 1200.0, 800.0), (400.0, 800.0));
        // a 0-high (or negative: a layout squeezed out) area
        assert_eq!(l.viewport(t, 1200.0, 0.0), (900.0, 0.0));
        assert_eq!(l.viewport(t, 1200.0, -5.0), (900.0, 0.0));
        assert_eq!(l.viewport(t, 0.0, 0.0), (0.0, 0.0));
    }

    fn found(kind: lucidra_core::folders::Standard, path: &str) -> lucidra_core::folders::Found {
        lucidra_core::folders::Found {
            kind,
            path: PathBuf::from(path),
            shown: path.into(),
            ticked: true,
        }
    }

    /// Break B9 / B7: a found folder that holds a library folder is not offered either (adding
    /// it is refused as nested), and one outside home starts unticked.
    #[test]
    fn breaker_b9_a_folder_holding_a_library_folder_is_not_offered_and_outside_home_is_unticked() {
        use lucidra_core::folders::Standard;
        let mut l = Library::default();
        let mut set = settings::Library::default();
        l.show(catalog(10));
        let root = l.catalog.as_ref().unwrap().roots[0].path.clone();
        let parent = root.parent().unwrap().to_path_buf();
        let mut away = found(Standard::Videos, "/mnt/disk/Videos");
        away.ticked = false;
        let _ = l.update(
            Msg::In(Inbox::Found(vec![
                found(Standard::Pictures, &parent.to_string_lossy()),
                away,
                found(Standard::Music, "/home/a/Music"),
            ])),
            &mut set,
        );
        assert_eq!(
            l.offered(None),
            [
                PathBuf::from("/mnt/disk/Videos"),
                PathBuf::from("/home/a/Music")
            ]
        );
        let _ = l.update(Msg::AddFound(None), &mut set);
        assert_eq!(
            *l.sent.borrow(),
            [Cmd::AddRoot("/home/a/Music".into())],
            "the folder outside home was never ticked"
        );
    }

    #[test]
    fn ac_mf_2_found_folders_are_offered_never_added_until_the_user_adds_the_ticked_ones() {
        use lucidra_core::folders::Standard;
        let mut l = Library::default();
        let mut set = settings::Library::default();
        l.show(catalog(10));
        let _ = l.update(
            Msg::In(Inbox::Found(vec![
                found(Standard::Pictures, "/pics/inside"),
                found(Standard::Videos, "/home/a/Videos"),
                found(Standard::Music, "/home/a/Music"),
            ])),
            &mut set,
        );
        // nothing sent on its own (no scan before the user's click)
        assert!(l.sent.borrow().is_empty());
        // a folder inside a library folder is indexed already: not offered
        assert_eq!(
            l.offered(None),
            [
                PathBuf::from("/home/a/Videos"),
                PathBuf::from("/home/a/Music")
            ]
        );
        assert_eq!(
            l.offered(Some(Standard::Music)),
            [PathBuf::from("/home/a/Music")]
        );
        // unticked: left out of "Add these folders"
        let _ = l.update(Msg::FoundToggle("/home/a/Music".into()), &mut set);
        let _ = l.update(Msg::AddFound(None), &mut set);
        assert_eq!(
            *l.sent.borrow(),
            [Cmd::AddRoot("/home/a/Videos".into())],
            "only the ticked one"
        );
        // the added one is offered no more; ticking again adds the rest
        assert_eq!(l.offered(None), [PathBuf::from("/home/a/Music")]);
        let _ = l.update(Msg::FoundToggle("/home/a/Music".into()), &mut set);
        let _ = l.update(Msg::AddFound(Some(Standard::Music)), &mut set);
        assert_eq!(l.sent.borrow().len(), 2);
        assert!(l.offered(None).is_empty());
    }

    #[test]
    fn ac_vm_1_the_videos_page_lists_the_library_videos_newest_first_by_day() {
        let mut l = Library::default();
        l.show(catalog(100));
        assert_eq!(l.videos.order.len(), 10);
        let cat = l.catalog.clone().unwrap();
        assert!(
            l.videos
                .order
                .iter()
                .all(|&i| cat.items[i as usize].kind == Kind::Video)
        );
        assert!(
            l.videos
                .order
                .windows(2)
                .all(|w| cat.items[w[0] as usize].date >= cat.items[w[1] as usize].date)
        );
        let total: u32 = l.videos.sections.iter().map(|s| s.len).sum();
        assert_eq!(total, 10);
        assert_eq!(l.items_of(Which::Videos), &l.videos.order[..]);
        // the Timeline's chips do not change it
        let mut set = settings::Library::default();
        let _ = l.update(Msg::Filter(Filter::Photos), &mut set);
        assert_eq!(l.videos.order.len(), 10);
        let grid = l.layout(Which::Videos, 1200.0, GridLayout::Justified);
        assert_eq!(grid.widths.len(), 10);
    }

    #[test]
    fn ac_vm_5_a_song_plays_from_itself_on_in_list_order_found_again_after_a_reload() {
        let mut cat = catalog(4);
        for i in 0..4 {
            cat.items[i].kind = Kind::Audio;
            cat.songs.push(lucidra_library::catalog::Song {
                item: i as u32,
                title: Some(format!("Song {i}").into()),
                ..Default::default()
            });
        }
        let id2 = cat.items[2].id;
        let mut l = Library::default();
        l.show(cat);
        let mut set = settings::Library::default();
        let (_, fx) = l.update(Msg::PlaySong(2, id2), &mut set);
        assert_eq!(
            fx.open,
            Some(Open::Music(vec![
                PathBuf::from("/pics/IMG_00002.jpg"),
                PathBuf::from("/pics/IMG_00003.jpg")
            ]))
        );
        // the list moved under the click (a reload): the song is found by its id
        let (_, fx) = l.update(Msg::PlaySong(0, id2), &mut set);
        assert!(matches!(fx.open, Some(Open::Music(ref p)) if p.len() == 2));
    }

    use std::time::Duration;

    fn one_px() -> Option<Arc<Rgba>> {
        Some(Arc::new(Rgba {
            width: 4,
            height: 4,
            pixels: vec![200; 4 * 4 * 4],
        }))
    }

    /// AC-MR-6: a thumbnail that arrives (made just now: written to the cache, or an EXIF
    /// preview) fades in over `THUMB_IN` (120 ms, `Soft`, opacity only); one read back from the
    /// disk cache, a final one after its preview, and a tile scrolled back to appear at once; the
    /// clock is wanted only while one fades; reduced motion and the CPU renderer: at once.
    #[test]
    fn ac_mr_6_new_thumbnails_fade_in_cached_ones_do_not() {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::glass::assume_hardware();
        lucidra_kit::motion::set_reduced(false);
        let mut l = Library::default();
        l.show(catalog(10));
        let cat = l.catalog.clone().unwrap();
        let id = |i: usize| cat.items[i].id;
        assert!(!l.fading() && l.thumb_alpha(&id(0)) == 1.0);
        // made now (wrote > 0): fades; read from the cache (wrote 0): not
        l.thumb(id(0), one_px(), true, 900, u64::MAX);
        l.thumb(id(1), one_px(), true, 0, u64::MAX);
        assert!(l.fading());
        assert!(l.thumb_alpha(&id(0)) < 0.05, "starts clear");
        assert_eq!(l.thumb_alpha(&id(1)), 1.0, "already cached: at once");
        let t0 = Instant::now();
        l.tick(t0 + Duration::from_millis(60));
        let mid = l.thumb_alpha(&id(0));
        assert!(mid > 0.2 && mid < 1.0, "{mid}");
        l.tick(t0 + Duration::from_millis(170));
        assert!(
            !l.fading() && l.thumb_alpha(&id(0)) == 1.0,
            "settled: the clock stops"
        );
        // scrolling back to a tile already in memory: no fade (it is not new)
        l.thumb(id(0), one_px(), true, 900, u64::MAX);
        assert!(!l.fading());
        // a preview fades in, its final picture then replaces it without starting over
        l.thumb(id(2), one_px(), false, 0, u64::MAX);
        assert!(l.fading());
        l.thumb(id(2), one_px(), true, 900, u64::MAX);
        assert_eq!(l.fresh.len(), 1);
        // no picture (a video without a frame): nothing to fade
        l.tick(Instant::now() + Duration::from_secs(1));
        l.thumb(id(3), None, true, 0, u64::MAX);
        assert!(!l.fading());
        // reduced motion, then the CPU renderer: at once
        lucidra_kit::motion::set_reduced(true);
        l.thumb(id(4), one_px(), true, 900, u64::MAX);
        assert!(!l.fading());
        lucidra_kit::motion::set_reduced(false);
        lucidra_kit::fade::set_cpu(true);
        l.thumb(id(5), one_px(), true, 900, u64::MAX);
        assert!(!l.fading());
    }
}
