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
use lucidra_core::settings::{self, Density, Found, GlassStyle, Saver, Settings, ThemeMode};
use lucidra_kit::header::{Caption, Event as Chrome};
use lucidra_kit::themes::{self, Theme};

use crate::context::{self, Action, Choice, Field, Place};
use crate::current::{self, Current, Item};
use crate::i18n::{self, Lang};
use crate::library::{self, Library, Which};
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
    Library,
    Smart,
    Media,
    Organise,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Library, Group::Smart, Group::Media, Group::Organise];

    pub fn index(self) -> usize {
        Group::ALL.iter().position(|g| *g == self).unwrap_or(0)
    }

    pub fn id(self) -> &'static str {
        match self {
            Group::Library => "library",
            Group::Smart => "smart",
            Group::Media => "media",
            Group::Organise => "organise",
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
    /// "Remove folder from library…" asks first (the root's id; its files stay on disk), and
    /// the Settings page it was asked from (Settings › Library's Remove: the dialog comes back
    /// when it closes; owner 2026-12-12).
    RemoveFolder(i64, Option<SettingsPage>),
}

#[derive(Debug, Clone)]
pub enum Message {
    Go(Route),
    /// The idle warm-up of the glass pipeline (AC-FO-2).
    Warm(crate::warm::Step),
    Back,
    Forward,
    /// The mouse's Back / Forward button (`true`: Back): in the Viewer the previous / next photo
    /// (AC-UXF-3), else the history.
    MouseNav(bool),
    /// Settings › Viewer › Loop at folder ends.
    ViewerLoop(bool),
    /// Alt + ← (`true`) or Alt + → as seen: back / forward, mirrored in RTL.
    ArrowKey(bool),
    /// Timeline zoom (`zoom`): the shortcuts, Ctrl + wheel or pinch, a month or a year clicked.
    Zoom(crate::zoom::Msg),
    /// The keys held, from every window event (the one copy the kit's hooks read: `wrap::held`).
    Held(keyboard::Modifiers),
    ToggleSidebar,
    ToggleGroup(Group),
    OpenSettings,
    SettingsPage(SettingsPage),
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
    /// The beat that takes the Copied note away.
    CopiedTick(Instant),
    FocusSearch,
    Search(String),
    Mode(ThemeMode),
    LightTheme(&'static str),
    DarkTheme(&'static str),
    Language(Lang),
    ReduceMotion(bool),
    Density(Density),
    /// The OS's light / dark preference (at start and when it changes).
    OsTheme(iced::theme::Mode),
    /// The title bar (a press on its free space, a window button) or a resize edge.
    Chrome(Chrome),
    /// The window opened (its id: the title bar's drag, resize and buttons act on it).
    Opened(window::Id),
    /// Windows: the pointer came to (`true`) or left the maximise button, which is a non-client
    /// part to the OS for its snap-layout flyout (`lucidra_platform::snap`).
    SnapHot(bool),
    WindowMoved(Point),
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
    /// The current media's floating player, expanded views, panel and toast (`current.rs`).
    Current(current::Msg),
    /// Settings › Player › Hardware decoding (AC-VIDEO-12).
    Hwdec(bool),
    /// Ctrl+O and the Viewer's "Open file…": the system dialog for images and music.
    Open,
    /// What the dialog picked (images to the Viewer, music to the player).
    Picked(Vec<std::path::PathBuf>),
    /// A file dropped on the window (images to the Viewer, the rest to the player as before).
    Dropped(std::path::PathBuf),
    /// Files are (not any more) held over the window: its drop target shows (`Appear`).
    DropOver(bool),
    /// The right-click menus (`context.rs`).
    Ctx(context::Msg),
    /// The confirm of "Remove folder from library…" said Remove.
    RemoveFolderConfirmed(i64),
    /// Settings › Library's Remove on a root: it asks first, as the menu row does (owner
    /// 2026-12-12).
    AskRemoveFolder(i64),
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
}

/// What start-up read: the settings, what was found, and the file (none: not saved).
#[derive(Debug, Clone)]
pub struct Start {
    pub settings: Settings,
    pub found: Found,
    pub file: Option<std::path::PathBuf>,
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
        eprintln!("lucidra: the settings file did not read ({why}); using defaults");
    }
    Start {
        settings,
        found,
        file,
    }
}

/// How long the Copied note stays.
// motion-lively: move to motion.rs
pub const COPIED_FOR: Duration = lucidra_kit::motion::COPIED_FOR;

/// What the thumbnail requests were made for: the grid, catalog generation, scroll offset, viewport
/// height and width, filter and layout, and zoom level; and, while All songs shows, its scroll
/// offset and the window height.
type Wanted = (
    Option<Which>,
    u64,
    u32,
    u32,
    u32,
    u64,
    lucidra_core::zoom::Zoom,
    Option<(u32, u32)>,
);

pub struct State {
    /// What is remembered between runs (the source of truth for those values).
    pub settings: Settings,
    pub history: History,
    /// The OS prefers dark (`None` until it answers, or when it does not say).
    pub os_dark: Option<bool>,
    pub modal: Modal,
    pub search: String,
    /// The Settings dialog's search.
    pub find: Find,
    /// The setting a search hit opened, marked until `settings_search::MARK` has passed.
    pub mark: Option<(Spot, Instant)>,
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
    /// The window's size (logical px): Now playing's layout follows it.
    pub window_size: Size,
    /// The image viewer (shown over the library while an image is open).
    pub viewer: Viewer,
    /// The glass pipeline's idle warm-up (AC-FO-2).
    pub warm: crate::warm::Warm,
    /// The video Player (over the window while a film is expanded; in the floating player's
    /// card while it is collapsed).
    pub video: Video,
    /// The current media's own state: the song stage, the panel's tab, the drag, the toast.
    pub current: Current,
    /// The window has the keyboard focus (minimised or behind another app: it has not).
    pub focused: bool,
    /// The library: its catalog snapshot, scans, thumbnails and the views' state.
    pub library: Library,
    /// Where the library starts once the window is open (`State::start` sets it).
    library_paths: Option<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    /// What the thumbnail requests were last made for (they are made again only when it changes).
    wanted: Option<Wanted>,
    /// The OS's scale factor of the window's monitor (1 until it is known).
    pub os_scale: f32,
    /// The window's monitor in the OS's logical px (`None` until iced reports it).
    pub screen: Option<(f32, f32)>,
    /// The open right-click menu (one at a time: two menus never stack).
    pub ctx: Option<context::Menu>,
    /// A launch from a menu that failed (Open with, Show in folder), said at the window's
    /// bottom until dismissed.
    pub ctx_failed: Option<context::Failed>,
    /// "Copied": when a copy last worked (the note goes after [`COPIED_FOR`]).
    // ponytail: appears and goes without a fade; motion-lively animates it.
    pub copied_at: Option<Instant>,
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
    /// The indexing line in the title bar (`Appear`) and its bar's share (`Glide`).
    pub indexing: lucidra_kit::anim::Appear<lucidra_library::Progress>,
    pub index_share: lucidra_kit::anim::Glide<1>,
    pub group_x: [lucidra_kit::anim::Expand; 4],
    /// How lit each sidebar row's mark is, by `Route::ALL` (`GLIDE`: the mark leaves one row
    /// and reaches the next).
    pub lit_x: lucidra_kit::anim::Glide<14>,
    /// The segmented controls' thumbs (`GLIDE`).
    pub thumbs: crate::lively::Thumbs,
    /// The Timeline's body: the empty state and the grid fade into each other (`CROSSFADE`).
    pub body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The grid's tiles gliding to their new places after the card changed width (`LIST`), and
    /// what the grid was last laid out as (which grid, catalog, filter, layout, width).
    pub reflow: Option<crate::reflow::Reflow>,
    pub(crate) grid_seen: Option<(Which, u64, library::Filter, crate::zoom::shape::Shape, u32)>,
    /// The same for the Videos page.
    pub videos_body: lucidra_kit::anim::Crossfade<crate::view::library::Body>,
    /// The song stage's cover and words: a new track fades over the old (`CROSSFADE`, AC-ML-5).
    pub stage: lucidra_kit::anim::Crossfade<Option<crate::view::song::Words>>,
    /// What `stage`'s words were made from (`view::song::words_key`): rebuilt only when it changes.
    stage_key: Option<u64>,
    /// The stage's words as it folded away (`HERO` exit), while its copy is drawn.
    pub stage_fold: Option<crate::view::song::Words>,
    /// The drop target over the window while files are dragged over it.
    pub drop_over: lucidra_kit::anim::Appear<()>,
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
    /// The last navigation was Back (the page comes from the start edge).
    nav_back: bool,
    /// This process serves the single-instance endpoint (ADR 0015).
    serving: bool,
    /// The endpoint, to stop answering when the window closes (break B10).
    primary: Option<std::sync::Arc<lucidra_platform::instance::Primary>>,
}

impl State {
    /// A state showing `settings` (no saving: goldens and tests).
    pub fn new(settings: Settings) -> State {
        let now = Route::of(&settings.last_route).unwrap_or(Route::Timeline);
        let state = State {
            settings,
            history: History::new(now),
            os_dark: None,
            modal: Modal::None,
            search: String::new(),
            find: Find::default(),
            mark: None,
            mark_fade: lucidra_kit::motion::Shown::at_rest(
                lucidra_kit::motion::CROSSFADE_PACE,
                false,
                Instant::now(),
            ),
            focus_before: None,
            window: None,
            last_bar_press: None,
            maximise_hot: false,
            saver: None,
            measure: None,
            player: Player::default(),
            window_size: Size::new(0.0, 0.0),
            viewer: Viewer::default(),
            warm: crate::warm::Warm::default(),
            video: Video::default(),
            current: Current::default(),
            focused: true,
            library: Library::default(),
            library_paths: None,
            wanted: None,
            os_scale: 1.0,
            screen: None,
            ctx: None,
            ctx_failed: None,
            now: Instant::now(),
            pages: lucidra_kit::anim::Switch::page(now, Instant::now()),
            nav_back: false,
            side: lucidra_kit::anim::Expand::new(true, Instant::now()),
            rim: lucidra_kit::anim::Glide::new(
                [crate::view::RIM, crate::view::WINDOW_RADIUS],
                Instant::now(),
            ),
            indexing: lucidra_kit::anim::Appear::new(
                lucidra_kit::motion::WIDGET,
                lucidra_kit::motion::POPOVER_ENTER,
                Instant::now(),
            ),
            index_share: lucidra_kit::anim::Glide::new([0.0], Instant::now()),
            notes: crate::notes::Notes::new(Instant::now()),
            group_x: [lucidra_kit::anim::Expand::new(true, Instant::now()); 4],
            lit_x: lucidra_kit::anim::Glide::new([0.0; 14], Instant::now()),
            thumbs: crate::lively::Thumbs::at_rest_default(Instant::now()),
            settings_pages: lucidra_kit::anim::Switch::slide(
                SettingsPage::Appearance,
                Instant::now(),
            ),
            settings_find: lucidra_kit::anim::Switch::slide(false, Instant::now()),
            look_fade: crate::look_fade::LookFade::new(Instant::now()),
            look_geom: None,
            drop_over: lucidra_kit::anim::Appear::new(
                lucidra_kit::motion::WIDGET,
                lucidra_kit::motion::POPOVER_ENTER,
                Instant::now(),
            ),
            body: lucidra_kit::anim::Crossfade::new(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            reflow: None,
            grid_seen: None,
            stage: lucidra_kit::anim::Crossfade::new(None, Instant::now()),
            stage_key: None,
            stage_fold: None,
            videos_body: lucidra_kit::anim::Crossfade::new(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            copied_at: None,
            serving: false,
            primary: None,
            fades: crate::fades::Fades::new(
                crate::fades::Targets {
                    viewer: (false, false),
                    video: (false, false),
                    song: (false, false),
                    panel: false,
                    info: false,
                    modal: Modal::None,
                },
                Instant::now(),
            ),
        };
        // (the window's size is remembered in the OS's logical px: the UI's are smaller by the
        // interface size)
        let (w, h) = state.settings.window.size();
        let k = state.scale_factor();
        let at = Instant::now();
        let state = State {
            window_size: Size::new(w / k, h / k),
            side: lucidra_kit::anim::Expand::new(!state.settings.sidebar.collapsed, at),
            rim: lucidra_kit::anim::Glide::new(state.rim_target(), at),
            group_x: Group::ALL.map(|g| lucidra_kit::anim::Expand::new(state.group_open(g), at)),
            lit_x: lucidra_kit::anim::Glide::new(state.lit_target(), at),
            thumbs: crate::lively::Thumbs::at_rest(&state, at),
            ..state
        };
        state.apply();
        let fades = crate::fades::Fades::new(crate::fades::Targets::of(&state), Instant::now());
        State { fades, ..state }
    }

    /// The app at start from what [`load`] read: the saver started, the OS theme asked for.
    pub fn start(start: Start, options: &Options) -> (State, Task<Message>) {
        let mut state = State::new(start.settings);
        state.measure = options.measure_startup;
        // (the endpoint's listener thread starts now: a launch that came meanwhile waited in its
        // queue)
        if let Some(primary) = &options.instance {
            state.serving = crate::instance::serve(primary);
            state.primary = Some(primary.clone());
        }
        state.saver = start.file.map(|path| {
            Saver::spawn(
                path,
                settings::DEBOUNCE,
                matches!(start.found, Found::Corrupt(_)),
            )
        });
        // the library: its catalog opens and loads on its own threads (AC-LIB-2, AC-LIB-13); the
        // first frame never waits for it
        // (`--no-settings` and `--measure-startup` leave it off, unless a data folder is named:
        // the perf runs measure the first frame on a warm catalog that way)
        let named = std::env::var_os(lucidra_core::paths::DATA_DIR_ENV).is_some();
        if (!options.no_settings || named)
            && let Some(data) = lucidra_core::paths::data_dir()
        {
            // (started once the window is open: its threads never compete with the first frame;
            // the page waits empty until then, no empty state flashes)
            state.library.expect();
            state.library_paths = Some((data, lucidra_core::paths::cache_dir()));
        }
        // the queue as the last run left it, paused; mpv is made on the first play (ADR 0010)
        let (player, tags) = Player::restore(&state.settings.player);
        state.player = player;
        // a file from the command line: its decode starts now, before the window opens
        let opened = state.forwarded(options.open.clone());
        (
            state,
            Task::batch([
                iced::system::theme().map(Message::OsTheme),
                tags.map(Message::Player),
                opened,
            ]),
        )
    }

    /// The window to open for `settings` on `monitors` (`lucidra_platform::monitors`): the
    /// remembered size, place and maximised state, pulled back onto a screen when it is not
    /// fully on one (`lucidra_core::placement`).
    pub fn window_settings(settings: &Settings, monitors: &[Monitor]) -> window::Settings {
        let at = placement::place(&settings.window, monitors);
        // (iced multiplies the size by the app's factor: hand it the UI's px)
        let a = &settings.appearance;
        let k = a.interface_size.percent(None, a.auto_percent) as f32 / 100.0;
        window::Settings {
            size: Size::new(at.width / k, at.height / k),
            min_size: Some(Size::new(settings::Window::MIN.0, settings::Window::MIN.1)),
            position: match at.at {
                Some((x, y)) => window::Position::Specific(Point::new(x, y)),
                None => window::Position::Centered,
            },
            maximized: at.maximized,
            // ADR 0009: Lucidra draws its own title bar (macOS keeps its traffic lights over it)
            decorations: cfg!(target_os = "macos"),
            exit_on_close_request: false,
            platform_specific: platform_window(),
            ..window::Settings::default()
        }
    }

    /// The language drawn: the old one while a crossfade waits for the old frame.
    pub fn lang(&self) -> Lang {
        self.look_fade
            .held()
            .map_or_else(|| self.live_lang(), |l| l.lang)
    }

    fn live_lang(&self) -> Lang {
        Lang::of(&self.settings.appearance.language)
    }

    pub fn rtl(&self) -> bool {
        self.lang().rtl()
    }

    /// The kit theme shown: the mode's pick (System: the OS's; dark while it has not said).
    pub fn theme(&self) -> &'static Theme {
        self.look_fade
            .held()
            .map_or_else(|| self.live_theme(), |l| l.theme)
    }

    fn live_theme(&self) -> &'static Theme {
        let a = &self.settings.appearance;
        let mode = match a.mode {
            ThemeMode::Auto => themes::Mode::Auto,
            ThemeMode::Light => themes::Mode::Light,
            ThemeMode::Dark => themes::Mode::Dark,
            ThemeMode::Oled => themes::Mode::Oled,
        };
        themes::resolve(
            mode,
            &a.dark_theme,
            &a.light_theme,
            self.os_dark.unwrap_or(true),
        )
    }

