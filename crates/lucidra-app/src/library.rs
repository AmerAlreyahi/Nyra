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
use lucidra_core::sorting::{Sort, SortKey, SortPage};
use lucidra_library::ident::Id;
use lucidra_library::{Catalog, Cmd, Event, Kind, Progress, Refusal, RootState, thumbs};
use lucidra_media::image::{Pool, Rgba, Ticket, thumb};

pub mod categories;
pub mod category;
pub mod favorites;
pub mod films;
pub mod films_page;
pub mod music_layout;
pub mod music_page;
pub mod search;
pub mod songs;
pub mod sort;

pub use music_page::{Detail, Music};

use crate::grid::{Grid, Metrics, Section};
use crate::origin::{Origin, Shelf};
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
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
    /// The Search page's results (their order).
    Search,
    /// A year card's cover: a click zooms to that year's months, it opens nothing.
    Cover,
    /// The Favorites page's items (their order).
    Favorites,
    /// A smart category page's items (their order).
    Category,
}

/// A grid the view and the thumbnail requests share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Which {
    Timeline,
    Folder(u32),
    /// The Videos page: the library's videos, newest first, by day.
    Videos,
    /// The Search page: the matches of the query, newest first, by day.
    Search,
    /// The Favorites page: the favourite photos and videos, newest first, by day.
    Favorites,
    /// A smart category page: the matching items, newest first, by day.
    Category,
}

/// Items in an order with its sections (the Timeline's, the Videos page's): a day each, or what
/// the page is sorted by.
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
    /// What the headings say where the days do not (a sort by size, by name…: `library::sort`);
    /// empty: the days.
    pub heads: Vec<sort::Head>,
}

impl Ordered {
    /// The catalog's Timeline items from `origin` that `keep`, in order, sectioned by day.
    pub fn of(
        cat: &Catalog,
        origin: Origin,
        keep: impl Fn(&lucidra_library::Item) -> bool,
    ) -> Ordered {
        let from = origin.keep(cat);
        let items = cat.timeline.iter().copied();
        let kept = items.filter(|&i| keep(&cat.items[i as usize]) && from.has(cat, i));
        Ordered::sectioned(cat, kept)
    }

