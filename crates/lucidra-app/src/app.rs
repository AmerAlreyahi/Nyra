// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window's state, messages and `update` (Elm architecture, PLAN.md §4.4).
//!
//! `view` (in `view/`) is a pure function of [`State`]: the goldens draw it headlessly. Nothing
//! here touches the disk on the UI thread except the one settings read before the first frame;
//! saves go to `settings::Saver`'s thread.
use std::time::{Duration, Instant};

use iced::event::{self, Event};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::Id;
use iced::{Point, Size, Subscription, Task, mouse, window};
use lucidra_core::placement::{self, Monitor};
use lucidra_core::settings::{self, Found, GlassStyle, Saver, Settings, ThemeMode};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::themes::{self, Theme};

use crate::context::{self, Action, Choice, Field, Place};
use crate::current::{self, Current, Item};
use crate::i18n::{self, Lang};
use crate::library::{self, Library, Which};
use crate::os_media;
use crate::player::{self, Key as PlayerKey, Player};
use crate::route::{History, Route};
use crate::settings_search::{self, Entry, Find, Spot};
use crate::video::{self, Video};
use crate::viewer::{self, Viewer};

/// The search field's focus id (Ctrl+K).
pub const SEARCH_ID: &str = "search";
/// The Settings dialog's search field (Ctrl+, while the dialog is open) and its page's scroll area.
pub const SETTINGS_SEARCH_ID: &str = "settings-search";
pub const SETTINGS_PAGE_ID: &str = "settings-page";

/// A sidebar group (its open / closed state is remembered by `id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    YourMedia,
    Collections,
    Smart,
    Tidy,
}

impl Group {
    pub const ALL: [Group; 4] = [
        Group::YourMedia,
        Group::Collections,
        Group::Smart,
        Group::Tidy,
    ];

    pub fn index(self) -> usize {
        Group::ALL.iter().position(|g| *g == self).unwrap_or(0)
    }

    pub fn id(self) -> &'static str {
        match self {
            Group::YourMedia => "your-media",
            Group::Collections => "collections",
            Group::Smart => "smart",
            Group::Tidy => "tidy",
        }
    }
}

/// A page of the Settings dialog, in its inner nav's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsPage {
    General,
    Appearance,
    Library,
    Sources,
    Viewer,
    Player,
    Shortcuts,
    Network,
    About,
}

impl SettingsPage {
    pub const ALL: [SettingsPage; 9] = [
        SettingsPage::General,
        SettingsPage::Appearance,
        SettingsPage::Library,
        SettingsPage::Sources,
        SettingsPage::Viewer,
        SettingsPage::Player,
        SettingsPage::Shortcuts,
        SettingsPage::Network,
        SettingsPage::About,
    ];
}

/// What floats over the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    None,
    Settings(SettingsPage),
    Shortcuts,
    /// The search window over the blurred page (docs/specs/search-a2.md): the title bar's field
    /// stays on top and is where the query is typed.
    Search,
    /// "Clear cache…" (the Storage card) asks first; the thumbnails are made again as you browse.
    ClearCache,
    /// "Remove folder from library…" asks first (the root's id; its files stay on disk), and
    /// the Settings page it was asked from (Settings › Library's Remove: the dialog comes back
    /// when it closes; owner 2026-12-12).
    RemoveFolder(i64, Option<SettingsPage>),
    /// The welcome guide (`onboarding`, state in `State::guide`).
    Welcome,
    /// What's new (state in `State::news`).
    WhatsNew,
    /// "Write tags to sidecar files?" confirm card (AC-TAG-13).
    ConfirmXmp(Option<SettingsPage>),
    /// "Empty Trash…" asks first (Nyra's Trash page).
    EmptyTrash,
    /// "Open a link" (its field in `State::link`).
    OpenLink,
    /// "Find song names online?" for the audio CD whose page shows.
    FindNames,
}