    /// The theme of the always-dark Player chrome (`media::set_chrome`): OLED in the OLED mode,
    /// else the dark pick (a light window's Player keeps the dark theme the user chose).
    pub fn chrome_theme(&self) -> &'static Theme {
        self.look_fade
            .held()
            .map_or_else(|| self.live_chrome(), |l| l.chrome)
    }

    fn live_chrome(&self) -> &'static Theme {
        let a = &self.settings.appearance;
        let mode = match a.mode {
            ThemeMode::Oled => themes::Mode::Oled,
            _ => themes::Mode::Dark,
        };
        themes::resolve(mode, &a.dark_theme, &a.light_theme, true)
    }

    /// The glass look in use: the user's choice, else the theme's own (the OLED mode: Smoked).
    pub fn glass_style(&self) -> GlassStyle {
        self.settings.appearance.glass_style(self.theme().id)
    }

    /// The kit's glass look for [`State::glass_style`] (what `apply` hands the kit).
    pub fn kit_glass(&self) -> lucidra_kit::glass::Style {
        match self.glass_style() {
            GlassStyle::Tinted => lucidra_kit::glass::Style::Tinted,
            GlassStyle::Liquid => lucidra_kit::glass::Style::Liquid,
            GlassStyle::Smoked => lucidra_kit::glass::Style::Smoked,
        }
    }

    pub fn route(&self) -> Route {
        self.history.now()
    }

    pub fn group_open(&self, g: Group) -> bool {
        !self
            .settings
            .sidebar
            .closed_groups
            .iter()
            .any(|c| c == g.id())
    }

    /// The UI thread's theme, direction, language and motion follow the state (the kit reads
    /// them while it builds and draws).
    pub fn apply(&self) {
        lucidra_kit::glass::set_enabled(!self.settings.appearance.reduce_transparency);
        lucidra_kit::glass::set_style(self.kit_glass());
        themes::set(self.theme());
        lucidra_kit::media::set_chrome(self.chrome_theme());
        lucidra_kit::dir::set_default(self.rtl());
        i18n::set(self.lang());
        lucidra_kit::motion::prefer_reduced(self.settings.appearance.reduce_motion);
        lucidra_platform::snap::set_rtl(self.rtl());
    }

    /// The interface size in percent: the manual choice, or Auto's for the window's monitor (the
    /// last monitor's until iced reports this one).
    pub fn ui_percent(&self) -> u32 {
        let a = &self.settings.appearance;
        a.interface_size.percent(self.screen, a.auto_percent)
    }

    /// The factor iced applies on top of the OS's (`application::scale_factor`).
    pub fn scale_factor(&self) -> f32 {
        self.ui_percent() as f32 / 100.0
    }

    /// The scale the window's device pixels have per UI px (the OS's times the interface size).
    pub fn device_scale(&self) -> f32 {
        self.os_scale * self.scale_factor()
    }

    /// The device scale changed: the Viewer decodes for it, the Player draws for it.
    fn rescaled(&mut self) -> Task<Message> {
        let d = self.device_scale();
        self.player.scale = d;
        Task::done(Message::Viewer(viewer::Msg::Scale(d)))
    }

    /// Asks iced for the window's monitor size (Auto only: a manual size needs no screen).
    fn ask_monitor(&self) -> Task<Message> {
        match (self.window, self.settings.appearance.interface_size) {
            (Some(id), lucidra_core::scale::InterfaceSize::Auto) => {
                window::monitor_size(id).map(Message::MonitorSize)
            }
            _ => Task::none(),
        }
    }

    /// The interface size may have changed from `before` percent: the layout's logical window
    /// follows it at once (iced sends no resize for it), Auto's percent is remembered (the next
    /// start opens at it), and the device scale goes to the Viewer and the Player.
    fn interface_changed(&mut self, before: u32) -> Task<Message> {
        let now = self.ui_percent();
        if let (lucidra_core::scale::InterfaceSize::Auto, Some(_)) =
            (self.settings.appearance.interface_size, self.screen)
            && self.settings.appearance.auto_percent != now
        {
            self.settings.appearance.auto_percent = now;
            self.remember();
        }
        if now == before {
            return Task::none();
        }
        let k = before as f32 / now as f32;
        self.window_size = Size::new(self.window_size.width * k, self.window_size.height * k);
        let size = self.window_size;
        let _ = self
            .video
            .update(video::Msg::Viewport(size), &mut self.settings);
        self.rescaled()
    }

    /// Something remembered changed: queue a save (the saver's thread writes it, debounced).
    pub(crate) fn remember(&mut self) {
        if let Some(saver) = &self.saver {
            saver.save(&self.settings);
        }
    }

    fn go(&mut self, to: Route) {
        if self.history.go(to) {
            self.arrived();
        }
    }

    /// (rim width px, corner radius px) the window frame wants now: none while it fills the screen.
    pub fn rim_target(&self) -> [f32; 2] {
        match self.settings.window.maximized || self.viewer.fullscreen || self.video.fullscreen {
            true => [0.0, 0.0],
            false => [crate::view::RIM, crate::view::WINDOW_RADIUS],
        }
    }

    /// Which sidebar row is lit now (1) and which not (0), by `Route::ALL`.
    fn lit_target(&self) -> [f32; 14] {
        let now = self.route();
        Route::ALL.map(|r| f32::from(u8::from(r == now)))
    }

    /// How lit `route`'s sidebar mark is at the app's `now`.
    pub fn lit(&self, route: Route) -> f32 {
        let i = Route::ALL.iter().position(|r| *r == route).unwrap_or(0);
        self.lit_x.get(i, self.now).clamp(0.0, 1.0)
    }

    /// The look the settings ask for now.
    fn live_look(&self) -> crate::look_fade::Look {
        crate::look_fade::Look {
            theme: self.live_theme(),
            chrome: self.live_chrome(),
            lang: self.live_lang(),
        }
    }

    /// The live look is what the window draws, at once: no picture, none awaited.
    fn look_now(&mut self) {
        self.look_fade.instant();
        self.look_fade.settle(self.live_look());
    }

    /// A new theme, mode or language: the last presented frame is asked for now (the renderer
    /// still holds the old one), the window keeps drawing the old look until it arrives, and the
    /// new look then comes in under it, fading it out (AC-TCF-1..3). Instant where no true old
    /// frame can be had: a window with no area, a changed size or scale (iced synchronises the new
    /// viewport before it runs the screenshot, so the old layers would be stretched), a fade that
    /// is still running (it simply goes on over the newer look: one read-back per fade).
    // ponytail: the interface size changes without a fade; a capture at the old scale needs the
    // renderer's own viewport.
    fn follow_look(&mut self, now: Instant) -> Task<Message> {
        let geom = (self.device_scale(), self.window_size);
        if self.look_geom.replace(geom).is_some_and(|g| g != geom) {
            self.look_now();
            return Task::none();
        }
        if self.look_fade.pending().is_some() {
            return Task::none();
        }
        let live = self.live_look();
        match self.look_fade.shown() {
            Some(shown) if shown.same(&live) => return Task::none(),
            Some(_) => {}
            None => {
                self.look_fade.settle(live);
                return Task::none();
            }
        }
        let size = self.window_size;
        let window = self
            .window
            .filter(|_| size.width >= 1.0 && size.height >= 1.0);
        let (Some(window), false) = (window, self.look_fade.busy(now)) else {
            // (a running fade is not dropped: it goes on over the newer look)
            self.look_fade.settle(live);
            if window.is_none() {
                self.look_fade.instant();
            }
            return Task::none();
        };
        match self.look_fade.ask(now) {
            Some(ticket) => iced::window::screenshot(window).map(move |s| {
                let shot = crate::look_fade::Shot::new(
                    s.size.width,
                    s.size.height,
                    s.rgba,
                    s.scale_factor,
                );
                Message::LookShot(ticket, shot, Instant::now())
            }),
            None => {
                self.look_now();
                Task::none()
            }
        }
    }

    /// Settings' page and its nav's list slide to what the state shows now (a dialog that has just
    /// opened is simply there).
    fn follow_settings(&mut self, before: Modal, now: Instant) {
        use lucidra_kit::anim::Switch;
        let Modal::Settings(page) = self.modal else {
            return;
        };
        let was_open = matches!(before, Modal::Settings(_));
        let find = self.find.open();
        if *self.settings_pages.key() != page {
            let at = |p: SettingsPage| SettingsPage::ALL.iter().position(|x| *x == p);
            match was_open {
                true => {
                    let forward = at(page) >= at(*self.settings_pages.key());
                    self.settings_pages.go(page, forward, now);
                }
                false => self.settings_pages = Switch::slide(page, now),
            }
        }
        if *self.settings_find.key() != find {
            match was_open {
                true => {
                    self.settings_find.go(find, find, now);
                }
                false => self.settings_find = Switch::slide(find, now),
            }
        }
    }

    fn arrived(&mut self) {
        // the page slides in from the side the navigation came from (`nav_back`: Back)
        let forward = !std::mem::take(&mut self.nav_back);
        self.pages.go(self.route(), forward, self.now);
        // (only a page with a grid has tiles to bring in: no clock for the others)
        if self.shown_grid().is_some() {
            self.library.stagger.restart(self.now);
        }
        self.settings.last_route = self.route().id().to_string();
        self.remember();
    }

    /// The song stage's cover and words follow the track (AC-ML-5): a new one fades over the old;
    /// the stage opening shows them as they are (its own grow-in is the motion); closed, nothing
    /// is kept.
    fn follow_stage(&mut self, now: Instant) {
        let key = match self.song_expanded() {
            true => crate::view::song::words_key(self, crate::i18n::s()),
            false => None,
        };
        // (the folded copy is let go once it is gone)
        if self.stage_fold.is_some() && !self.fades.stage_out.visible() {
            self.stage_fold = None;
        }
        if key == self.stage_key {
            return;
        }
        self.stage_key = key;
        // the stage closing: its words are kept for the copy that folds away, as it was (the
        // queue may be cleared by then)
        if key.is_none() {
            self.stage_fold = self.stage.value().clone();
        }
        let words = key.and_then(|_| crate::view::song::words(self, crate::i18n::s()));
        match (self.stage.value().is_some(), words) {
            (false, Some(w)) => self.stage = lucidra_kit::anim::Crossfade::new(Some(w), now),
            (true, Some(w)) => {
                self.stage.show(Some(w), now);
            }
            (true, None) => self.stage = lucidra_kit::anim::Crossfade::new(None, now),
            (false, None) => {}
        }
    }

    /// The notes over the media turn toward what the state asks (AC-ML-5).
    fn follow_notes(&mut self, now: Instant) {
        let p = &self.settings.player;
        let volume = crate::notes::Volume {
            silent: p.muted || p.volume() == 0,
            percent: p.volume(),
        };
        let asked = crate::notes::Asked {
            wrap: self
                .viewer
                .note
                .filter(|_| self.viewer.shown)
                .map(|(_, w)| w),
            copied: self.copied_at.is_some(),
            volume: self.video.volume_note.map(|_| volume),
            zoom_menu: self.viewer.menu && self.viewer.shown,
            minimap: self.viewer.shown && self.viewer.minimap_shown(),
            video_menu: self.video.menu.filter(|_| self.video.covers()),
            video_card: crate::notes::Card::of(&self.video),
        };
        self.notes.follow(asked, now);
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        self.now = match &message {
            Message::Tick(t)
            | Message::LookShot(_, _, t)
            | Message::Viewer(viewer::Msg::Frame(t))
            | Message::Library(library::Msg::Frame(t))
            | Message::Current(current::Msg::Frame(t)) => *t,
            _ => Instant::now(),
        };
        let grid_before = self.shown_grid();
        let modal_before = self.modal;
        let float_before = self.float_shown().is_some();
        let panel_before = self.settings.player.panel && self.expanded();
        let fades_before = crate::fades::Targets::of(self);
        // the photo the Viewer shows now: the grid comes back to it (AC-UXF-4)
        let last_photo = self
            .viewer
            .shown
            .then(|| self.viewer.current().cloned())
            .flatten();
        let held_before = self.holds_chrome();
        let task = self.step(message);
        // a menu, panel or dialog that let go (Esc, a click outside, ×) restarts every idle
        // clock: the chrome does not vanish at the next beat (AC-UXF-1)
        if held_before && !self.holds_chrome() {
            let now = Instant::now();
            self.viewer.touch();
            self.video.touch();
            self.current.touch(now);
        }
        // the open menu follows the state: its rows anew (Pause / Play, Fit after a zoom), its
        // place found again after a catalog reload; a menu whose place went away (the film
        // closed, a dialog opened) goes with it
        if let Some(mut m) = self.ctx.take()
            && m.refresh(self)
        {
            self.ctx = Some(m);
        }
        // the floating widgets fade toward what is shown now (a frame clock only while one
        // moves)
        let fades_now = crate::fades::Targets::of(self);
        let now = self.now;
        // the window's rim and corners glide out and back as it is maximised or full screen
        let rim = self.rim_target();
        if self.rim.target() != rim {
            self.rim.set(rim, now);
        }
        // (the Timeline's body fades between the empty state and the grid; from "nothing yet" it
        // is simply there)
        use crate::view::library::Body;
        for (field, kind) in [
            (&mut self.body, Body::of(&self.library)),
            (&mut self.videos_body, Body::of_videos(&self.library)),
        ] {
            if *field.value() != kind {
                match *field.value() == Body::Waiting {
                    true => *field = lucidra_kit::anim::Crossfade::new(kind, now),
                    false => {
                        field.show(kind, now);
                    }
                }
            }
        }
        self.follow_reflow(now);
        self.follow_settings(modal_before, now);
        let look = self.follow_look(now);
        let thumbs = {
            let mut t = self.thumbs;
            t.follow(self, now);
            t
        };
        self.thumbs = thumbs;
        let lit = self.lit_target();
        if self.lit_x.target() != lit {
            self.lit_x.set(lit, now);
        }
        self.fades
            .follow(fades_before, fades_now, self.ctx.as_ref(), now);
        self.follow_notes(now);
        self.follow_stage(now);
        // the floating player: a copy to leave by, the pick-up of a drag, its pill turning card
        let item = self.float_shown();
        let float = self
            .current
            .float_for(item.map(|item| crate::view::current::look(self, item, crate::i18n::s())));
        self.current.follow(float, now);
        let up = self.current.drag.is_some_and(|d| d.moved());
        self.current.lift_to(up, now);
        // a library grid that comes back (the Viewer or the Player closed, another page left)
        // is a new scroll area: the Timeline is put back where it was (AC-LIB-12), a folder's
        // starts at its top
        let grid_now = self.shown_grid();
        let from_viewer = last_photo.is_some() && !self.viewer.shown;
        let task = match (grid_now != grid_before, grid_now) {
            (true, Some(which))
                if which == Which::Videos || from_viewer || which == Which::Timeline =>
            {
                let id = match which {
                    Which::Videos => library::VIDEOS_ID,
                    _ => library::TIMELINE_ID,
                };
                // back from the Viewer: the grid shows the photo last seen (AC-UXF-4); else
                // where it was
                let revealed = last_photo
                    .as_deref()
                    .filter(|_| from_viewer)
                    .and_then(|p| self.library.reveal(which, p, self.window_size.height));
                let y = revealed.or_else(|| self.library.scroll.get(&which).map(|s| s.0));
                match y {
                    // (a photo at the very top is a scroll to 0: the grid was left elsewhere)
                    Some(y) if y > 0.0 || revealed.is_some() => Task::batch([
                        task,
                        iced::widget::operation::scroll_to(
                            id,
                            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y },
                        ),
                    ]),
                    _ => task,
                }
            }
            (true, Some(folder)) => {
                self.library.scroll.remove(&folder);
                task
            }
            _ => task,
        };
        let task = Task::batch([task, look]);
        // a dialog over the Player keeps its chrome (AC-VIDEO-3)
        self.video.set_dialog(self.modal != Modal::None);
        // a context menu or keyboard focus on a control keeps it too (AC-UXF-1)
        self.video.held = self.ctx.is_some() || lucidra_kit::focus::holding();
        // the open Up next panel keeps the film's chrome (AC-FP-8)
        self.video.panel = self.settings.player.panel;
        // the Viewer opened over the song stage: the newest wins, the stage collapses (the
        // floating player hides under the Viewer and the music plays on, §3.7)
        if self.viewer.shown || self.current_item() != Some(Item::Song) {
            self.current.expanded = false;
        }
        // one media at a time, wherever playback started (review blocker: the Music page's
        // Now playing while a film was current): music that plays is the current item — a film
        // hands over (its place saved) and a × before no longer hides it
        let mut handover = Task::none();
        if self.player.playing() {
            if self.video.shown {
                handover = self.video_msg(video::Msg::Close);
            }
            if self.settings.player.stopped {
                self.settings.player.stopped = false;
                self.current.toast = None;
                self.remember();
            }
        }
        let task = Task::batch([task, handover]);
        // position events while a song plays (about one a second), focused or not: the place
        // saved on close and at a hand-over must be current (review: an unfocused window saved
        // 0.0 s); while paused and shown, so the pill and the view show it
        let seen = self.current_item() == Some(Item::Song)
            && (self.player.playing()
                || (self.modal == Modal::None && self.focused && !self.viewer.shown));
        self.player.want_position(seen);
        // the widget's and the panel's entrances (PANEL, AC-FP-11)
        let widget_in = !float_before && self.float_shown().is_some();
        let panel_in = !panel_before && self.settings.player.panel && self.expanded();
        if widget_in || panel_in {
            let reduced = lucidra_kit::motion::reduced();
            self.current
                .enter(widget_in, panel_in, Instant::now(), reduced);
        }
        self.apply();
        self.want_thumbs();
        // Recently played's covers, only while the Music page is on screen (owner 2026-12-12)
        if self.route() == Route::Music && !self.expanded() && !self.viewer.shown {
            let covers = (self.player)
                .ask_recent_art(&self.settings.player.recent)
                .map(Message::Player);
            return Task::batch([task, covers]);
        }
        task
    }

    /// What is the current media (one item at a time, AC-FP-1): the open film, else the music
    /// queue unless × stopped it.
    pub fn current_item(&self) -> Option<Item> {
        if self.video.shown {
            Some(Item::Video)
        } else if !self.player.queue.is_empty() && !self.settings.player.stopped {
            Some(Item::Song)
        } else {
            None
        }
    }

    /// The song's expanded stage covers the window.
    pub fn song_expanded(&self) -> bool {
        self.current.expanded && self.current_item() == Some(Item::Song)
    }

    /// An expanded player covers the window (the film's Player or the song's stage).
    pub fn expanded(&self) -> bool {
        self.video.covers() || self.song_expanded()
    }

    /// The floating player shows, and as what (AC-FP-2 / -3): something current, collapsed,
    /// the library on screen (not under the Viewer).
    pub fn float_shown(&self) -> Option<Item> {
        let item = self.current_item()?;
        // (the Music page is Recently played, owner 2026-12-12: no transport of its own, so the
        // pill shows there as on every page)
        (!self.expanded() && !self.viewer.shown).then_some(item)
    }

    /// The bottom padding scrolling pages keep clear for the floating player (AC-FP-6): its
    /// height + 32 px while it shows, else none.
    pub fn clearance(&self) -> f32 {
        let w = self.float_width();
        self.float_shown().map_or(0.0, |i| i.size().clearance_at(w))
    }

    /// The floating player's width: 420, or the content card's room in a narrow window.
    pub fn float_width(&self) -> f32 {
        let inset = lucidra_kit::float_player::INSET;
        lucidra_kit::float_player::width_for(self.content_width() - 2.0 * inset)
    }

    /// The floating player's left edge in the content card (px) at `corner`, `dx` px off it
    /// (a drag), kept within the card.
    pub fn float_left(&self, corner: lucidra_core::settings::Corner, dx: f32) -> f32 {
        use lucidra_kit::float_player as fp;
        let room = (self.content_width() - self.float_width() - 2.0 * fp::INSET).max(0.0);
        match fp::corner_x(corner == lucidra_core::settings::Corner::End) {
            iced::alignment::Horizontal::Right => {
                self.content_width() - self.float_width() - fp::INSET - (-dx).clamp(0.0, room)
            }
            _ => fp::INSET + dx.clamp(0.0, room),
        }
    }

    /// The content card's width (logical px): the window less the sidebar, the gutters and the rim.
    pub fn content_width(&self) -> f32 {
        use lucidra_kit::tokens::settings::GUTTER;
        let side = match self.settings.sidebar.collapsed {
            true => lucidra_kit::sidebar::RAIL,
            false => lucidra_kit::sidebar::WIDTH,
        };
        (self.window_size.width - side - 3.0 * GUTTER - 2.0 * crate::view::FRAME_RIM).max(0.0)
    }

    /// A message for the current media.
    fn current_msg(&mut self, msg: current::Msg) -> Task<Message> {
        use lucidra_kit::float_player::Press;
        use lucidra_kit::now_playing::Press as Np;
        let now = Instant::now();
        match msg {
            current::Msg::Press(press) => match (press, self.current_item()) {
                (_, None) => {}
                (Press::Previous, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::Previous));
                }
                (Press::Next, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::Next));
                }
                (Press::PlayPause, Some(Item::Song)) => {
                    return self.player_msg(player::Msg::Press(Np::PlayPause));
                }
                (Press::PlayPause, Some(Item::Video)) => {
                    return self.video_msg(video::Msg::PlayPause);
                }
                // ponytail: a film has no playlist yet (video spec out of scope 3): previous /
                // next are dimmed on its card; wire them with the Player's playlist.
                (Press::Previous | Press::Next, Some(Item::Video)) => {}
                (Press::Expand, Some(_)) => return self.expand(now),
                (Press::Stop, Some(_)) => return self.stop(now),
                (Press::Grab, Some(_)) => {
                    self.current.drag = Some(current::Drag {
                        from: None,
                        at: 0.0,
                    });
                }
            },
            current::Msg::Dragged(at) => {
                if let Some(d) = &mut self.current.drag {
                    d.from.get_or_insert(at.x);
                    d.at = at.x;
                }
            }
            current::Msg::Dropped => {
                if let Some(d) = self.current.drag.take() {
                    match d.moved() {
                        true => {
                            let corner = current::snap(d.at, self.content_width(), self.rtl());
                            if corner != self.settings.player.corner {
                                // (it settles from where it was let go: AC-ML-5 DOCK)
                                let from = self.float_left(self.settings.player.corner, d.dx())
                                    - self.float_left(corner, 0.0);
                                self.current.dock_from(from, now);
                                self.settings.player.corner = corner;
                                self.remember();
                            }
                        }
                        false => return self.expand(now),
                    }
                }
            }
            current::Msg::Toggle => match self.expanded() {
                true => return self.collapse(),
                false if self.current_item().is_some() => return self.expand(now),
                false => {}
            },
            current::Msg::Collapse => return self.collapse(),
            current::Msg::Panel => {
                self.settings.player.panel ^= true;
                self.current.show_chrome(now);
                self.remember();
            }
            current::Msg::Tab(tab) => self.current.tab = tab,
            current::Msg::Resume => {
                if let Some(toast) = self.current.toast.take() {
                    return self.resume(toast.what);
                }
            }
            current::Msg::Beat(at) => {
                let may_hide = self.song_may_hide();
                self.current.beat(at, may_hide);
            }
            current::Msg::Moved(at) => self.current.moved(at, now),
            current::Msg::Over(region, over) => {
                self.current.over.set(region, over);
                self.current.touch(now);
            }
            current::Msg::Held(down) => {
                self.current.pressed = down;
                self.current.touch(now);
            }
            current::Msg::Frame(at) => self.current.frame(at),
        }
        Task::none()
    }

    /// A menu, the info panel, the Up next panel or a context menu holds some chrome up.
    fn holds_chrome(&self) -> bool {
        self.ctx.is_some()
            || self.viewer.menu
            || self.settings.viewer.info
            || self.video.menu.is_some()
            || self.settings.player.panel
    }

    /// The song stage's chrome may hide by itself now.
    fn song_may_hide(&self) -> bool {
        self.song_expanded()
            && self.current.may_hide(
                self.settings.player.panel
                    || self.modal != Modal::None
                    || self.player.failure.is_some()
                    || self.ctx.is_some()
                    || lucidra_kit::focus::holding(),
                self.player.playing(),
            )
    }

    /// Expands the current media over the window (AC-FP-7).
    fn expand(&mut self, now: Instant) -> Task<Message> {
        self.current.drag = None;
        match self.current_item() {
            Some(Item::Song) => self.current.expand(now),
            Some(Item::Video) => return self.video_msg(video::Msg::Expand),
            None => {}
        }
        Task::none()
    }

    /// Collapses the expanded player back to the floating player (Back, ⌄, Esc).
    fn collapse(&mut self) -> Task<Message> {
        self.current.expanded = false;
        if self.video.covers() {
            return self.video_msg(video::Msg::Collapse);
        }
        Task::none()
    }

    /// × (AC-FP-4): stops what plays, remembers its place, removes the widget and its padding,
    /// and shows the Resume toast for 4 s.
    fn stop(&mut self, now: Instant) -> Task<Message> {
        let s = i18n::s();
        self.current.drag = None;
        self.current.expanded = false;
        let (title, at, what, task) = match self.current_item() {
            Some(Item::Song) => {
                let title = self
                    .player
                    .current()
                    .map(|t| t.title.clone())
                    .unwrap_or_default();
                let at = self.player.position;
                self.player.pause_now();
                let task = Task::none();
                self.settings.player.stopped = true;
                self.player.remember(&mut self.settings.player);
                self.remember();
                (title, at, current::Stopped::Song, task)
            }
            Some(Item::Video) => {
                let (title, at) = (self.video.title(), self.video.position);
                let path = self.video.path.clone().unwrap_or_default();
                let mini = self.video.mini;
                let task = self.video_msg(video::Msg::Close);
                (title, at, current::Stopped::Video(path, at, mini), task)
            }
            None => return Task::none(),
        };
        let time = lucidra_kit::scrubber::timecode(at as f32, at as f32);
        let words = s.fp_stopped;
        let label = words.replacen("{}", &title, 1).replacen("{}", &time, 1);
        self.current.toast = Some(current::Toast {
            label,
            what,
            since: now,
        });
        task
    }

    /// The toast's Resume: what × stopped plays again from where it was.
    fn resume(&mut self, what: current::Stopped) -> Task<Message> {
        match what {
            current::Stopped::Song => {
                self.settings.player.stopped = false;
                self.remember();
                if self.video.shown || self.player.playing() {
                    return Task::none();
                }
                self.player_msg(player::Msg::Press(
                    lucidra_kit::now_playing::Press::PlayPause,
                ))
            }
            current::Stopped::Video(path, at, mini) => {
                let quiet = self.stop_music();
                let left = self.close_viewer();
                self.video.viewport = self.window_size;
                let (task, fx) = self.video.open_at(path, Some(at), &mut self.settings);
                if fx.save {
                    self.remember();
                }
                // (back where it was stopped: the card stays a card, review nit)
                self.video.mini = mini;
                Task::batch([quiet, left, task.map(Message::Video)])
            }
        }
    }

    /// One media at a time (AC-FP-1): the music stops for a film; it does not resume after it.
    fn stop_music(&mut self) -> Task<Message> {
        if self.current_item() != Some(Item::Song) {
            return Task::none();
        }
        self.current.expanded = false;
        self.settings.player.stopped = true;
        self.player.pause_now();
        self.player.remember(&mut self.settings.player);
        self.remember();
        Task::none()
    }

    /// A message for the Viewer; a save it asks for is done here.
    /// The Viewer goes back to the library (leaving full screen, AC-UXF-3); nothing when it is not
    /// shown.
    fn close_viewer(&mut self) -> Task<Message> {
        match self.viewer.shown {
            true => self.viewer.close().map(Message::Viewer),
            false => Task::none(),
        }
    }

    /// Something other than the pointer keeps the Viewer's chrome up (AC-UXF-1): its info panel, a
    /// menu or dialog over it, keyboard focus on a chrome control.
    fn viewer_held(&self) -> bool {
        self.settings.viewer.info
            || self.ctx.is_some()
            || self.modal != Modal::None
            || lucidra_kit::focus::holding()
    }

    fn viewer_msg(&mut self, msg: viewer::Msg) -> Task<Message> {
        // Show in folder (the error card) and Copy path (the info panel) say how they went
        // (AC-UXF-7): the failure line, the Copied note
        match msg {
            viewer::Msg::ShowInFolder => {
                self.viewer.menu = false;
                return match self.viewer.current().cloned() {
                    Some(path) => Task::perform(
                        context::blocking(move || lucidra_platform::reveal::show_in_folder(&path)),
                        |r| {
                            let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                            Message::Ctx(context::Msg::Launched(false, r))
                        },
                    ),
                    None => Task::none(),
                };
            }
            viewer::Msg::CopyPath => {
                self.copied_at = Some(Instant::now());
                return match self.viewer.current() {
                    Some(path) => iced::clipboard::write(path.to_string_lossy().into_owned()),
                    None => Task::none(),
                };
            }
            _ => {}
        }
        let rtl = self.rtl();
        self.viewer.held = self.viewer_held();
        let (task, fx) = self.viewer.update(msg, &mut self.settings.viewer, rtl);
        if fx.save {
            self.remember();
        }
        task.map(Message::Viewer)
    }

    /// Opens `paths`: the first image in the Viewer, the music in the player (playing when
    /// `play` and no image was opened). `unknown`: a file of another type opens in the Viewer
    /// too (its "can't show .xyz" card: the command line), else it is ignored (a drop).
    pub fn open_paths(
        &mut self,
        paths: Vec<std::path::PathBuf>,
        play: bool,
        unknown: bool,
    ) -> Task<Message> {
        use lucidra_media::image::format::is_image;
        // a film opens the Player (the first one; AC-VIDEO-1); the rest as before
        // ponytail: a pick of films with images or music opens the first film alone (the
        // Player covers the window; music queued behind it would play over the film); open
        // the rest as the Viewer's list / the queue once the Player has a playlist.
        if let Some(film) = paths.iter().find(|p| lucidra_player::video::is_video(p)) {
            return self.open_video(film.clone());
        }
        let first_image = paths.iter().position(|p| is_image(p));
        let music: Vec<_> = paths
            .iter()
            .filter(|p| lucidra_player::tags::is_audio(p))
            .cloned()
            .collect();
        let shown = first_image
            .or_else(|| (unknown && music.is_empty()).then_some(0))
            .and_then(|i| paths.get(i).cloned());
        let mut tasks = Vec::new();
        // the newest open wins (breaker 3): music opened while a film is open closes the
        // Player (its place saved; one media at a time, AC-FP-1); an image opened over the
        // expanded Player collapses it into the floating card (it plays on under the Viewer,
        // §3.7) — never music over the film, never a Viewer behind it
        if self.video.shown && !music.is_empty() {
            tasks.push(self.video_msg(video::Msg::Close));
        } else if self.video.covers() && shown.is_some() {
            tasks.push(self.video_msg(video::Msg::Collapse));
        }
        if let Some(path) = shown.clone() {
            let size = self.window_size;
            tasks.push(self.viewer.open(path, size).map(Message::Viewer));
        }
        if !music.is_empty() {
            tasks.push(self.player_msg(player::Msg::Open(music, play && shown.is_none())));
        }
        Task::batch(tasks)
    }

    /// Paths another launch handed over (ADR 0015): the window comes to the front (out of the
    /// taskbar if minimised) and they open as `lucidra <path>` would open them on a cold start —
    /// a folder in the Viewer (its first image), files as [`State::open_paths`] opens them. A
    /// dialog or menu open over the page closes first (what opened must be seen).
    pub fn forwarded(&mut self, items: Vec<lucidra_platform::instance::Item>) -> Task<Message> {
        let mut tasks = Vec::new();
        // ponytail: no Wayland activation token is forwarded (ADR 0015), so the compositor may
        // only flag the window instead of raising it; send `XDG_ACTIVATION_TOKEN` along.
        if let Some(id) = self.window {
            tasks.push(window::minimize(id, false));
            tasks.push(window::gain_focus(id));
        }
        let Some(first) = items.first() else {
            return Task::batch(tasks);
        };
        self.ctx = None;
        if self.modal != Modal::None {
            tasks.push(self.step(Message::CloseModal));
        }
        if first.folder {
            if self.video.covers() {
                tasks.push(self.video_msg(video::Msg::Collapse));
            }
            let size = self.window_size;
            tasks.push(
                self.viewer
                    .open_folder(first.path.clone(), size)
                    .map(Message::Viewer),
            );
        } else {
            // ponytail: folders after the first file are left (the command line's rule: one
            // folder opens); open them as the Viewer's list when "Open with" on many needs it.
            let files: Vec<_> = items
                .into_iter()
                .filter(|i| !i.folder)
                .map(|i| i.path)
                .collect();
            tasks.push(self.open_paths(files, true, true));
        }
        Task::batch(tasks)
    }

    /// Opens a film, expanded (videos open the player by themselves, AC-FP-7): the music
    /// stops (one media at a time, AC-FP-1), the Viewer closes under it.
    pub fn open_video(&mut self, path: std::path::PathBuf) -> Task<Message> {
        let mut tasks = vec![self.stop_music()];
        self.current.toast = None;
        tasks.push(self.close_viewer());
        self.video.viewport = self.window_size;
        let (task, fx) = self.video.open(path, &mut self.settings);
        if fx.save {
            self.remember();
        }
        tasks.push(task.map(Message::Video));
        Task::batch(tasks)
    }

    /// A message for the Player; a save it asks for is done here.
    fn video_msg(&mut self, msg: video::Msg) -> Task<Message> {
        self.video.held = self.ctx.is_some() || lucidra_kit::focus::holding();
        let before = (self.settings.player.volume, self.settings.player.muted);
        let (task, fx) = self.video.update(msg, &mut self.settings);
        // the volume and mute are shared with music (AC-VIDEO-5): its engine follows at once
        if before != (self.settings.player.volume, self.settings.player.muted) {
            self.player.sync_volume(&self.settings.player);
        }
        if fx.save {
            self.remember();
        }
        task.map(Message::Video)
    }

    /// A message for the player; what it asks of the app (save, show an error) is done here.
    fn player_msg(&mut self, msg: player::Msg) -> Task<Message> {
        if let player::Msg::Press(lucidra_kit::now_playing::Press::RowMenu(i, [x, y], key)) = msg {
            let at = Point::new(x as f32, y as f32);
            return self.ctx_msg(context::Msg::Open(Place::QueueRow(i), at, key));
        }
        // music opened (or dropped) is the current media again after ×
        let opens = matches!(
            msg,
            player::Msg::Open(..)
                | player::Msg::PlayList(..)
                | player::Msg::Found(..)
                | player::Msg::DropDone
        );
        let (task, fx) = self.player.update(msg, &mut self.settings.player);
        if opens && !self.player.queue.is_empty() && self.settings.player.stopped {
            self.settings.player.stopped = false;
            self.current.toast = None;
            self.remember();
        }
        if fx.save {
            self.remember();
        }
        // an error must be seen: the song stage shows its card (songs stay in the pill
        // otherwise, AC-FP-7)
        if fx.go_music && self.player.failure.is_some() && !self.video.shown {
            self.current.expand(Instant::now());
        }
        task.map(Message::Player)
    }

    /// The library grid in the window's tree (a dialog over it keeps it; the Viewer and the Player
    /// replace it).
    pub fn shown_grid(&self) -> Option<Which> {
        if self.viewer.shown || self.expanded() {
            return None;
        }
        match self.route() {
            Route::Timeline => Some(Which::Timeline),
            Route::Folders => self.library.folder.map(Which::Folder),
            Route::Videos if !self.library.videos.order.is_empty() => Some(Which::Videos),
            _ => None,
        }
    }

    /// A new width of the card the Timeline's or the Videos page's grid sits in (a resize, the
    /// sidebar toggled) makes its tiles glide from the old layout to the new one (`LIST`); a new
    /// catalog, filter or layout is a plain change (the stagger's), and so is a grid that was not on
    /// screen. Called after every message.
    fn follow_reflow(&mut self, now: Instant) {
        let which = self
            .library_grid()
            .filter(|w| !matches!(w, Which::Folder(_)));
        let mode = self.shape_of(which);
        let seen = which.filter(|_| self.window_size.width > 0.0).map(|w| {
            let width = crate::view::library::grid_width(self.content_width(), true).floor();
            (
                w,
                self.library.generation,
                self.library.filter,
                mode,
                width as u32,
            )
        });
        let before = std::mem::replace(&mut self.grid_seen, seen);
        let (Some(before), Some(seen)) = (before, seen) else {
            self.reflow = None;
            return;
        };
        if (before.0, before.1, before.2, before.3) != (seen.0, seen.1, seen.2, seen.3)
            || before.4 == seen.4
        {
            return;
        }
        match self.reflow.as_mut().filter(|r| r.which == seen.0) {
            Some(r) => r.retarget(seen.4 as f32),
            None => {
                let from = self.library.layout(seen.0, before.4 as f32, mode);
                let r = crate::reflow::Reflow::start(seen.0, from, seen.4 as f32, now);
                // (reduced motion and the CPU renderer: no glide, nothing to draw)
                self.reflow = lucidra_kit::motion::Moving::moving(&r, now).then_some(r);
            }
        }
    }

    /// The library grid on screen (none while a dialog, the Viewer or the Player covers it).
    pub fn library_grid(&self) -> Option<Which> {
        if self.viewer.shown || self.expanded() || self.modal != Modal::None {
            return None;
        }
        match self.route() {
            Route::Timeline => Some(Which::Timeline),
            Route::Folders => self.library.folder.map(Which::Folder),
            Route::Videos if !self.library.videos.order.is_empty() => Some(Which::Videos),
            _ => None,
        }
    }

    /// All songs is on screen (the Music page's list, nothing covering it).
    pub(crate) fn songs_shown(&self) -> bool {
        self.route() == Route::Music
            && self.library.music_tab == crate::library::MusicTab::Songs
            && !self.viewer.shown
            && !self.expanded()
            && self.modal == Modal::None
            && self
                .library
                .catalog
                .as_ref()
                .is_some_and(|c| !c.songs.is_empty())
    }

    /// Asks for the thumbnails of the grid on screen, or the covers of All songs' rows on screen,
    /// when what is on screen changed (AC-LIB-6, AC-SC-1).
    fn want_thumbs(&mut self) {
        let which = self.library_grid();
        let songs = self.songs_shown().then_some((
            self.library.songs_scroll.0 as u32,
            self.window_size.height as u32,
        ));
        let (y, h, w) = which
            .and_then(|w| self.library.scroll.get(&w).copied())
            .unwrap_or((0.0, 0.0, 0.0));
        let key = (
            which,
            self.library.generation,
            y as u32,
            h as u32,
            w as u32,
            self.library.filter as u64 * 2 + self.settings.library.layout as u64,
            self.shape_of(which).zoom,
            songs,
        );
        if self.wanted == Some(key) {
            return;
        }
        self.wanted = Some(key);
        if songs.is_some() {
            self.library
                .want_songs(self.clearance().max(24.0), self.window_size.height);
            return;
        }
        let fallback = self.grid_area().width;
        let shape = self.shape_of(which);
        self.library.want(which, shape, fallback);
    }

    /// A library grid's area until the grid reports its own: the window's width less the sidebar
    /// and the gutters, and the window's height (no smaller than the grid's).
    // ponytail: one estimate for the Timeline and a folder (the folder's is narrower, its tree
    // aside) and the sidebar counted as open; the grid's own report (iced's, while its content
    // overflows) replaces it; measure the real areas if a folder ever asks too few thumbnails.
    pub(crate) fn grid_area(&self) -> Size {
        Size::new(
            crate::view::library::grid_width(
                self.window_size.width - lucidra_kit::sidebar::WIDTH - 3.0 * 12.0 - 2.0,
                true,
            ),
            self.window_size.height,
        )
    }

    /// A message for the library; what it asks of the app (open, save) is done here.
    /// The indexing line follows the library's progress: it appears with the first scan event,
    /// its bar glides to each new share, and the line fades out when the scan is idle.
    pub fn sync_indexing(&mut self) {
        let now = self.now;
        match self.library.progress.clone() {
            Some(p) => {
                self.index_share.set([p.share()], now);
                match self.indexing.on() {
                    true => self.indexing.refresh(p),
                    false => self.indexing.show(p, now),
                }
            }
            None if self.indexing.on() => self.indexing.hide(now),
            None => {}
        }
    }

    fn library_msg(&mut self, msg: library::Msg) -> Task<Message> {
        // (a year card's cover opens nothing: it zooms to that year's months)
        if let library::Msg::Open(item, _, library::From::Cover) = msg {
            return match self
                .library_grid()
                .and_then(|w| self.library.year_of(w, item))
            {
                Some(year) => self.zoom(crate::zoom::Msg::Into(year)),
                None => Task::none(),
            };
        }
        let before = (self.library.filter, self.settings.library.layout);
        let (task, mut fx) = self.library.update(msg, &mut self.settings.library);
        // (a filter or a layout change: the tiles enter again, one after another)
        if before != (self.library.filter, self.settings.library.layout) {
            self.library.stagger.restart(self.now);
        }
        if fx.save {
            self.remember();
        }
        self.sync_indexing();
        let task = task.map(Message::Library);
        let open = match fx.open {
            Some(library::Open::Photos(files, at)) => {
                let size = self.window_size;
                let cover = fx.cover.take();
                self.viewer
                    .open_list(files, at, size, cover)
                    .map(Message::Viewer)
            }
            Some(library::Open::Video(path)) => self.open_video(path),
            // (a film closes first, one media at a time, AC-FP-1; the list replaces the queue,
            // AC-UXF-6)
            Some(library::Open::Music(paths)) => {
                let mut tasks = Vec::new();
                if self.video.shown {
                    tasks.push(self.video_msg(video::Msg::Close));
                }
                tasks.push(self.player_msg(player::Msg::PlayList(paths)));
                Task::batch(tasks)
            }
            None => Task::none(),
        };
        Task::batch([task, open])
    }

    fn step(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Ctx(m) => return self.ctx_msg(m),
            // one Esc closes one thing: an open menu (its submenu first) before anything else
            Message::Escape | Message::EscapeCaptured if self.ctx.is_some() => {
                match self.ctx.as_mut().and_then(|m| m.sub.take()) {
                    Some(_) => {}
                    // (dismissed: it fades out)
                    None => {
                        if let Some(m) = self.ctx.take() {
                            self.fades.dismiss(m);
                        }
                    }
                }
            }
            // (only while its own confirm is open: a second click on the closing dialog, or a
            // late message, removes nothing twice)
            Message::RemoveFolderConfirmed(id) if !matches!(self.modal, Modal::RemoveFolder(open, _) if open == id) =>
                {}
            Message::RemoveFolderConfirmed(id) => {
                let task = self.close_modal();
                return Task::batch([task, self.library_msg(library::Msg::Remove(id))]);
            }
            Message::CopyKey => {
                if self.viewer.shown && !self.video.covers() && self.modal == Modal::None {
                    return self.copy_image();
                }
            }
            Message::PlayRecent(i) => {
                // (the file is looked for off the UI thread; one that is gone is not queued)
                if let Some(r) = self.settings.player.recent.get(i) {
                    let path = std::path::PathBuf::from(&r.path);
                    return self.open_paths(vec![path], true, false);
                }
            }
            Message::Forwarded(items) => return self.forwarded(items),
            Message::AskRemoveFolder(id) => {
                let back = match self.modal {
                    Modal::Settings(page) => Some(page),
                    _ => None,
                };
                self.modal = Modal::RemoveFolder(id, back);
            }
            Message::Go(to) => self.go(to),
            // the expanded player's Back collapses it to the floating player (AC-FP-9)
            Message::Back if self.expanded() && self.modal == Modal::None => {
                return self.collapse();
            }
            Message::Back if self.viewer.shown && self.modal == Modal::None => {
                return self.close_viewer();
            }
            Message::Back => {
                if self.history.back() {
                    self.nav_back = true;
                    self.arrived();
                }
            }
            Message::MouseNav(back) => {
                if self.viewer.shown && !self.video.covers() && self.modal == Modal::None {
                    let go = if back {
                        viewer::Go::Previous
                    } else {
                        viewer::Go::Next
                    };
                    return self.viewer_msg(viewer::Msg::Go(go));
                }
                return self.step(if back {
                    Message::Back
                } else {
                    Message::Forward
                });
            }
            // (the history behind the Viewer stays as it is; a film over it is not the Viewer)
            Message::Forward if self.viewer.shown && !self.video.covers() => {}
            Message::Forward => {
                if self.history.forward() {
                    self.arrived();
                }
            }
            Message::ArrowKey(left) => {
                // as seen: the back button is at the left in LTR, at the right in RTL
                let back = left != self.rtl();
                return self.step(if back {
                    Message::Back
                } else {
                    Message::Forward
                });
            }
            Message::ToggleSidebar => {
                self.settings.sidebar.collapsed ^= true;
                self.side.set(!self.settings.sidebar.collapsed, self.now);
                self.remember();
            }
            Message::ToggleGroup(g) => {
                let closed = &mut self.settings.sidebar.closed_groups;
                match closed.iter().position(|c| c == g.id()) {
                    Some(i) => {
                        closed.remove(i);
                    }
                    None => closed.push(g.id().to_string()),
                }
                let open = self.group_open(g);
                self.group_x[g.index()].set(open, self.now);
                self.remember();
            }
            Message::OpenSettings => {
                let was_open = !matches!(self.modal, Modal::None);
                if matches!(self.modal, Modal::Settings(_)) {
                    // open already: Ctrl+, goes to its search
                    return iced::widget::operation::focus(SETTINGS_SEARCH_ID);
                }
                self.modal = Modal::Settings(SettingsPage::Appearance);
                self.find.clear();
                self.mark = None;
                if !was_open {
                    return self.remember_focus();
                }
            }
            Message::SettingsPage(p) => {
                self.modal = Modal::Settings(p);
                self.mark = None;
                return to_top();
            }
            Message::SettingsSearch(query) => {
                if matches!(self.modal, Modal::Settings(_)) {
                    self.find.typed(query);
                }
            }
            Message::SearchMove(by) => {
                if matches!(self.modal, Modal::Settings(_)) && self.find.open() {
                    self.find.step(by);
                } else if self.modal == Modal::None
                    && self.current_item() == Some(Item::Song)
                    && !self.viewer.shown
                {
                    // (↑ / ↓ with no search open: the queue's cursor or the volume)
                    let key = if by < 0 {
                        PlayerKey::Up
                    } else {
                        PlayerKey::Down
                    };
                    return self.player_msg(player::Msg::Key(key));
                }
            }
            Message::SettingsSearchGo => {
                if let Some(hit) = self.find.open().then(|| self.find.hit(self.find.at)) {
                    return hit.map_or(Task::none(), |e| self.open_hit(e));
                }
            }
            Message::SettingsSearchPick(i) => {
                if let Some(e) = self.find.hit(i) {
                    return self.open_hit(e);
                }
            }
            Message::CopiedTick(now) => {
                if self
                    .copied_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= COPIED_FOR)
                {
                    self.copied_at = None;
                }
            }
            Message::MarkTick(now) => {
                if let Some((_, since)) = self.mark
                    && now.duration_since(since) >= settings_search::MARK
                {
                    // (it fades back, and goes once it has)
                    self.fade_mark(false, now);
                    if !self.mark_fade.moving(now) {
                        self.mark = None;
                    }
                }
            }
            Message::ToggleShortcuts => match self.modal {
                Modal::Shortcuts => return self.close_modal(),
                Modal::None => {
                    self.modal = Modal::Shortcuts;
                    return self.remember_focus();
                }
                Modal::Settings(_) => self.modal = Modal::Shortcuts,
                Modal::RemoveFolder(..) => {}
            },
            Message::CloseModal => return self.close_modal(),
            // Esc (AC-FP-9): the Player's own order (a menu, the resume card, full screen), then
            // the Up next panel, then the expanded player collapses to the floating player
            // Esc during a drag of the floating player: it goes back to its corner (review)
            Message::Escape if self.current.drag.is_some() => self.current.drag = None,
            Message::Escape if self.modal == Modal::None && self.video.covers() => {
                if !self.video.escape_inside() && self.settings.player.panel {
                    self.settings.player.panel = false;
                    self.remember();
                    return Task::none();
                }
                let (task, fx) = self.video.escape(&mut self.settings);
                if fx.save {
                    self.remember();
                }
                return task.map(Message::Video);
            }
            Message::Escape if self.modal == Modal::None && self.song_expanded() => {
                if self.settings.player.panel {
                    self.settings.player.panel = false;
                    self.remember();
                } else {
                    return self.collapse();
                }
            }
            Message::Escape if self.modal == Modal::None && self.viewer.shown => {
                let (task, fx) = self.viewer.escape(&mut self.settings.viewer);
                if fx.save {
                    self.remember();
                }
                return task.map(Message::Viewer);
            }
            Message::Escape if self.modal == Modal::None && self.player.focus.is_some() => {
                self.player.focus = None;
            }
            Message::Escape => {
                if matches!(self.modal, Modal::Settings(_)) && self.find.open() {
                    self.find.clear();
                } else if self.modal != Modal::None {
                    return self.close_modal();
                }
            }
            // (the Settings search field let go of the focus: Esc clears the results and the field
            // keeps the caret; with nothing typed it closes the dialog, as a free Esc)
            Message::EscapeCaptured => {
                if matches!(self.modal, Modal::Settings(_)) {
                    if self.find.open() {
                        self.find.clear();
                        return iced::widget::operation::focus(SETTINGS_SEARCH_ID);
                    }
                    return self.close_modal();
                }
            }
            // ponytail: Ctrl+K has nothing to focus while the search pill is hidden (AC-UXF-7)
            Message::FocusSearch => {}
            Message::Search(text) => self.search = text,
            Message::Mode(m) => {
                self.settings.appearance.mode = m;
                self.remember();
            }
            Message::LightTheme(id) => {
                self.settings.appearance.light_theme = id.to_string();
                self.remember();
            }
            Message::DarkTheme(id) => {
                self.settings.appearance.dark_theme = id.to_string();
                self.remember();
            }
            Message::Language(lang) => {
                self.settings.appearance.language = lang.code().to_string();
                i18n::set(self.lang());
                self.find.refresh();
                self.video.relabel();
                self.remember();
            }
            Message::ReduceMotion(on) => {
                self.settings.appearance.reduce_motion = on;
                self.remember();
            }
            Message::Density(d) => {
                self.settings.appearance.density = d;
                self.remember();
            }
            Message::OsTheme(mode) => {
                self.os_dark = match mode {
                    iced::theme::Mode::Dark => Some(true),
                    iced::theme::Mode::Light => Some(false),
                    iced::theme::Mode::None => None,
                };
            }
            Message::Chrome(event) => return self.chrome(event, Instant::now()),
            Message::Warm(step) => {
                let busy = self.viewer.shown || self.video.covers();
                return self.warm.step(step, busy).map(Message::Warm);
            }
            Message::Opened(id) => {
                self.window = Some(id);
                if let Some((data, cache)) = self.library_paths.take() {
                    self.library.start(data, cache, &self.settings.library);
                }
                self.video.opened_window(id);
                return Task::batch([
                    crate::warm::later(crate::warm::AFTER, crate::warm::Step::Start)
                        .map(Message::Warm),
                    snap::install(id),
                    self.viewer.opened_window(id).map(Message::Viewer),
                    window::scale_factor(id).map(Message::Scale),
                    window::monitor_size(id).map(Message::MonitorSize),
                ]);
            }
            // (the whole factor: the OS's is what is left of it after the interface size's)
            Message::Scale(f) if f.is_finite() && f > 0.0 => {
                self.os_scale = f / self.scale_factor();
                return self.rescaled();
            }
            Message::Scale(_) => {}
            Message::Rescaled(f) if f.is_finite() && f > 0.0 => {
                self.os_scale = f;
                return Task::batch([self.rescaled(), self.ask_monitor()]);
            }
            Message::Rescaled(_) => {}
            Message::MonitorSize(Some(size)) => {
                let before = self.ui_percent();
                self.screen = Some(lucidra_core::scale::os_logical(
                    (size.width, size.height),
                    before,
                ));
                return self.interface_changed(before);
            }
            Message::MonitorSize(None) => {}
            Message::InterfaceSize(size) => {
                let before = self.ui_percent();
                self.settings.appearance.interface_size = size;
                self.remember();
                return self.interface_changed(before);
            }
            Message::ReduceTransparency(on) => {
                self.settings.appearance.reduce_transparency = on;
                self.apply();
                self.remember();
            }
            // (a click on the style already shown, with nothing chosen yet, changes nothing: it
            // must not turn the theme's own default into a saved choice)
            Message::Glass(style)
                if self.settings.appearance.glass.is_none() && style == self.glass_style() => {}
            Message::Glass(style) => {
                self.settings.appearance.glass = Some(style);
                self.apply();
                self.remember();
            }
            Message::Focus(on) => {
                self.focused = on;
                // (minimised or not: the film's pictures are held back while nobody sees them)
                match (on, self.window) {
                    (true, _) => self.video.set_hidden(false),
                    (false, Some(id)) => {
                        return window::is_minimized(id)
                            .map(|m| Message::Minimised(m.unwrap_or(false)));
                    }
                    (false, None) => {}
                }
            }
            Message::Minimised(hidden) => {
                self.video.set_hidden(hidden);
            }
            Message::SnapHot(hot) => self.maximise_hot = hot,
            Message::WindowMoved(p) => {
                // (iced divides the position by the interface size too: remembered in the OS's)
                let k = self.scale_factor();
                if !self.settings.window.maximized {
                    self.settings.window.x = Some((p.x * k).round() as i32);
                    self.settings.window.y = Some((p.y * k).round() as i32);
                    self.remember();
                }
                // another monitor may have another size (Auto): ask (an event, not a poll)
                return self.ask_monitor();
            }
            Message::WindowResized(id, size) => {
                self.window_size = size;
                // (a grid that now fits its area is not reported again by iced)
                self.library.resized(self.grid_area());
                let _ = self
                    .video
                    .update(video::Msg::Viewport(size), &mut self.settings);
                return window::is_maximized(id).map(move |m| Message::Maximized(size, m));
            }
            Message::Maximized(size, maximized) => {
                let w = &mut self.settings.window;
                // a maximised window keeps the size it returns to
                if !maximized {
                    let k = self
                        .settings
                        .appearance
                        .interface_size
                        .percent(self.screen, self.settings.appearance.auto_percent)
                        as f32
                        / 100.0;
                    w.width = size.width * k;
                    w.height = size.height * k;
                }
                w.maximized = maximized;
                self.remember();
            }
            Message::CloseRequested(id) => return self.close(id),
            Message::FocusedBefore(id) => self.focus_before = Some(id),
            Message::Player(msg) => return self.player_msg(msg),
            Message::PlayerKey(key) => {
                // (a key on the song stage restarts its chrome's idle clock)
                self.current.touch(Instant::now());
                // (the Viewer's and the expanded Player's keys take ← → Space while they are
                // shown; after × nothing is current and the keys do nothing, AC-FP-10)
                if self.modal != Modal::None || self.viewer.shown || self.video.covers() {
                    return Task::none();
                }
                match self.current_item() {
                    Some(Item::Song) => return self.player_msg(player::Msg::Key(key)),
                    // a film in the floating card: play / pause, ±10 s, mute
                    Some(Item::Video) => {
                        let k = match key {
                            PlayerKey::PlayPause => video::Key::PlayPause,
                            PlayerKey::SeekBack => video::Key::Jump { forward: false },
                            PlayerKey::SeekForward => video::Key::Jump { forward: true },
                            PlayerKey::Mute => video::Key::Mute,
                            _ => return Task::none(),
                        };
                        return self.video_msg(video::Msg::Key(k));
                    }
                    None => {}
                }
            }
            Message::Viewer(msg) => {
                // a dialog over the Viewer keeps its keys from it
                if self.modal != Modal::None && matches!(msg, viewer::Msg::Key(_)) {
                    return Task::none();
                }
                return self.viewer_msg(msg);
            }
            Message::Video(msg) => {
                // a dialog over the Player keeps its keys from it
                if self.modal != Modal::None && matches!(msg, video::Msg::Key(_)) {
                    return Task::none();
                }
                return self.video_msg(msg);
            }
            Message::Zoom(msg) => return self.zoom(msg),
            Message::Held(m) => lucidra_kit::wrap::set_held(m),
            Message::Library(msg) => return self.library_msg(msg),
            Message::Current(msg) => {
                // (a dialog keeps the page's keys; its own presses still act)
                if self.modal != Modal::None && matches!(msg, current::Msg::Toggle) {
                    return Task::none();
                }
                return self.current_msg(msg);
            }
            Message::ViewerLoop(on) => {
                self.settings.viewer.loop_ends = on;
                self.remember();
            }
            Message::Hwdec(on) => {
                self.settings.player.hwdec = on;
                self.video.set_hwdec(on);
                self.remember();
            }
            Message::Open => return pick_media(),
            Message::Picked(paths) => return self.open_paths(paths, true, false),
            Message::DropOver(on) => {
                match (on, self.drop_over.on()) {
                    (true, false) => self.drop_over.show((), self.now),
                    (false, true) => self.drop_over.hide(self.now),
                    _ => {}
                }
                return Task::none();
            }
            Message::Dropped(path) => {
                self.drop_over.hide(self.now);
                // a subtitle on the Player is added (AC-VIDEO-7); a film opens it
                if self.video.covers() && lucidra_player::video::is_subtitle(&path) {
                    self.video.add_subtitle(&path);
                    return Task::none();
                }
                if lucidra_player::video::is_video(&path) {
                    return self.open_video(path);
                }
                if lucidra_media::image::format::is_image(&path) {
                    return self.open_paths(vec![path], false, false);
                }
                // on a library page, a folder (anything that is not media) becomes a library
                // folder (AC-LIB-1; the library checks it is one, off this thread)
                if matches!(self.route(), Route::Timeline | Route::Folders)
                    && !self.expanded()
                    && !self.viewer.shown
                    && !lucidra_player::tags::is_audio(&path)
                {
                    return self.library_msg(library::Msg::Add(path));
                }
                // music dropped on a film: the Player closes first (breaker 3: no double audio)
                let mut tasks = Vec::new();
                if self.video.shown && lucidra_player::tags::is_audio(&path) {
                    tasks.push(self.video_msg(video::Msg::Close));
                }
                tasks.push(self.player_msg(player::Msg::Dropped(path)));
                return Task::batch(tasks);
            }
            Message::LookShot(ticket, shot, at) => {
                if self.look_fade.arrive(ticket, shot, at) {
                    self.look_fade.settle(self.live_look());
                }
            }
            Message::Tick(now) => {
                // (each animation's own state steps by the one clock, only if it moves)
                self.fades.tick(now);
                self.pages.prune(now);
                self.viewer.prune_slide(now);
                self.notes.prune(now);
                self.body.prune(now);
                self.videos_body.prune(now);
                self.stage.prune(now);
                if self
                    .reflow
                    .as_ref()
                    .is_some_and(|r| !lucidra_kit::motion::Moving::moving(r, now))
                {
                    self.reflow = None;
                }
                self.drop_over.prune(now);
                self.look_fade.prune(now);
                if self.look_fade.expire(now) {
                    self.look_fade.settle(self.live_look());
                }
                self.settings_pages.prune(now);
                self.settings_find.prune(now);
                self.indexing.prune(now);
                self.library.prune_tree(now);
                self.player.prune_art(now);
                self.player.list.prune(now);
                self.current.exit.prune(now);
                let mut tasks = Vec::new();
                if self.viewer.gliding() {
                    tasks.push(self.update(Message::Viewer(viewer::Msg::Frame(now))));
                }
                if self.library.fading() {
                    tasks.push(self.update(Message::Library(library::Msg::Frame(now))));
                }
                if self.current.moving() {
                    tasks.push(self.update(Message::Current(current::Msg::Frame(now))));
                }
                return Task::batch(tasks);
            }
            Message::Frame => {
                if let Some(start) = self.measure.take() {
                    println!(
                        "PERF first_frame_ms={:.1}",
                        start.elapsed().as_secs_f64() * 1e3
                    );
                    return iced::exit();
                }
            }
        }
        Task::none()
    }

    /// Saves what is pending (at most a second), then closes the window and exits.
    fn close(&mut self, id: window::Id) -> Task<Message> {
        // first: a launch from here on is not told "OK" and lost (it starts on its own)
        if let Some(primary) = &self.primary {
            primary.stop();
        }
        // where the queue and the film are, then everything pending, saved
        self.player.remember(&mut self.settings.player);
        self.video.remember(&mut self.settings);
        self.remember();
        if let Some(saver) = &self.saver {
            saver.flush(Duration::from_secs(1));
        }
        window::close(id).chain(iced::exit())
    }

    /// The title bar and the resize edges (ADR 0009). A press on the bar's free space drags the
    /// window (the OS's move: snapping to screen edges and Win+arrows stay the OS's); a second
    /// press within `DOUBLE_CLICK` maximises or restores instead. Edges resize through the OS
    /// (`drag_resize`: Win32 sizing, Wayland's xdg resize request, X11 _NET_WM_MOVERESIZE).
    fn chrome(&mut self, event: Chrome, now: Instant) -> Task<Message> {
        let press = match event {
            Chrome::Caption(Caption::Drag) => match is_double_click(self.last_bar_press, now) {
                true => {
                    self.last_bar_press = None;
                    WindowAct::ToggleMaximise
                }
                false => {
                    self.last_bar_press = Some(now);
                    WindowAct::Drag
                }
            },
            Chrome::Caption(Caption::Minimise) => WindowAct::Minimise,
            Chrome::Caption(Caption::Maximise) => WindowAct::ToggleMaximise,
            Chrome::Caption(Caption::Close) => WindowAct::Close,
            Chrome::Resize(_) if self.settings.window.maximized => return Task::none(),
            Chrome::Resize(direction) => WindowAct::Resize(direction),
        };
        match (press, self.window) {
            (WindowAct::Close, Some(id)) => self.close(id),
            (act, Some(id)) => act.on(id),
            // (no Opened event seen yet: ask iced for the window)
            (act, None) => window::oldest().and_then(move |id| match act {
                WindowAct::Close => window::close(id).chain(iced::exit()),
                act => act.on(id),
            }),
        }
    }

    /// The mark fades in (`on`) or back out (`CROSSFADE`; at once on the CPU renderer).
    fn fade_mark(&mut self, on: bool, now: Instant) {
        let pace = lucidra_kit::motion::CROSSFADE_PACE;
        match lucidra_kit::fade::cpu() {
            true => self.mark_fade = lucidra_kit::motion::Shown::at_rest(pace, on, now),
            false if on => self.mark_fade = lucidra_kit::motion::Shown::opening(pace, now),
            false => self.mark_fade.close(now),
        }
    }

    /// A search hit: its page, the row marked for a moment, scrolled to it; the query stays
    /// (AC-UXF-7: only the clear button, Esc or closing the dialog wipe it).
    fn open_hit(&mut self, e: &'static Entry) -> Task<Message> {
        self.modal = Modal::Settings(e.page);
        self.mark = (e.spot != Spot::Page).then(|| (e.spot, Instant::now()));
        self.fade_mark(self.mark.is_some(), self.now);
        iced::widget::operation::snap_to(
            SETTINGS_PAGE_ID,
            iced::widget::operation::RelativeOffset {
                x: 0.0,
                y: e.spot.at(),
            },
        )
    }

    /// Notes what has the keyboard focus (a dialog opened over it).
    fn remember_focus(&mut self) -> Task<Message> {
        self.focus_before = None;
        iced::advanced::widget::operate(iced::advanced::widget::operation::focusable::find_focused())
            .map(Message::FocusedBefore)
    }

    /// Closes the dialog; the focus goes back where it was.
    /// The right-click menus (`context.rs`): open, move, pick, close.
    fn ctx_msg(&mut self, msg: context::Msg) -> Task<Message> {
        use lucidra_kit::context_menu::Key;
        let s = i18n::s();
        match msg {
            context::Msg::Open(place, at, keyboard) => {
                // (a dialog keeps the page's menus shut; the text fields in it have theirs)
                let in_dialog = matches!(place, Place::Text(Field::SettingsSearch, _));
                if self.modal != Modal::None && !in_dialog {
                    return Task::none();
                }
                // AC-CTX-3: the target follows the selection; outside selection mode a
                // right-click acts on that one item and changes no mode
                // ponytail: no selection mode yet (SEL); the selection's own menu comes with it.
                let rows = context::rows(&place, self);
                self.ctx =
                    (!rows.is_empty()).then(|| context::Menu::new(place, at, rows, keyboard));
            }
            context::Msg::KeyOpen => {
                if self.modal != Modal::None {
                    return Task::none();
                }
                let place = match () {
                    _ if self.video.covers() => Some(Place::VideoStage),
                    _ if self.viewer.shown && !self.viewer.files.is_empty() => {
                        match self.viewer.slot().is_some_and(|s| s.error.is_some()) {
                            true => Some(Place::ViewerError),
                            false => Some(Place::ViewerImage),
                        }
                    }
                    _ => None,
                };
                if let Some(place) = place {
                    let w = self.window_size;
                    let at = Point::new(w.width / 2.0, w.height / 2.0);
                    let rows = context::rows(&place, self);
                    self.ctx =
                        (!rows.is_empty()).then(|| context::Menu::new(place, at, rows, true));
                }
            }
            context::Msg::Hover(i) => {
                if let Some(m) = self.ctx.as_mut() {
                    let sub = m
                        .rows
                        .get(i)
                        .filter(|r| r.enabled)
                        .and_then(|r| context::Sub::of(r.action));
                    // ponytail: the submenu opens as the pointer comes onto its row, with no
                    // 200 ms hover intent; add the intent (a deadline checked on pointer moves).
                    m.sub = sub.map(|sub| context::SubMenu {
                        parent: i,
                        sub,
                        focus: None,
                    });
                }
            }
            context::Msg::Pick(i) => {
                let Some(m) = self.ctx.as_ref() else {
                    return Task::none();
                };
                let Some(row) = m.rows.get(i).copied().filter(|r| r.enabled) else {
                    return Task::none();
                };
                if let Some(sub) = context::Sub::of(row.action) {
                    let m = self.ctx.as_mut().expect("checked");
                    let keyboard = m.focus.is_some();
                    m.sub = Some(context::SubMenu {
                        parent: i,
                        sub,
                        focus: keyboard.then_some(0),
                    });
                    return Task::none();
                }
                // the menu closes at once: the action's result shows immediately (motion.md)
                let place = self.ctx.take().expect("checked").place;
                return self.ctx_act(place, row.action);
            }
            context::Msg::Choose(choice) => {
                self.ctx = None;
                return match choice {
                    Choice::Speed(x) => self.video_msg(video::Msg::Speed(x)),
                    Choice::Audio(id) => self.video_msg(video::Msg::Audio(Some(id))),
                    Choice::Subtitle(id) => self.video_msg(video::Msg::Subtitle(id)),
                    Choice::LoadSubtitle => self.video_msg(video::Msg::LoadSubtitle),
                };
            }
            context::Msg::Key(k) => {
                let Some(m) = self.ctx.as_ref() else {
                    return Task::none();
                };
                // an open submenu the keyboard is in takes the keys first
                if let Some(sub) = m.sub.filter(|sub| sub.focus.is_some()) {
                    let rows = context::sub_rows(sub.sub, self, s);
                    let n = rows.len().max(1);
                    let f = sub.focus.unwrap_or(0);
                    let choice = rows.get(f).map(|r| r.2);
                    let focus = match k {
                        Key::Up => (f + n - 1) % n,
                        Key::Down => (f + 1) % n,
                        Key::Home => 0,
                        Key::End => n - 1,
                        Key::Letter(_) => f,
                        Key::Out => {
                            if let Some(m) = self.ctx.as_mut() {
                                m.sub = None;
                            }
                            return Task::none();
                        }
                        Key::Activate | Key::Into => {
                            return match choice {
                                Some(c) => self.ctx_msg(context::Msg::Choose(c)),
                                None => Task::none(),
                            };
                        }
                    };
                    if let Some(sub) = self.ctx.as_mut().and_then(|m| m.sub.as_mut()) {
                        sub.focus = Some(focus);
                    }
                    return Task::none();
                }
                let m = self.ctx.as_mut().expect("checked");
                match k {
                    Key::Up => m.step(-1),
                    Key::Down => m.step(1),
                    Key::Home => m.focus = (!m.rows.is_empty()).then_some(0),
                    Key::End => m.focus = m.rows.len().checked_sub(1),
                    Key::Out => m.sub = None,
                    Key::Into | Key::Activate => {
                        let submenu = m
                            .focus
                            .and_then(|f| m.rows.get(f))
                            .map(|r| context::Sub::of(r.action).is_some());
                        if let (Some(f), Some(sub)) = (m.focus, submenu)
                            && (sub || k == Key::Activate)
                        {
                            return self.ctx_msg(context::Msg::Pick(f));
                        }
                    }
                    Key::Letter(c) => {
                        let labels: Vec<&str> = (m.rows.iter())
                            .map(|r| context::vocab(r.action, s).label)
                            .collect();
                        m.typed(c, Instant::now(), &labels);
                    }
                }
            }
            // (dismissed by a press outside: it fades out)
            context::Msg::Close => {
                if let Some(m) = self.ctx.take() {
                    self.fades.dismiss(m);
                }
            }
            context::Msg::Launched(open, Err(why)) => {
                self.ctx_failed = Some(context::Failed {
                    open,
                    why,
                    copy: false,
                });
            }
            context::Msg::Copied(Err(_)) => self.ctx_failed = Some(context::Failed::copy()),
            context::Msg::Copied(Ok(_)) => self.copied_at = Some(Instant::now()),
            context::Msg::Launched(_, Ok(())) | context::Msg::Nothing => {}
            context::Msg::DismissFailure => self.ctx_failed = None,
        }
        Task::none()
    }

    /// Does what a picked row says, on what the menu was opened on.
    fn ctx_act(&mut self, place: Place, action: Action) -> Task<Message> {
        use lucidra_kit::float_player::Press as Fp;
        use lucidra_kit::now_playing::Press as Np;
        let file = |path: Option<std::path::PathBuf>, open: bool| -> Task<Message> {
            let Some(path) = path else {
                return Task::none();
            };
            Task::perform(
                context::blocking(move || match open {
                    true => lucidra_platform::reveal::open_default(&path),
                    false => lucidra_platform::reveal::show_in_folder(&path),
                }),
                // (the menu closed at the pick: the result never touches a menu opened since)
                move |r| {
                    let r = r.unwrap_or(Err(lucidra_platform::reveal::Failure::Failed));
                    Message::Ctx(context::Msg::Launched(open, r))
                },
            )
        };
        match (place, action) {
            // the Player's picture
            (Place::VideoStage, Action::Play | Action::Pause) => {
                self.video_msg(video::Msg::PlayPause)
            }
            (Place::VideoStage, Action::FullScreen) => self.video_msg(video::Msg::Fullscreen),
            (Place::VideoStage, Action::OpenFile) => pick_media(),
            // the Viewer
            (Place::ViewerImage, Action::ActualSize) => {
                self.viewer_msg(viewer::Msg::Zoom(viewer::zoom::Mode::Scale(1.0)))
            }
            (Place::ViewerImage, Action::Fit) => {
                self.viewer_msg(viewer::Msg::Zoom(viewer::zoom::Mode::Fit))
            }
            (Place::ViewerImage, Action::FullScreen) => self.viewer_msg(viewer::Msg::Fullscreen),
            (Place::ViewerImage, Action::Info) => self.viewer_msg(viewer::Msg::Info),
            (Place::ViewerImage, Action::HideControls) => self.viewer_msg(viewer::Msg::Zen),
            (Place::ViewerImage | Place::ViewerError, Action::ShowInFolder) => {
                file(self.viewer.current().cloned(), false)
            }
            (Place::ViewerImage, Action::OpenWith) => file(self.viewer.current().cloned(), true),
            (Place::ViewerImage, Action::CopyImage) => self.copy_image(),
            // a library tile
            (Place::Tile { item, id, from }, Action::Open | Action::Play) => {
                self.library_msg(library::Msg::Open(item, id, from))
            }
            (Place::Tile { item, id, .. }, Action::Copy) => {
                // ponytail: one tile (no selection yet); Copy acts on the selection with SEL
                let path = self.library.catalog.as_ref().and_then(|c| {
                    let i = match c.items.get(item as usize) {
                        Some(it) if it.id == id => item,
                        _ => c.items.iter().position(|it| it.id == id)? as u32,
                    };
                    c.path(i)
                });
                match path {
                    Some(p) => copy(lucidra_platform::clipboard::Content::Files(vec![p])),
                    None => Task::none(),
                }
            }
            (Place::Tile { item, id, .. }, Action::ShowInFolder | Action::OpenWith) => {
                // (the item found again by its id: a catalog may have come in between)
                let path = self.library.catalog.as_ref().and_then(|c| {
                    let i = match c.items.get(item as usize) {
                        Some(it) if it.id == id => item,
                        _ => c.items.iter().position(|it| it.id == id)? as u32,
                    };
                    c.path(i)
                });
                file(path, action == Action::OpenWith)
            }
            // a folder, a root
            (Place::Folder { dir, .. }, Action::Open) => {
                self.library_msg(library::Msg::Select(dir))
            }
            (Place::Folder { dir, .. }, Action::ShowInFolder) => {
                // (a folder shows itself in its parent, selected)
                let path = self.library.catalog.as_ref().and_then(|c| c.dir_path(dir));
                file(path, false)
            }
            (Place::Folder { dir, .. }, Action::Rescan | Action::RemoveFolder) => {
                let root = self.library.catalog.as_ref().and_then(|c| {
                    let d = c.dirs.get(dir as usize)?;
                    c.roots.get(d.root as usize).map(|r| r.id)
                });
                match (root, action) {
                    (Some(id), Action::Rescan) => self.library_msg(library::Msg::Rescan(id)),
                    (Some(id), _) => {
                        self.modal = Modal::RemoveFolder(id, None);
                        Task::none()
                    }
                    (None, _) => Task::none(),
                }
            }
            // a queue row
            (Place::QueueRow(i), Action::Play | Action::PlayNext | Action::RemoveFromQueue) => {
                self.player.focus = Some(i);
                self.player_msg(player::Msg::Key(match action {
                    Action::Play => PlayerKey::Enter,
                    Action::PlayNext => PlayerKey::PlayNext,
                    _ => PlayerKey::Remove,
                }))
            }
            // the floating player
            (Place::FloatPlayer, Action::Play | Action::Pause) => {
                self.current_msg(current::Msg::Press(Fp::PlayPause))
            }
            (Place::FloatPlayer, Action::Previous) => {
                self.player_msg(player::Msg::Press(Np::Previous))
            }
            (Place::FloatPlayer, Action::Next) => self.player_msg(player::Msg::Press(Np::Next)),
            (Place::FloatPlayer, Action::GoToNowPlaying) => {
                self.current_msg(current::Msg::Press(Fp::Expand))
            }
            // the sidebar
            (Place::Sidebar(_), Action::CollapseSidebar) => self.step(Message::ToggleSidebar),
            (Place::Sidebar(_), Action::AddFolder) => self.library_msg(library::Msg::PickFolder),
            // a text field: its value and its setter
            (Place::Text(field, sel), _) => self.ctx_text(field, sel, action),
            _ => Task::none(),
        }
    }

    /// Copy image (the Viewer's menu row, Ctrl+C): the picture on screen to the clipboard, on
    /// the clipboard thread (the pixels are the texture's shared bytes: nothing is copied on the
    /// UI thread).
    fn copy_image(&mut self) -> Task<Message> {
        match viewer::picture(&self.viewer) {
            Some((width, height, pixels)) => copy(lucidra_platform::clipboard::Content::Image {
                width,
                height,
                rgba: Box::new(pixels),
            }),
            None => Task::none(),
        }
    }

    /// The text fields' edit menu: Cut, Copy, Paste (the clipboard read only now, on the
    /// pick), Select all.
    fn ctx_text(
        &mut self,
        field: Field,
        sel: lucidra_kit::context_menu::Selection,
        action: Action,
    ) -> Task<Message> {
        use iced::widget::operation;
        let (value, id) = match field {
            Field::Search => (self.search.clone(), SEARCH_ID),
            Field::SettingsSearch => (self.find.query.clone(), SETTINGS_SEARCH_ID),
        };
        let set = move |v: String| match field {
            Field::Search => Message::Search(v),
            Field::SettingsSearch => Message::SettingsSearch(v),
        };
        let caret = |v: &str, bytes: usize| {
            iced::widget::text_input::Value::new(&v[..bytes.min(v.len())]).len()
        };
        match action {
            Action::Copy => iced::clipboard::write(context::selected(&value, sel).to_string()),
            Action::Cut => {
                let cut = context::selected(&value, sel).to_string();
                let (rest, at) = context::replaced(&value, sel, "");
                let to = caret(&rest, at);
                let task = self.step(set(rest));
                Task::batch([
                    iced::clipboard::write(cut),
                    task,
                    operation::focus(id),
                    operation::move_cursor_to(id, to),
                ])
            }
            Action::Paste => iced::clipboard::read().map(move |got| match got {
                Some(text) => {
                    // (one line: a field takes no line breaks)
                    let text = text.replace(['\r', '\n'], " ");
                    let (v, _) = context::replaced(&value, sel, &text);
                    set(v)
                }
                None => Message::Ctx(context::Msg::Nothing),
            }),
            Action::SelectAll => Task::batch([operation::focus(id), operation::select_all(id)]),
            _ => Task::none(),
        }
    }

    fn close_modal(&mut self) -> Task<Message> {
        // (the confirm asked from Settings › Library goes back to it)
        if let Modal::RemoveFolder(_, Some(page)) = self.modal {
            self.modal = Modal::Settings(page);
            return Task::none();
        }
        self.modal = Modal::None;
        self.find.clear();
        self.mark = None;
        match self.focus_before.take() {
            Some(id) => iced::widget::operation::focus(id),
            None => Task::none(),
        }
    }

    /// Only events: keys, the mouse's back / forward buttons, the window moving or closing,
    /// and (in Auto mode) the OS theme changing. No timer: idle is idle. The frame clock runs
    /// only for `--measure-startup`.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![event::listen_with(on_event)];
        if self.settings.appearance.mode == ThemeMode::Auto {
            subs.push(iced::system::theme_changes().map(Message::OsTheme));
        }
        if self.measure.is_some() {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        // (Windows: the maximise button's hover while it is the snap layouts' non-client part;
        // a channel that wakes only when the pointer comes or goes)
        if cfg!(windows) {
            subs.push(Subscription::run(snap::hover));
        }
        // (a marked setting fades in, holds, and fades back: a 250 ms beat only while one is marked)
        if self.mark.is_some() {
            subs.push(lucidra_kit::motion::beats().map(Message::MarkTick));
        }
        // (the Copied note: the same beat, only while it shows)
        if self.copied_at.is_some() {
            subs.push(lucidra_kit::motion::beats().map(Message::CopiedTick));
        }
        // (the audio engine's events: a channel, only while an engine exists; no timer)
        if let Some(engine) = self.player.subscription() {
            subs.push(engine.map(Message::Player));
        }
        // (the Viewer: the decode pool's channel while the pool exists; its keys and the
        // pointer while it is shown; the chrome's 250 ms beat only while it may hide)
        // (the Player: the engine's channel while it exists; its keys and the pointer while it
        // is shown; the 250 ms beat only while the chrome may hide or the resume card counts)
        if let Some(engine) = self.video.subscription() {
            subs.push(engine.map(Message::Video));
        }
        // (the current media's beat: only while the Resume toast counts down or the song
        // stage's chrome may hide; nothing while idle, AC-FP-11)
        // (a drag of the floating player: its release anywhere — outside the content card or the
        // window — and the pointer leaving the window end it; review: it stuck)
        if self.current.drag.is_some() {
            subs.push(event::listen_with(drag_event));
        }
        // (the one frame clock: every animation steps on `Message::Tick`; nothing is subscribed
        // while none moves, so idle costs nothing, AC-ML-7)
        if self.animating() {
            subs.push(lucidra_kit::motion::frames().map(Message::Tick));
        }
        if self.current.needs_beat(self.song_may_hide()) {
            subs.push(
                lucidra_kit::motion::beats().map(|t| Message::Current(current::Msg::Beat(t))),
            );
        }
        if self.song_expanded() {
            subs.push(event::listen_with(song_event));
        }
        if self.video.covers() {
            subs.push(event::listen_with(video::on_event).map(Message::Video));
            if self.video.needs_beat() {
                subs.push(
                    lucidra_kit::motion::beats().map(|t| Message::Video(video::Msg::Beat(t))),
                );
            }
        }
        // (another launch's paths, ADR 0015: a channel that wakes only when one arrives)
        if self.serving {
            subs.push(Subscription::run(crate::instance::inbox).map(Message::Forwarded));
        }
        // (the library's channel: events, thumbnails; it wakes only when something is sent)
        if let Some(lib) = self.library.subscription() {
            subs.push(lib.map(Message::Library));
        }
        if let Some(done) = self.viewer.subscription() {
            subs.push(done.map(Message::Viewer));
        }
        if self.viewer.shown && !self.video.covers() {
            subs.push(event::listen_with(viewer::on_event).map(Message::Viewer));
            if self.viewer.may_hide(self.viewer_held()) || self.viewer.note.is_some() {
                subs.push(
                    lucidra_kit::motion::beats().map(|t| Message::Viewer(viewer::Msg::Beat(t))),
                );
            }
        }
        Subscription::batch(subs)
    }

    /// Some animation moves: the shared frame clock is wanted (and only then).
    pub fn animating(&self) -> bool {
        self.fades.moving()
            || self.viewer.gliding()
            || self.viewer.sliding(self.now)
            || self.viewer.spinning(self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.dock, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.lift, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.card_h, self.now)
            || lucidra_kit::motion::Moving::moving(&self.current.exit, self.now)
            || lucidra_kit::motion::Moving::moving(&self.notes, self.now)
            || self.library.fading()
            || self.library.tree_moving(self.now)
            || self.player.art_moving(self.now)
            || lucidra_kit::motion::Moving::moving(&self.player.list, self.now)
            || self.current.moving()
            || lucidra_kit::motion::Moving::moving(&self.pages, self.now)
            || lucidra_kit::motion::Moving::moving(&self.side, self.now)
            || lucidra_kit::motion::Moving::moving(&self.library.stagger, self.now)
            || lucidra_kit::motion::Moving::moving(&self.rim, self.now)
            || lucidra_kit::motion::Moving::moving(&self.lit_x, self.now)
            || lucidra_kit::motion::Moving::moving(&self.thumbs, self.now)
            || lucidra_kit::motion::Moving::moving(&self.body, self.now)
            || lucidra_kit::motion::Moving::moving(&self.videos_body, self.now)
            || lucidra_kit::motion::Moving::moving(&self.stage, self.now)
            || self
                .reflow
                .as_ref()
                .is_some_and(|r| lucidra_kit::motion::Moving::moving(r, self.now))
            || lucidra_kit::motion::Moving::moving(&self.drop_over, self.now)
            || self.look_fade.moving(self.now)
            || self.look_fade.pending().is_some()
            || self.mark.is_some() && self.mark_fade.moving(self.now)
            || lucidra_kit::motion::Moving::moving(&self.settings_pages, self.now)
            || lucidra_kit::motion::Moving::moving(&self.settings_find, self.now)
            || lucidra_kit::motion::Moving::moving(&self.indexing, self.now)
            || lucidra_kit::motion::Moving::moving(&self.index_share, self.now)
            || self
                .group_x
                .iter()
                .any(|e| lucidra_kit::motion::Moving::moving(e, self.now))
    }

    /// The iced theme (iced's own widgets' defaults): light or dark as the kit theme.
    pub fn iced_theme(&self) -> iced::Theme {
        match self.theme().light {
            true => iced::Theme::Light,
            false => iced::Theme::Dark,
        }
    }
}

