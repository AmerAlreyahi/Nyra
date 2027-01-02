// SPDX-License-Identifier: GPL-3.0-or-later
//! The window and the state it starts with (ADR 0019: one part of the app shell per file).

use super::*;

/// The running version (What's new's rule, the header's, `last_seen_version`).
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

impl State {
    /// A state showing `settings` (no saving: goldens and tests).
    pub fn new(settings: Settings) -> State {
        let now = match settings.general.start_last {
            true => Route::of(&settings.last_route).unwrap_or(Route::Timeline),
            false => Route::Timeline,
        };
        let mut viewer = Viewer::default();
        viewer.default_mode = settings.viewer.zoom_mode.into();
        let mut library = Library::default();
        library.recall_sorts(&settings.library);
        if let Route::Category(id) = now {
            library.category.id = id;
        }
        let state = State {
            settings,
            history: History::new(now),
            os_dark: None,
            os_saver: None,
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
            build_id: lucidra_build_id::BUILD_ID,
            last_bar_press: None,
            maximise_hot: false,
            saver: None,
            measure: None,
            tray_start: false,
            player: Player::default(),
            recent_view: None,
            recent_gen: 0,
            window_size: Size::new(0.0, 0.0),
            viewer,
            warm: crate::warm::Warm::default(),
            video: Video::default(),
            link: Default::default(),
            servers: Default::default(),
            sample: Default::default(),
            current: Current::default(),
            os_media: os_media::Controller::default(),
            focused: true,
            library,
            real: false,
            library_paths: None,
            links: Default::default(),
            drives: Default::default(),
            cds: cd::Cds::new(Instant::now()),
            wanted: None,
            os_scale: 1.0,
            screen: None,
            select: Default::default(),
            undo: Default::default(),
            trash: Default::default(),
            trash_failed: None,
            trashing: false,
            ctx: None,
            prefs: Default::default(),
            ctx_failed: None,
            updates: Default::default(),
            now: Instant::now(),
            pages: lucidra_kit::anim::Switch::page(now, Instant::now()),
            nav_back: false,
            side: lucidra_kit::anim::Expand::new(true, Instant::now()),
            rim: lucidra_kit::anim::Glide::new(
                [crate::view::RIM, crate::view::WINDOW_RADIUS],
                Instant::now(),
            ),
            activity: crate::activity::Activity::default(),
            card: None,
            storage: crate::storage::Storage::default(),
            index_share: lucidra_kit::anim::Glide::new([0.0], Instant::now()),
            notes: crate::notes::Notes::new(Instant::now()),
            group_x: [lucidra_kit::anim::Expand::new(true, Instant::now()); 4],
            lit_x: lucidra_kit::anim::Glide::new([0.0; Route::ALL.len()], Instant::now()),
            thumbs: crate::lively::Thumbs::at_rest_default(Instant::now()),
            settings_pages: lucidra_kit::anim::Switch::slide(
                SettingsPage::Appearance,
                Instant::now(),
            ),
            settings_find: lucidra_kit::anim::Switch::slide(false, Instant::now()),
            search_find: lucidra_kit::anim::Switch::with(
                false,
                lucidra_kit::motion::CROSSFADE_PACE,
                0.0,
                Instant::now(),
            ),
            search_sel: None,
            look_fade: crate::look_fade::LookFade::new(Instant::now()),
            look_geom: None,
            drop_over: lucidra_kit::anim::Appear::new(
                lucidra_kit::motion::WIDGET,
                lucidra_kit::motion::POPOVER_ENTER,
                Instant::now(),
            ),
            body: lucidra_kit::anim::Crossfade::pages(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            reflow: None,
            grid_seen: None,
            stage: lucidra_kit::anim::Crossfade::pages(None, Instant::now()),
            stage_key: None,
            stage_fold: None,
            videos_body: lucidra_kit::anim::Crossfade::pages(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            favorites_body: lucidra_kit::anim::Crossfade::pages(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            category_body: lucidra_kit::anim::Crossfade::pages(
                crate::view::library::Body::Waiting,
                Instant::now(),
            ),
            serving: false,
            bg: Default::default(),
            guide: None,
            news: None,
            tour: None,
            pending_show: crate::onboarding::Show::Nothing,
            primary: None,
            fades: crate::fades::Fades::new(
                crate::fades::Targets {
                    viewer: (false, false),
                    video: (false, false),
                    song: (false, false),
                    panel: false,
                    info: false,
                    modal: Modal::None,
                    zoom: false,
                    close: false,
                    cast: false,
                    undo: false,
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
        // (what shows by itself once the window is up: one bool and one string read here; a run
        // that reads no settings, the smoke tests and `--measure-startup`, shows nothing)
        let show = match options.no_settings {
            true => crate::onboarding::Show::Nothing,
            false => crate::onboarding::when::decide(&start.found, &start.settings, VERSION),
        };
        let mut state = State::new(start.settings);
        state.pending_show = show;
        if let Some((size, scale)) = start.opens_at {
            state.os_scale = scale;
            state.window_size = size * (1.0 / state.scale_factor());
            let scale = state.device_scale();
            state.viewer.opens_at(state.window_size, scale);
        }
        // (the real wallpaper only here: `State::new`, which tests and goldens use, holds none)
        state.viewer.desktop = std::sync::Arc::from(lucidra_platform::wallpaper::system());
        state.measure = options.measure_startup;
        // (the updater only in a real run: not for `--no-settings` smoke runs, perf runs and tests)
        if !options.no_settings && options.measure_startup.is_none() {
            state.updates = crate::updates::Updates::new(lucidra_core::paths::cache_dir());
        }
        // (Saver mode before the first frame, so glass never flashes: Windows and macOS read the
        // OS saver locally; Linux learns it from the watcher's first report)
        if let Some(on) = lucidra_platform::power::now() {
            state.os_saver(on);
        } else {
            state.refresh_saver();
        }
        // (the OS's start-up entry is touched by a real run only)
        if !options.no_settings {
            state.prefs.autostart = Some(lucidra_platform::autostart::set);
        }
        state.tray_start = options.tray;
        // (the endpoint's listener thread starts now: a launch that came meanwhile waited in its
        // queue)
        if let Some(primary) = &options.instance {
            state.serving = crate::instance::serve(primary);
            state.primary = Some(primary.clone());
        }
        state.video.marks.file =
            (start.file.as_ref()).and_then(|_| lucidra_core::bookmarks::path());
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
            state.real = true;
            if let Some(cache) = lucidra_core::paths::cache_dir() {
                crate::servers::start(&data, &cache);
            }
            state.library_paths = Some((data, lucidra_core::paths::cache_dir()));
        }
        // the queue as the last run left it, paused; mpv is made on the first play (ADR 0010)
        let (player, tags) = Player::restore(&state.settings.player);
        state.player = player;
        // a file from the command line: its decode starts now, before the window opens
        let opened = state.forwarded(options.open.clone());
        let login = state.refresh_login_entry();
        (
            state,
            Task::batch([
                login,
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
            icon: window_icon(),
            ..window::Settings::default()
        }
    }
}

/// The window's own icon (Alt+Tab, the taskbar preview, the title of the window menu): the
/// app icon, not the system's blank one. The exe's embedded icon covers Explorer and the taskbar
/// button only; Windows asks the window for these. A 64 px RGBA PNG, decoded once at start
/// (well under a millisecond); `None` if it ever fails to decode (the system icon, as before).
pub(crate) fn window_icon() -> Option<window::Icon> {
    let (w, h, rgba) = icon_rgba()?;
    window::icon::from_rgba(rgba, w, h).ok()
}

/// The app icon as `(width, height, RGBA)`: the window's and the tray's.
pub(crate) fn icon_rgba() -> Option<(u32, u32, Vec<u8>)> {
    const PNG: &[u8] = include_bytes!("../../../../packaging/icons/nyra-64.png");
    lucidra_kit::logo::try_decode(PNG)
}