#[derive(Debug, Clone)]
pub enum Message {
    Go(Route),
    /// The idle warm-up of the glass pipeline (AC-FO-2).
    Warm(crate::warm::Step),
    /// The automatic updater (ADR 0026).
    Updates(crate::updates::Msg),
    Back,
    Forward,
    /// The mouse's Back / Forward button (`true`: Back): in the Viewer the previous / next photo
    /// (AC-UXF-3), else the history.
    MouseNav(bool),
    /// Settings › Viewer › Loop at folder ends.
    ViewerLoop(bool),
    /// Settings › General › Start page: `true` = the page that was open last.
    StartLast(bool),
    /// Settings › General › Ask before moving to Trash.
    /// Settings › Network & privacy › Resume positions › Clear.
    ClearResume,
    /// Settings › About: the licence text shown or hidden.
    /// Settings › About: a link opened in the browser (a click: the only network action there).
    OpenLink(&'static str),
    /// Settings › Viewer › Slideshow interval (seconds), shuffle, transition.
    ViewerSlideshowInterval(u8),
    ViewerSlideshowShuffle(bool),
    ViewerSlideshowTransition(lucidra_core::settings::SlideshowTransition),
    /// Alt + ← (`true`) or Alt + → as seen: back / forward, mirrored in RTL.
    ArrowKey(bool),
    /// Timeline zoom (`zoom`): the shortcuts, Ctrl + wheel or pinch, a month or a year clicked.
    Zoom(crate::zoom::Msg),
    /// Ctrl+1 / 2 / 3: the Music page's view (only while that page is open).
    MusicView(lucidra_core::music_view::MusicView),
    /// The keys held, from every window event (the one copy the kit's hooks read: `wrap::held`).
    Held(keyboard::Modifiers),
    ToggleSidebar,
    ToggleGroup(Group),
    OpenSettings,
    SettingsPage(SettingsPage),
    /// Settings at a row (the Categories page's link).
    SettingsAt(SettingsPage, crate::settings_search::Spot),
    ToggleShortcuts,
    CloseModal,
    /// Esc that no widget took.
    Escape,
    /// Esc a widget took (a text field lets go of the focus): the Settings search still clears.
    EscapeCaptured,
    /// The Settings search: typed, ↑ (-1) / ↓ (+1), Enter, a hit clicked.
    SettingsSearch(String),
    SearchMove(i32),
    SettingsSearchGo,
    SettingsSearchPick(usize),
    /// The old frame asked for by a change of look (its ask, the picture, when it arrived).
    LookShot(u64, crate::look_fade::Shot, Instant),
    /// The slow beat while an opened setting is marked (only then).
    MarkTick(Instant),
    FocusSearch,
    /// A press on the title bar's field: the search window opens (the field keeps the press).
    OpenSearch,
    Search(String),
    /// Enter in the field: the lit row, else keep the search and show its results.
    SearchSubmit,
    /// A quick filter, a recent search or an action of the search window.
    SearchPick(crate::search_window::Pick),
    /// The ✕ of a recent search, and "Clear" over them.
    SearchForget(usize),
    SearchForgetAll,
    /// The search window's "Shuffle all music".
    ShuffleAllMusic,
    Mode(ThemeMode),
    LightTheme(&'static str),
    DarkTheme(&'static str),
    Language(Lang),
    ReduceMotion(bool),
    /// The OS's light / dark preference (at start and when it changes).
    OsTheme(iced::theme::Mode),
    /// The OS battery saver turned on or off (`saver::os_events`).
    OsSaver(bool),
    /// The title bar (a press on its free space, a window button) or a resize edge.
    Chrome(Chrome),
    /// The window opened (its id: the title bar's drag, resize and buttons act on it).
    Opened(window::Id),
    /// Windows: the pointer came to (`true`) or left the maximise button, which is a non-client
    /// part to the OS for its snap-layout flyout (`lucidra_platform::snap`).
    SnapHot(bool),
    WindowMoved(Point),
    /// "Set as wallpaper" picked on these screens, with the window's position (`window::position`).
    Wallpaper(lucidra_platform::wallpaper::Scope, Option<Point>),
    WindowResized(window::Id, Size),
    Maximized(Size, bool),
    CloseRequested(window::Id),
    /// What had the keyboard focus when a dialog opened (it gets it back on close).
    FocusedBefore(Id),
    /// A frame was drawn (`--measure-startup` only).
    Frame,
    /// A frame of the one shared clock (only while any animation moves).
    Tick(Instant),
    /// The window's whole scale factor (`window::scale_factor`: the OS's times the interface
    /// size's), at start: the OS's is worked out from it.
    Scale(f32),
    /// The OS's scale factor changed (`Rescaled`: the window moved to another monitor, or the
    /// user changed it).
    Rescaled(f32),
    /// The monitor's size as iced reports it (`window::monitor_size`): Auto follows it.
    MonitorSize(Option<Size>),
    /// Settings › Appearance › Interface size.
    InterfaceSize(lucidra_core::scale::InterfaceSize),
    /// Settings › Appearance › Reduce transparency.
    ReduceTransparency(bool),
    Glass(GlassStyle),
    /// The window got (`true`) or lost the focus.
    Focus(bool),
    /// Whether the window is minimised (asked when it loses the focus).
    Minimised(bool),
    /// The audio player (`player.rs`).
    Player(player::Msg),
    /// A player key (acts only with no dialog open and something queued).
    PlayerKey(PlayerKey),
    /// The image viewer (`viewer.rs`).
    Viewer(viewer::Msg),
    /// The video Player (`video.rs`).
    Video(video::Msg),
    /// The library (`library.rs`): its events, its pages and Settings › Library.
    Library(library::Msg),
    /// The pill, the Activity card, notices and toasts (`activity/`, spec ACT).
    Activity(crate::activity::Msg),
    /// The Storage card (`storage/`).
    Storage(crate::storage::Msg),
    /// The Clear cache confirm said Clear cache.
    ClearCacheConfirmed,
    /// The current media's floating player, expanded views, panel and toast (`current.rs`).
    Current(current::Msg),
    /// Settings › Player › Hardware decoding (AC-VIDEO-12).
    Hwdec(bool),
    /// Settings › Player › Media keys and system controls (AC-MK-4).
    MediaKeys(bool),
    /// Settings v0.2's General, Player and Viewer choices (`prefs/`).
    Prefs(crate::prefs::Msg),
    /// The one update switch: General › Updates and Network & privacy both send it (AC-SET2-4).
    UpdateCheck(bool),
    /// The tray icon or its menu (AC-BG-4, AC-BG-5).
    Tray(lucidra_platform::tray::Event),
    /// OS media keys and now-playing panel (`os_media.rs`, AC-MK-1..5).
    OsMedia(os_media::Msg),
    /// Windows `HWND` for SMTC registration once the main window opens.
    OsMediaHwnd(isize),
    /// Settings › Player's sound sample and outputs (`sample.rs`).
    Sample(crate::sample::Msg),
    /// The Open button of the Videos and Music pages: where it is, then its menu.
    OpenMenu,
    OpenMenuAt(Option<iced::Rectangle>),
    /// The "where it comes from" button of a page (docs/specs/source-filter.md): where it is, then its list.
    OriginMenu(crate::origin::Shelf),
    OriginMenuAt(crate::origin::Shelf, Option<iced::Rectangle>),
    /// A page's sort button (docs/specs/sorting.md): where it is, then its menu.
    SortMenu(lucidra_core::sorting::SortPage),
    SortMenuAt(lucidra_core::sorting::SortPage, Option<iced::Rectangle>),
    /// A link and playlist files (`app/links.rs`).
    Link(links::LinkMsg),
    /// The discs in the drives (`app/drive.rs`).
    Drive(drive::DriveMsg),
    /// The audio CDs in them (`app/cd.rs`).
    Cd(cd::CdMsg),
    /// The user's own servers (docs/specs/immich.md).
    Servers(crate::servers::Msg),
    /// Ctrl+O and the Viewer's "Open file…": the system dialog for images and music.
    Open,
    /// What the dialog picked (images to the Viewer, music to the player).
    Picked(Vec<std::path::PathBuf>),
    /// A file dropped on the window (images to the Viewer, the rest to the player as before).
    Dropped(std::path::PathBuf),
    /// Files are (not any more) held over the window: its drop target shows (`Appear`).
    DropOver(Option<lucidra_platform::dropped::Held>),
    /// The right-click menus (`context.rs`).
    Ctx(context::Msg),
    /// A press on a library tile, from every grid: the one place it is decided whether it opens,
    /// starts a selection, toggles or extends one (`select`).
    Tile(u32, crate::select::Key, library::From),
    /// The selection (`select.rs`): its bars, keys, rectangle and the delete card.
    Select(crate::select::Msg),
    /// The Undo toast of Move to Trash (`undo.rs`).
    Undo(crate::undo::Msg),
    /// Nyra's Trash page (`trash.rs`).
    Trash(crate::trash::Msg),
    /// The confirm of "Remove folder from library…" said Remove.
    RemoveFolderConfirmed(i64),
    /// Settings › Library's Remove on a root: it asks first, as the menu row does (owner
    /// 2026-12-12).
    AskRemoveFolder(i64),
    /// Settings › Library › Smart categories › Write tags to XMP sidecars (AC-TAG-13).
    ToggleXmp(bool),
    /// Confirm card accepted: enable XMP sidecars and run a pass.
    ConfirmXmp,
    /// Ctrl+C (⌘C) with no text field focused: the Viewer's picture to the clipboard.
    // ponytail: a focused library tile's Ctrl+C (its file) needs the kit's focused-area key
    // (as Shift+F10 has); its menu row copies meanwhile.
    CopyKey,
    /// A row of the Music page's Recently played was clicked: that song plays (one media at a
    /// time: a film closes, its place saved; owner 2026-12-12).
    PlayRecent(usize),
    /// Another launch handed its paths over (ADR 0015): the window comes to the front and
    /// opens them as the command line would have.
    Forwarded(Vec<lucidra_platform::instance::Item>),
    /// The welcome guide, What's new and the tour (`onboarding`).
    Guide(crate::onboarding::Msg),
    /// Settings › General › Show the welcome guide again (AC-ONBOARD-8): the guide opens at step 1
    /// with the current settings; Settings closes.
    ShowWelcome,
    /// What's new opens: after an update from `Some(version)` ("Updated", the arrow), or from
    /// Settings › About and the Activity card with `None` ("Nyra 0.1.0").
    ShowWhatsNew(Option<String>),
}

/// Start-up options from the command line.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Print `PERF first_frame_ms=…` at the first frame and exit.
    pub measure_startup: Option<Instant>,
    /// Neither read nor write the settings file (smoke tests, `--measure-startup`).
    pub no_settings: bool,
    /// The files and folders from the command line (`lucidra <path>…`, the OS's "Open with"),
    /// absolute, a folder known before the window exists (one `stat` each in `main`, never on
    /// the UI thread). They open exactly as a forwarded launch's do ([`State::forwarded`],
    /// AC-SI-9): a folder in the Viewer, files as [`State::open_paths`] opens them.
    pub open: Vec<lucidra_platform::instance::Item>,
    /// This process is the running instance (ADR 0015): its endpoint, served once the app runs.
    pub instance: Option<std::sync::Arc<lucidra_platform::instance::Primary>>,
    /// Started by the OS at log-in (`--tray`): no window shown, the tray (or a minimised window
    /// where there is no tray).
    pub tray: bool,
}

/// What start-up read: the settings, what was found, and the file (none: not saved).
#[derive(Debug, Clone)]
pub struct Start {
    pub settings: Settings,
    pub found: Found,
    pub file: Option<std::path::PathBuf>,
    /// The size the window will open at (the OS's logical px) and the screen's scale, where they are
    /// known before it does: what is opened with it is prepared for that size.
    pub opens_at: Option<(Size, f32)>,
}

/// Reads the settings file once (small, synchronous, before the first frame). Never fails.
pub fn load(options: &Options) -> Start {
    let file = (!options.no_settings)
        .then(settings::settings_file)
        .flatten();
    let (settings, found) = match &file {
        Some(path) => settings::load(path),
        None => (Settings::default(), Found::Missing),
    };
    if let Found::Corrupt(why) = &found {
        eprintln!("nyra: the settings file did not read ({why}); using defaults");
    }
    Start {
        settings,
        found,
        file,
        opens_at: None,
    }
}

/// What the thumbnail requests were made for: the grid, catalog generation, scroll offset, viewport
/// height and width, filter and layout, the search results' revision, and zoom level; and, while All songs shows, its scroll
/// offset and the window height, and while the Covers or Artists view shows, what it was laid out for.
/// What the Music page's covers were asked for (AC-MV-6): the view and size, what is open, the
/// groups they were made from, the scroll and the width they were laid out at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoversWanted {
    pub view: u8,
    pub size: lucidra_core::zoom::Zoom,
    pub detail: Option<crate::library::Detail>,
    pub index: usize,
    pub scroll: (u32, u32),
    pub width: u32,
    /// The Recently played shelf: how many songs, and when the newest was played.
    pub recent: (usize, i64),
}

type Wanted = (
    Option<Which>,
    u64,
    u32,
    u32,
    u32,
    (library::Cut, lucidra_core::settings::GridLayout),
    u64,
    lucidra_core::zoom::Zoom,
    Option<(u32, u32, usize)>,
    // (a film's Up next frames: the playing film's place and how many are asked)
    Option<(usize, usize)>,
    Option<CoversWanted>,
    // (the device scale, and what the Films page shows)
    (u32, Vec<u32>),
);

pub struct State {
    /// What is remembered between runs (the source of truth for those values).
    pub settings: Settings,
    pub history: History,
    /// The OS prefers dark (`None` until it answers, or when it does not say).
    pub os_dark: Option<bool>,
    /// The OS battery saver is on (`None` until the OS says, or when it never does): the Auto
    /// side of Saver mode (`saver.rs`).
    pub os_saver: Option<bool>,
    pub modal: Modal,
    pub search: String,
    /// The Settings dialog's search.
    pub find: Find,
    /// The setting a search hit opened, marked until `settings_search::MARK` has passed.
    pub mark: Option<(Spot, Instant)>,
    /// The build's short git hash (About; a field so the goldens show a fixed one).
    pub build_id: &'static str,
    /// How strongly the mark shows (`CROSSFADE`: it fades in with the hit and back out).
    pub mark_fade: lucidra_kit::motion::Shown,
    focus_before: Option<Id>,
    /// The library window (from its `Opened` event).
    window: Option<window::Id>,
    /// When the title bar's free space was last pressed (a second press soon after maximises).
    last_bar_press: Option<Instant>,
    /// The maximise button is under the pointer (Windows: iced does not see it there).
    pub maximise_hot: bool,
    saver: Option<Saver>,
    measure: Option<Instant>,
    /// The audio player: the queue, the engine (made on the first play), the workers.
    pub player: Player,
    /// Recently played as the Music page found it (`recent.rs`); `None`: follow the live list.
    recent_view: Option<Vec<lucidra_core::settings::Played>>,
    /// The catalog generation `recent_view` was thawed for.
    recent_gen: u64,
    /// The window's size (logical px): Now playing's layout follows it.
    pub window_size: Size,
    /// The image viewer (shown over the library while an image is open).
    pub viewer: Viewer,
    /// The glass pipeline's idle warm-up (AC-FO-2).
    pub warm: crate::warm::Warm,
    /// The video Player (over the window while a film is expanded; in the floating player's
    /// card while it is collapsed).
    pub video: Video,
    /// The "Open a link" dialog's field.
    pub link: links::Form,
    pub servers: crate::servers::Servers,
    pub sample: crate::sample::Sample,
    /// The current media's own state: the song stage, the panel's tab, the drag, the toast.
    pub current: Current,
    /// OS media keys and now-playing panel controller (`docs/specs/media-keys.md`).
    pub os_media: os_media::Controller,
    /// The window has the keyboard focus (minimised or behind another app: it has not).
    pub focused: bool,
    /// The library: its catalog snapshot, scans, thumbnails and the views' state.
    pub library: Library,
    /// See [`State::real_run`] (`library_paths` is gone once the library has started).
    real: bool,
    /// Where the library starts once the window is open (`State::start` sets it).
    library_paths: Option<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    /// What the thumbnail requests were last made for (they are made again only when it changes).
    /// The links the user opened (docs/specs/links.md): their pictures, what plays.
    pub links: opened::Links,
    pub drives: drive::Drives,
    pub cds: cd::Cds,
    wanted: Option<Wanted>,
    /// The OS's scale factor of the window's monitor (1 until it is known).
    pub os_scale: f32,
    /// The window's monitor in the OS's logical px (`None` until iced reports it).
    pub screen: Option<(f32, f32)>,
    /// The selection of the grid on screen (`select.rs`).
    pub select: crate::select::Selection,
    /// Everything Move to Trash put in the trash that Undo can bring back (`undo.rs`).
    pub undo: crate::undo::Stack,
    /// Nyra's Trash: the record's size, the page's rows and selection (`trash.rs`).
    pub trash: crate::trash::Trash,
    /// A Move to Trash waiting on its confirm card.
    /// A trash or an Undo that failed: when, and the line to say (a few seconds).
    pub trash_failed: Option<(Instant, String)>,
    /// A Move to Trash is on its worker: a second Del waits for its answer (the same files would
    /// go twice).
    pub trashing: bool,
    /// The open right-click menu (one at a time: two menus never stack).
    pub ctx: Option<context::Menu>,
    /// The updater: what it found, the staged version, the toast (ADR 0026).
    pub updates: crate::updates::Updates,
    /// Started with `--tray`: hidden (or minimised) once the window opens.
    pub tray_start: bool,
    /// Settings v0.2's choices: the reset card, the update row, the start-up entry (`prefs/`).
    pub prefs: crate::prefs::Prefs,
    /// A launch from a menu that failed (Open with, Show in folder), said at the window's
    /// bottom until dismissed.
    pub ctx_failed: Option<context::Failed>,
    /// The floating widgets' soft fades (chrome, menus, the panel), at rest unless one moves.
    pub fades: crate::fades::Fades,
    /// The app's clock for what is drawn: the time of the message being handled (a `Tick`'s own
    /// instant while the frame clock runs), so a view is a pure function of the state.
    pub now: Instant,
    /// The page on screen and the one leaving it (`PAGE`: a slide of 24 px with a fade, forward
    /// from the end edge, back from the start edge, mirrored in RTL).
    pub pages: lucidra_kit::anim::Switch<Route>,
    /// The sidebar's width (open = the card, closed = the rail) and each group's rows (`EXPAND`).
    pub side: lucidra_kit::anim::Expand,
    /// The frame's rim width and corner radius (`GLIDE`).
    pub rim: lucidra_kit::anim::Glide<2>,
    /// The status model every pill, card, banner and toast reads (ADR 0027), the card that is
    /// open, and the pill's share gliding to each new value (`Glide`).
    pub activity: crate::activity::Activity,
    pub card: Option<crate::activity::Card>,
    pub storage: crate::storage::Storage,
    pub index_share: lucidra_kit::anim::Glide<1>,
    pub group_x: [lucidra_kit::anim::Expand; 4],
    /// How lit each sidebar row's mark is, by `Route::ALL` (`GLIDE`: the mark leaves one row
    /// and reaches the next).
    pub lit_x: lucidra_kit::anim::Glide<{ Route::ALL.len() }>,
    /// The segmented controls' thumbs (`GLIDE`).
    pub thumbs: crate::lively::Thumbs,
    /// The Timeline's body: the empty state and the grid fade into each other (`CROSSFADE`).
    pub body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The grid's tiles gliding to their new places after the card changed width (`LIST`), and
    /// what the grid was last laid out as (which grid, catalog, filter, layout, width).
    pub reflow: Option<crate::reflow::Reflow>,
    pub(crate) grid_seen: Option<(Which, u64, library::Cut, crate::zoom::shape::Shape, u32)>,
    /// The same for the Videos page.
    pub videos_body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The same for the Favorites page.
    pub favorites_body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The same for a smart category page.
    pub category_body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The song stage's cover and words: a new track fades over the old (`CROSSFADE`, AC-ML-5).
    pub stage: lucidra_kit::anim::Crossfade<Option<crate::view::song::Words>>,
    /// What `stage`'s words were made from (`view::song::words_key`): rebuilt only when it changes.
    stage_key: Option<u64>,
    /// The stage's words as it folded away (`HERO` exit), while its copy is drawn.
    pub stage_fold: Option<crate::view::song::Words>,
    /// The drop target over the window while files are dragged over it.
    pub drop_over: lucidra_kit::anim::Appear<lucidra_platform::dropped::Held>,
    /// The Viewer's wrap note, the Copied pill and the Player's volume indicator (`Appear`).
    pub notes: crate::notes::Notes,
    /// A change of theme, mode or language fades the old frame out over the new UI (`CROSSFADE`,
    /// AC-TCF-1): the picture and its fade; `look` is what the look was.
    pub look_fade: crate::look_fade::LookFade,
    /// The device scale and window size the last frame was drawn at: a change of either ends a
    /// crossfade (the old picture would be stretched) and cannot start one.
    look_geom: Option<(f32, Size)>,
    /// Settings' page on screen and the one leaving it, and the nav's page list or search results
    /// (`Switch`: a slide with a fade, toward the page after it in the list).
    pub settings_pages: lucidra_kit::anim::Switch<SettingsPage>,
    pub settings_find: lucidra_kit::anim::Switch<bool>,
    /// The search window's sections and its results turning into each other (`fade::first_half`:
    /// the old one is gone before the new one comes in), and the row ↑ / ↓ lit.
    pub search_find: lucidra_kit::anim::Switch<bool>,
    pub search_sel: Option<usize>,
    /// The last navigation was Back (the page comes from the start edge).
    nav_back: bool,
    /// This process serves the single-instance endpoint (ADR 0015).
    serving: bool,
    /// The endpoint, to stop answering when the window closes (break B10).
    primary: Option<std::sync::Arc<lucidra_platform::instance::Primary>>,
    /// The tray icon and whether the window is hidden behind it (docs/specs/background-music.md).
    pub bg: background::Background,
    /// The welcome guide while it is open (`Modal::Welcome`), What's new (`Modal::WhatsNew`) and
    /// the tour or coach mark while one shows; what start-up decided to open (`State::start`).
    pub guide: Option<Box<crate::onboarding::Guide>>,
    pub news: Option<crate::onboarding::whats_new::News>,
    pub tour: Option<crate::onboarding::Tour>,
    pending_show: crate::onboarding::Show,
}

// One part of the shell per file (ADR 0019). The children see this file's imports and each
// other's `pub(super)` items through the `use` lines below.
mod background;
mod boot;
pub mod cd;
mod context_menu;
mod current_item;
pub mod drive;
mod events;
mod guide;
mod helpers;
mod library_state;
pub mod links;
mod look;
mod open;
pub mod opened;
mod recent;
mod search_window;
mod status;
mod subscription;
mod title_bar;
mod update;
mod updating;

pub(crate) use self::boot::VERSION;
pub(crate) use self::events::settings_to_top;
use self::events::*;
pub use self::events::{drag_event, song_event};
pub use self::guide::NEXT_ID;
use self::helpers::*;

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "exit_fade_tests.rs"]
mod exit_fade_tests;

#[cfg(test)]
#[path = "app/guide_tests.rs"]
mod guide_tests;
#[cfg(test)]
#[path = "app/status_tests.rs"]
mod status_tests;