/// Puts `content` on the OS clipboard on a worker (the clipboard thread answers it there); the
/// result comes back as `Copied` (a failure is said in words).
fn copy(content: lucidra_platform::clipboard::Content) -> Task<Message> {
    Task::perform(
        context::blocking(move || lucidra_platform::clipboard::copy(content)),
        |r| {
            let r = r.unwrap_or(Err(lucidra_platform::clipboard::Failed));
            Message::Ctx(context::Msg::Copied(r))
        },
    )
}

/// The system's open dialog for images and music (rfd, as the player's): images open in the
/// Viewer, music goes to the player (AC-VIEW-1).
// ponytail: the dialog has no parent window (not modal to Lucidra's), as the player's.
fn pick_media() -> Task<Message> {
    let s = i18n::s();
    let images = lucidra_media::image::format::extensions();
    let music = lucidra_player::tags::EXTENSIONS;
    let videos = lucidra_player::video::EXTENSIONS;
    let all: Vec<&str> = (images.iter().chain(music.iter()).chain(videos.iter()))
        .copied()
        .collect();
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(s.dialog_open)
        .add_filter(s.dialog_media, &all)
        .add_filter(s.dialog_images, &images)
        .add_filter(s.dialog_filter, music)
        .add_filter(s.dialog_videos, videos);
    Task::perform(
        async move {
            dialog
                .pick_files()
                .await
                .map(|h| h.into_iter().map(|h| h.path().to_path_buf()).collect())
        },
        |picked: Option<Vec<std::path::PathBuf>>| Message::Picked(picked.unwrap_or_default()),
    )
}