    /// `items` (newest first), sectioned by day.
    pub fn sectioned(cat: &Catalog, items: impl IntoIterator<Item = u32>) -> Ordered {
        Ordered::by_days(items.into_iter().map(|i| (i, cat.items[i as usize].date)))
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// From the library's threads (events, thumbnails, the cache's size).
    In(Inbox),
    /// The catalog with a trashed file gone or a renamed one under its new name (`files.rs`), made
    /// from the catalog of this generation: dropped when a newer one came meanwhile.
    Patched(u64, Option<Arc<Catalog>>),
    /// A frame of the thumbnails' fade clock (only while one fades in).
    Frame(Instant),
    /// The Timeline / folder grid scrolled or was laid out: offset, viewport height and width.
    Scrolled(Which, f32, f32, f32),
    Filter(Filter),
    /// A page's sort (docs/specs/sorting.md).
    Sort(SortPage, Sort),
    /// Where what these pages show comes from (docs/specs/source-filter.md).
    Origin(Shelf, Origin),
    /// The Films page.
    Films(films_page::FilmMsg),
    CategoryFilter(Filter),
    /// The People page's grid scrolled: offset and viewport height.
    PeopleScrolled(f32, f32),
    /// A People action (docs/specs/people.md AC-PEOPLE-6..9).
    People(people::PeopleMsg),
    Layout(GridLayout),
    /// Open the item: an index into the catalog's items and its asset id (a catalog that came
    /// between the click's view and this message renumbered the items: the id finds it again).
    Open(u32, Id, From),
    /// The year rail: scroll the Timeline to `y`.
    Jump(f32),
    /// The year rail dragged to this offset: the grid follows the pointer, no glide.
    Scrub(f32),
    /// Settings / empty state / tree: the system's folder dialog; what it picked.
    PickFolder,
    Picked(Option<PathBuf>),
    Add(PathBuf),
    Remove(i64),
    Rescan(i64),
    SkipHidden(bool),
    SetXmp(bool),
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
    /// The Music page (docs/specs/music-views.md).
    MusicPage(Music),
    /// The Music page's song list scrolled: offset and viewport height.
    SongsScrolled(f32, f32),
    /// A song of All songs was clicked: its index in `Catalog::songs` and its asset id (found
    /// again after a reload).
    PlaySong(u32, Id),
    /// The Music page's filter (docs/specs/music-filters.md).
    Music(crate::music_filter::Msg),
    /// ♥ on or off for an item (by its asset id): shown at once, written on the db thread
    /// (AC-FAV-1, AC-FAV-4).
    Favorite(Id, bool),
    /// A server's answer to a heart: these items, marked or not, and whether it did it.
    Hearted(Vec<Id>, bool, bool),
    /// Settings › Library › Smart categories (the app routes it: it needs the settings).
    Smart(crate::smart::Msg),
}

/// What the library threads send (one channel for all of it).
#[derive(Debug, Clone)]
pub enum Inbox {
    Event(Event),
    /// A thumbnail: the item's id, the picture (none: a placeholder tile), whether it is the
    /// final one (an EXIF preview comes first), and the bytes it wrote to the disk cache.
    Thumb(Id, Option<Arc<Rgba>>, bool, u64),
    /// A thumbnail of a tier above the base (`thumb::TIERS`, AC-TT-2), always final: the item's
    /// id, the tier asked, the picture (none: the file has nothing that sharp, keep what shows)
    /// and the bytes it wrote to the disk cache.
    Sharp(Id, u32, Option<Arc<Rgba>>, u64),
    /// A song row's cover (small square; none: no cover) and the bytes its thumbnail wrote to the
    /// disk cache.
    Row(Id, Option<Arc<Rgba>>, u64),
    /// The Music page's groups, made for the catalog of this generation.
    Music(u64, Arc<lucidra_library::albums::MusicIndex>),
    /// The disk cache's size after a trim or a clear.
    CacheUsed(u64),
    /// The user's standard media folders that exist and hold something (`lucidra_core::folders`).
    Found(Vec<lucidra_core::folders::Found>),
    /// The categories' counts and new cover pictures, read off the UI thread (`None`: the read
    /// failed, what shows stays).
    Categories(Option<Arc<categories::CategoriesRead>>),
    /// The People page's list (the request it answers), read off the UI thread.
    People(u64, Arc<lucidra_library::people::view::PeopleList>),
    /// A person's page (the request, the person; none: gone or merged away).
    Person(
        u64,
        i64,
        Option<Arc<lucidra_library::people::view::PersonPage>>,
    ),
    /// The tagging run's progress or end (`lucidra_library::tagging`).
    Tag(lucidra_library::tagging::driver::Event),
    /// The model download's progress or end.
    Download(crate::smart::Dl),
}

/// What the app does for the library (it owns the Viewer, the Player and the settings).
#[derive(Debug, Default)]
pub struct Effects {
    pub save: bool,
    pub open: Option<Open>,
    /// The grid's thumbnail of the photo `open` asks for, if it has one in memory: the Viewer
    /// shows it at once while the photo decodes (AC-FO-1).
    pub cover: Option<Cover>,
    /// A server did not take a favourite.
    pub heart_failed: bool,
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
        /// The tier this picture answers (`thumb::TIERS`; 0 for an embedded preview): a tile that
        /// shows larger asks for the next one up (AC-TT-1).
        tier: u32,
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

/// What the photo and film pages are cut down to, and their order: the Timeline's chips, where it
/// comes from, and how each page is sorted.
pub type Cut = (Filter, Origin, Sorts);

/// The sorts of the pages that have one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Sorts {
    pub timeline: Sort,
    pub videos: Sort,
    pub folders: Sort,
}

/// What a cached cut of a grid's sections was made for: grid, catalog generation, filter, cut.
type GroupKey = (Which, u64, Cut, Grouping);

/// The groups the Music page shows under the filter, and what they were made from.
type VisibleCache = Option<((u64, usize), Rc<music_page::Visible>)>;

/// The Songs view's filtered and sorted song numbers, and what they were made from.
type RowsCache = Option<(
    (u64, usize, Option<lucidra_core::music_view::SongCol>),
    Rc<[u32]>,
)>;

/// The asset at a path (and whether it is a favourite) in a catalog generation.
type FavoriteMemo = (u64, PathBuf, Option<(Id, bool)>);

/// The cached layout of one grid.
struct Cached {
    key: (Which, u64, Cut, Shape, u32, u32),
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
    /// The sidebar's counts, formatted once per catalog: Timeline, Folders, Music, Videos,
    /// Favorites, Films.
    pub counts: [String; 6],
    /// The catalog failed to open (its words), or was replaced (the notice shows once).
    pub notice: Option<String>,
    pub states: HashMap<i64, RootState>,
    pub progress: Option<Progress>,
    /// Photos with active rule/model tags (shown in the XMP confirm card, AC-TAG-13).
    pub tagged_photos: u32,
    pub refusal: Option<Refusal>,
    /// Nyra's Trash record: its size, the rows last listed (generation, rows) and how many times
    /// the library went idle (the Trash sweep's trigger; `trash.rs`).
    pub trash_summary: lucidra_library::trash::Summary,
    pub trash_rows: Option<(u64, Arc<[lucidra_library::trash::Row]>)>,
    pub idles: u64,
    pub filter: Filter,
    /// Where what the Timeline, Videos and Favorites show comes from (Music's is in its filter).
    origin: Origin,
    /// The Timeline's order (items of the filter, newest first) and its day sections.
    pub order: Vec<u32>,
    pub sections: Vec<Section>,
    /// Each section's day (days since 1970-01-01).
    pub days: Vec<i64>,
    /// The first section of each year, newest first (the year rail).
    pub years: Vec<(i64, u32)>,
    /// What the headings say where the days do not ([`Ordered::heads`]).
    pub heads: Vec<sort::Head>,
    /// How the Timeline, the Videos page and the folders are sorted (docs/specs/sorting.md).
    sorts: Sorts,
    /// The chosen folder and its items, sorted (`None`: newest first, as the catalog has them).
    sorted_folder: Option<(u32, Vec<u32>)>,
    /// Today (days since 1970-01-01, UTC; set by `update`, never read from a clock in `view`).
    pub today: i64,
    /// Scroll offset, viewport height and width per grid.
    pub scroll: HashMap<Which, (f32, f32, f32)>,
    /// The Videos page's order and day sections.
    pub videos: Ordered,
    /// The Films page (docs/specs/films.md).
    pub films: films_page::FilmsView,
    /// How many links the Videos page has at its top, and whether all of them show (`view::opened`).
    pub links: usize,
    /// How many discs the page has above them (`view::drive`).
    pub discs: usize,
    /// How many audio CDs the Music page has above its songs.
    pub cds: usize,
    pub all_links: bool,
    /// The Favorites page's: the favourite photos and videos, newest first, by day.
    pub favorites: Ordered,
    /// The open smart category page's state.
    pub category: category::CategoryView,
    /// The People page and the open person's header.
    pub people: people::PeopleView,
    /// The Categories page's tiles and the sidebar's count of them.
    pub categories: categories::CategoriesView,
    /// Smart categories: the status row's state and the tagging controller.
    pub smart: crate::smart::Smart,
    /// The Search page's query and results.
    pub hits: search::Hits,
    /// The standard media folders found on this computer (offered, never added on their own),
    /// those the user unticked, and whether they were looked for.
    pub found: Vec<lucidra_core::folders::Found>,
    pub unticked: HashSet<PathBuf>,
    /// Folders the welcome guide's user unticked: never offered again (`onboarding.declined`).
    pub declined: Vec<PathBuf>,
    found_asked: bool,
    /// The Music page's groups (albums, artists, sort orders; `None` while there is no song), the
    /// album or artist open, the song list's scroll and the Covers and Artists pages' (offset,
    /// viewport height).
    pub index: Option<Arc<lucidra_library::albums::MusicIndex>>,
    pub detail: Option<Detail>,
    pub songs_scroll: (f32, f32),
    pub covers_scroll: (f32, f32),
    pub detail_scroll: (f32, f32),
    /// What the Music page shows under the filter, made when the filter or the groups change.
    visible_cache: RefCell<VisibleCache>,
    rows_cache: RefCell<RowsCache>,
    /// The Music page's filter: chips, typed tokens and the last answer (AC-MF-3: not saved).
    pub music: crate::music_filter::State,
    /// A new catalog came: the filter asks again (at the end of `update`).
    music_stale: bool,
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
    /// The requests out: the ticket and the tier asked (one request per file: a sharper one
    /// replaces a smaller one, AC-TT-3).
    pending: HashMap<Id, (Ticket, u32)>,
    /// The window's device pixels per UI px (set by the app; a tile's tier follows it, AC-TT-1).
    pub scale: f32,
    /// Files whose thumbnail could not be made (a film mpv cannot play, a damaged photo): not asked
    /// again this session even after the LRU dropped their `Thumb::None`.
    failed: HashSet<Id>,
    /// The song rows' own requests (AC-SC-1): a row's small cover is a different picture from the
    /// grid's thumbnail of the same file, asked and kept apart from it.
    row_pending: HashMap<Id, (Ticket, u32)>,
    /// The song rows' covers (`songs::ROW_PX` px squares, by the song's id): derived from the
    /// 320 px thumbnail, never stored as it, so a grid tile of the same song keeps its own.
    pub rows: Thumbs,
    pool: Option<Pool>,
    cache: Option<PathBuf>,
    /// The catalog's folder (the Storage card sizes the database in it; the People pages read it).
    pub data: Option<PathBuf>,
    pub cache_used: Option<u64>,
    written: u64,
    to_app: Option<mpsc::UnboundedSender<Inbox>>,
    channel: u64,
    layouts: RefCell<Vec<Cached>>,
    /// The Viewer's heart: the asset at a path in a catalog generation (`favorite_at`).
    favorite_memo: RefCell<Option<FavoriteMemo>>,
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
            tagged_photos: 0,
            refusal: None,
            trash_summary: Default::default(),
            trash_rows: None,
            idles: 0,
            filter: Filter::All,
            origin: Origin::All,
            order: Vec::new(),
            sections: Vec::new(),
            days: Vec::new(),
            years: Vec::new(),
            heads: Vec::new(),
            sorts: Sorts::default(),
            sorted_folder: None,
            today: today(),
            scroll: HashMap::new(),
            videos: Ordered::default(),
            films: Default::default(),
            links: 0,
            discs: 0,
            cds: 0,
            all_links: false,
            favorites: Ordered::default(),
            categories: Default::default(),
            category: category::CategoryView::default(),
            people: people::PeopleView::default(),
            smart: Default::default(),
            hits: search::Hits::default(),
            found: Vec::new(),
            unticked: HashSet::new(),
            declined: Vec::new(),
            found_asked: false,
            index: None,
            detail: None,
            songs_scroll: (0.0, 0.0),
            covers_scroll: (0.0, 0.0),
            detail_scroll: (0.0, 0.0),
            visible_cache: RefCell::new(None),
            rows_cache: RefCell::new(None),
            music: Default::default(),
            music_stale: false,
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
            scale: 1.0,
            failed: HashSet::new(),
            row_pending: HashMap::new(),
            rows: Thumbs::new(THUMB_BUDGET),
            pool: None,
            cache: None,
            data: None,
            cache_used: None,
            written: 0,
            to_app: None,
            channel: 0,
            layouts: RefCell::new(Vec::new()),
            favorite_memo: RefCell::new(None),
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

/// The Timeline's scroll area (the rail scrolls it).
pub const TIMELINE_ID: &str = "library-timeline";
/// The Videos page's scroll area (its rail scrolls it).
pub const VIDEOS_ID: &str = "library-videos";
/// The Favorites page's scroll area (its rail scrolls it).
pub const FAVORITES_ID: &str = "library-favorites";
/// The Category page's scroll area (its rail scrolls it).
pub const CATEGORY_ID: &str = "library-category";
/// The Search page's scroll area (its rail scrolls it).
pub const RESULTS_ID: &str = "library-results";
/// The Music page's song list.
pub const SONGS_ID: &str = "library-songs";
/// The grid of the folder on show.
pub const FOLDER_ID: &str = "library-folder";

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

// One part of the library per file (ADR 0019); the children see this file's items and imports.
mod ask;
mod catalog;
mod dirs;
mod files;
#[cfg(test)]
pub(crate) use files::patched_for_tests;
mod music;
pub mod people;
mod scrolling;
mod tasks;
mod thumb_cache;
#[cfg(test)]
mod tiers_tests;
mod update;

pub use self::dirs::dir_of_file;
use self::dirs::*;
use self::tasks::*;
pub use self::tasks::{overlaps, pick_folder_with};

#[cfg(test)]
#[path = "library_tests.rs"]
pub(crate) mod tests;