/// Two presses on the title bar within this are a double-click (Windows' default is 500 ms;
/// OpenCircle's 400 ms feels the same and never turns two separate drags into a maximise).
const DOUBLE_CLICK: Duration = lucidra_kit::motion::DOUBLE_CLICK;

fn is_double_click(last: Option<Instant>, now: Instant) -> bool {
    last.is_some_and(|t| now.saturating_duration_since(t) <= DOUBLE_CLICK)
}

/// What the title bar asks of the window.
#[derive(Debug, Clone, Copy)]
enum WindowAct {
    Drag,
    ToggleMaximise,
    Minimise,
    Close,
    Resize(window::Direction),
}

impl WindowAct {
    fn on(self, id: window::Id) -> Task<Message> {
        match self {
            WindowAct::Drag => window::drag(id),
            WindowAct::ToggleMaximise => window::toggle_maximize(id),
            WindowAct::Minimise => window::minimize(id, true),
            WindowAct::Close => window::close(id),
            WindowAct::Resize(direction) => window::drag_resize(id, direction),
        }
    }
}

/// Windows 11's snap-layout flyout on the maximise button (ADR 0009, `lucidra_platform::snap`).
mod snap {
    use std::sync::Mutex;

    use iced::futures::Stream;
    use iced::futures::channel::mpsc;
    use iced::{Task, window};

    use super::Message;

    /// Where the platform's hover changes go (the subscription's channel).
    static TO_APP: Mutex<Option<mpsc::UnboundedSender<()>>> = Mutex::new(None);

    /// The title bar's layout, as `view` lays it out.
    #[cfg(windows)]
    fn geometry() -> lucidra_platform::snap::Geometry {
        use lucidra_kit::header::{WINDOW_BUTTON, WINDOW_BUTTON_GAP};
        lucidra_platform::snap::Geometry {
            end_inset: crate::view::BAR_PAD,
            button: WINDOW_BUTTON,
            gap: WINDOW_BUTTON_GAP,
            bar: lucidra_kit::tokens::settings::HEADER,
            rim: crate::view::RIM,
        }
    }

    /// Subclasses the window `id` (Windows; elsewhere nothing).
    #[cfg(windows)]
    pub fn install(id: window::Id) -> Task<Message> {
        window::run(id, |w| {
            use raw_window_handle::RawWindowHandle;
            if let Ok(handle) = w.window_handle()
                && let RawWindowHandle::Win32(h) = handle.as_raw()
            {
                lucidra_platform::snap::install(h.hwnd.get(), geometry(), changed);
            }
        })
        .discard()
    }

    #[cfg(not(windows))]
    pub fn install(_: window::Id) -> Task<Message> {
        Task::none()
    }

    /// The window's thread: the pointer came or went.
    #[cfg_attr(not(windows), allow(dead_code))]
    fn changed() {
        if let Some(to) = TO_APP.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = to.unbounded_send(());
        }
    }

    /// The hover changes, as messages.
    pub fn hover() -> impl Stream<Item = Message> {
        use iced::futures::StreamExt;
        let (to, from) = mpsc::unbounded();
        *TO_APP.lock().unwrap_or_else(|e| e.into_inner()) = Some(to);
        from.map(|()| Message::SnapHot(lucidra_platform::snap::hot()))
    }
}

/// The OS-specific window settings (ADR 0009).
fn platform_window() -> window::settings::PlatformSpecific {
    #[cfg(target_os = "windows")]
    return window::settings::PlatformSpecific {
        // Windows 11 rounds an undecorated window's corners and keeps its shadow (10 ignores it)
        corner_preference: window::settings::platform::CornerPreference::Round,
        undecorated_shadow: true,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    return window::settings::PlatformSpecific {
        // the traffic lights float over Lucidra's own bar
        title_hidden: true,
        titlebar_transparent: true,
        fullsize_content_view: true,
    };
    #[cfg(target_os = "linux")]
    return window::settings::PlatformSpecific {
        // Wayland's app id / X11's class: the desktop file's name, so the dock shows its icon
        application_id: "lucidra".into(),
        ..Default::default()
    };
    #[allow(unreachable_code)]
    window::settings::PlatformSpecific::default()
}

/// The Settings page's scroll area back at its top (another page).
fn to_top() -> Task<Message> {
    iced::widget::operation::snap_to(
        SETTINGS_PAGE_ID,
        iced::widget::operation::RelativeOffset::START,
    )
}

fn only_alt(m: keyboard::Modifiers) -> bool {
    m == keyboard::Modifiers::ALT
}

fn only_command(m: keyboard::Modifiers) -> bool {
    m == keyboard::Modifiers::COMMAND
}

/// The song stage's mouse buttons (a scrub or slider drag keeps its chrome up, AC-UXF-1).
pub fn song_event(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(_)) => {
            Some(Message::Current(current::Msg::Held(true)))
        }
        Event::Mouse(mouse::Event::ButtonReleased(_) | mouse::Event::CursorLeft) => {
            Some(Message::Current(current::Msg::Held(false)))
        }
        _ => None,
    }
}

/// While the floating player is dragged: the button's release (anywhere: iced reports it to the
/// window even outside the content card) or the pointer leaving the window drops it.
pub fn drag_event(event: Event, _: event::Status, _: window::Id) -> Option<Message> {
    match event {
        Event::Mouse(
            mouse::Event::ButtonReleased(mouse::Button::Left) | mouse::Event::CursorLeft,
        ) => Some(Message::Current(current::Msg::Dropped)),
        _ => None,
    }
}

/// The shell's keys and window events (a plain `fn`: `listen_with` keys its subscription by it).
fn on_event(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    let free = status == event::Status::Ignored;
    match event {
        Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => Some(Message::Held(m)),
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => match key.as_ref() {
            Key::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::ArrowKey(true)),
            Key::Named(Named::ArrowRight) if modifiers.alt() => Some(Message::ArrowKey(false)),
            Key::Named(Named::ArrowUp) if free && only_alt(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::MoveUp))
            }
            Key::Named(Named::ArrowDown) if free && only_alt(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::MoveDown))
            }
            // the player (spec §10.3; never mirrored: ← always seeks back)
            Key::Named(Named::Space) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::PlayPause))
            }
            Key::Named(Named::ArrowLeft) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::SeekBack))
            }
            Key::Named(Named::ArrowRight) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::SeekForward))
            }
            Key::Named(Named::ArrowLeft) if free && only_command(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::Previous))
            }
            Key::Named(Named::ArrowRight) if free && only_command(modifiers) => {
                Some(Message::PlayerKey(PlayerKey::Next))
            }
            Key::Named(Named::Delete) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::Remove))
            }
            Key::Named(Named::Enter) if free && modifiers.is_empty() => {
                Some(Message::PlayerKey(PlayerKey::Enter))
            }
            Key::Named(Named::Enter) if free && modifiers == keyboard::Modifiers::SHIFT => {
                Some(Message::PlayerKey(PlayerKey::PlayNext))
            }
            _ if free && lucidra_kit::context_menu::is_menu_key(&key, modifiers) => {
                Some(Message::Ctx(context::Msg::KeyOpen))
            }
            Key::Named(Named::Escape) => Some(match free {
                true => Message::Escape,
                false => Message::EscapeCaptured,
            }),
            Key::Named(Named::ArrowUp) if free && modifiers.is_empty() => {
                Some(Message::SearchMove(-1))
            }
            Key::Named(Named::ArrowDown) if free && modifiers.is_empty() => {
                Some(Message::SearchMove(1))
            }
            Key::Character(c) if modifiers.command() && !modifiers.alt() => {
                if let Some(step) = crate::zoom::keys::step_of(c, modifiers) {
                    return Some(Message::Zoom(crate::zoom::Msg::Key(step)));
                }
                match c.to_lowercase().as_str() {
                    "b" => Some(Message::ToggleSidebar),
                    "," => Some(Message::OpenSettings),
                    "k" => Some(Message::FocusSearch),
                    "o" if modifiers.shift() => Some(Message::Player(player::Msg::OpenFolder)),
                    "p" if modifiers.shift() && free => {
                        Some(Message::Current(current::Msg::Toggle))
                    }
                    "o" => Some(Message::Open),
                    // (a text field's own Ctrl+C copies its text: only when none has the focus)
                    "c" if free && !modifiers.shift() => Some(Message::CopyKey),
                    _ => None,
                }
            }
            Key::Character("?") if free && !modifiers.command() => Some(Message::ToggleShortcuts),
            Key::Character(c) if free && !modifiers.command() => {
                let k = match (
                    c.to_lowercase().as_str(),
                    modifiers.alt(),
                    modifiers.shift(),
                ) {
                    ("k", false, false) => PlayerKey::PlayPause,
                    ("j", false, false) => PlayerKey::SeekBack,
                    ("l", false, false) => PlayerKey::SeekForward,
                    ("n", false, false) => PlayerKey::Next,
                    ("n", false, true) => PlayerKey::Previous,
                    ("m", false, false) => PlayerKey::Mute,
                    ("q", false, false) => PlayerKey::FocusQueue,
                    ("s", true, false) => PlayerKey::Shuffle,
                    ("r", true, false) => PlayerKey::Repeat,
                    _ => return None,
                };
                Some(Message::PlayerKey(k))
            }
            _ => None,
        },
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => {
            Some(Message::MouseNav(true))
        }
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => {
            Some(Message::MouseNav(false))
        }
        Event::Window(window::Event::Opened { .. }) => Some(Message::Opened(id)),
        Event::Window(window::Event::Moved(p)) => Some(Message::WindowMoved(p)),
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(id, size)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested(id)),
        Event::Window(window::Event::Rescaled(f)) => Some(Message::Rescaled(f)),
        Event::Window(window::Event::Focused) => Some(Message::Focus(true)),
        Event::Window(window::Event::Unfocused) => Some(Message::Focus(false)),
        Event::Window(window::Event::FileDropped(path)) => Some(Message::Dropped(path)),
        Event::Window(window::Event::FileHovered(_)) => Some(Message::DropOver(true)),
        Event::Window(window::Event::FilesHoveredLeft) => Some(Message::DropOver(false)),
        _ => None,
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
