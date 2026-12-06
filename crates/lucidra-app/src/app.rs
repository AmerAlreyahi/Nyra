// SPDX-License-Identifier: GPL-3.0-or-later
//! The library window's state, messages and `update` (Elm architecture, PLAN.md §4.4).
//!
//! `view` (in `view/`) is a pure function of [`State`]: the goldens draw it headlessly. Nothing
//! here touches the disk on the UI thread except the one settings read before the first frame;
//! saves go to `settings::Saver`'s thread.
use std::time::Instant;

use iced::event::{self, Event};
use iced::keyboard::{self, Key, key::Named};
use iced::widget::Id;
use iced::{Point, Size, Subscription, Task, mouse, window};
use lucidra_core::placement::{self, Monitor};
use lucidra_core::settings::{self, Density, Found, Saver, Settings, ThemeMode};
use lucidra_kit::themes::{self, Theme};

use crate::i18n::{self, Lang};
use crate::route::{History, Route};
use crate::settings_search::{self, Entry, Find, Spot};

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
}

#[derive(Debug, Clone)]
pub enum Message {
    Go(Route),
    Back,
    Forward,
    /// Alt + ← (`true`) or Alt + → as seen: back / forward, mirrored in RTL.
    ArrowKey(bool),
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
    /// The slow beat while an opened setting is marked (only then).
    MarkTick(Instant),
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
    WindowMoved(Point),
    WindowResized(window::Id, Size),
    Maximized(Size, bool),
    CloseRequested(window::Id),
    /// What had the keyboard focus when a dialog opened (it gets it back on close).
    FocusedBefore(Id),
    /// A frame was drawn (`--measure-startup` only).
    Frame,
}

/// Start-up options from the command line.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Print `PERF first_frame_ms=…` at the first frame and exit.
    pub measure_startup: Option<Instant>,
    /// Neither read nor write the settings file (smoke tests, `--measure-startup`).
    pub no_settings: bool,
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
    focus_before: Option<Id>,
    saver: Option<Saver>,
    measure: Option<Instant>,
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
            focus_before: None,
            saver: None,
            measure: None,
        };
        state.apply();
        state
    }

    /// The app at start from what [`load`] read: the saver started, the OS theme asked for.
    pub fn start(start: Start, options: &Options) -> (State, Task<Message>) {
        let mut state = State::new(start.settings);
        state.measure = options.measure_startup;
        state.saver = start.file.map(|path| {
            Saver::spawn(
                path,
                settings::DEBOUNCE,
                matches!(start.found, Found::Corrupt(_)),
            )
        });
        (state, iced::system::theme().map(Message::OsTheme))
    }

    /// The window to open for `settings` on `monitors` (`lucidra_platform::monitors`): the
    /// remembered size, place and maximised state, pulled back onto a screen when it is not
    /// fully on one (`lucidra_core::placement`).
    pub fn window_settings(settings: &Settings, monitors: &[Monitor]) -> window::Settings {
        let at = placement::place(&settings.window, monitors);
        window::Settings {
            size: Size::new(at.width, at.height),
            min_size: Some(Size::new(settings::Window::MIN.0, settings::Window::MIN.1)),
            position: match at.at {
                Some((x, y)) => window::Position::Specific(Point::new(x, y)),
                None => window::Position::Centered,
            },
            maximized: at.maximized,
            // native decorations: OS snap layouts (Windows), server-side decorations (Wayland)
            decorations: true,
            exit_on_close_request: false,
            ..window::Settings::default()
        }
    }

    pub fn lang(&self) -> Lang {
        Lang::of(&self.settings.appearance.language)
    }

    pub fn rtl(&self) -> bool {
        self.lang().rtl()
    }

    /// The kit theme shown: the mode's pick (System: the OS's; dark while it has not said).
    pub fn theme(&self) -> &'static Theme {
        let a = &self.settings.appearance;
        let mode = match a.mode {
            ThemeMode::System => themes::Mode::System,
            ThemeMode::Light => themes::Mode::Light,
            ThemeMode::Dark => themes::Mode::Dark,
        };
        themes::resolve(
            mode,
            &a.dark_theme,
            &a.light_theme,
            self.os_dark.unwrap_or(true),
        )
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
        themes::set(self.theme());
        lucidra_kit::dir::set_default(self.rtl());
        i18n::set(self.lang());
        lucidra_kit::motion::prefer_reduced(self.settings.appearance.reduce_motion);
    }

    /// Something remembered changed: queue a save (the saver's thread writes it, debounced).
    fn remember(&mut self) {
        if let Some(saver) = &self.saver {
            saver.save(&self.settings);
        }
    }

    fn go(&mut self, to: Route) {
        if self.history.go(to) {
            self.arrived();
        }
    }

    fn arrived(&mut self) {
        self.settings.last_route = self.route().id().to_string();
        self.remember();
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.step(message);
        self.apply();
        task
    }

    fn step(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Go(to) => self.go(to),
            Message::Back => {
                if self.history.back() {
                    self.arrived();
                }
            }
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
                self.find.clear();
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
            Message::MarkTick(now) => {
                if let Some((_, since)) = self.mark
                    && now.duration_since(since) >= settings_search::MARK
                {
                    self.mark = None;
                }
            }
            Message::ToggleShortcuts => match self.modal {
                Modal::Shortcuts => return self.close_modal(),
                Modal::None => {
                    self.modal = Modal::Shortcuts;
                    return self.remember_focus();
                }
                Modal::Settings(_) => self.modal = Modal::Shortcuts,
            },
            Message::CloseModal => return self.close_modal(),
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
            Message::FocusSearch => {
                self.modal = Modal::None;
                return iced::widget::operation::focus(SEARCH_ID);
            }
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
            Message::WindowMoved(p) => {
                if !self.settings.window.maximized {
                    self.settings.window.x = Some(p.x.round() as i32);
                    self.settings.window.y = Some(p.y.round() as i32);
                    self.remember();
                }
            }
            Message::WindowResized(id, size) => {
                return window::is_maximized(id).map(move |m| Message::Maximized(size, m));
            }
            Message::Maximized(size, maximized) => {
                let w = &mut self.settings.window;
                // a maximised window keeps the size it returns to
                if !maximized {
                    w.width = size.width;
                    w.height = size.height;
                }
                w.maximized = maximized;
                self.remember();
            }
            Message::CloseRequested(id) => {
                if let Some(saver) = &self.saver {
                    saver.flush(std::time::Duration::from_secs(1));
                }
                return window::close(id).chain(iced::exit());
            }
            Message::FocusedBefore(id) => self.focus_before = Some(id),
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

    /// A search hit: its page, the row marked for a moment, scrolled to it; the search clears.
    fn open_hit(&mut self, e: &'static Entry) -> Task<Message> {
        self.modal = Modal::Settings(e.page);
        self.find.clear();
        self.mark = (e.spot != Spot::Page).then(|| (e.spot, Instant::now()));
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
    fn close_modal(&mut self) -> Task<Message> {
        self.modal = Modal::None;
        self.find.clear();
        self.mark = None;
        match self.focus_before.take() {
            Some(id) => iced::widget::operation::focus(id),
            None => Task::none(),
        }
    }

    /// Only events: keys, the mouse's back / forward buttons, the window moving or closing,
    /// and (in System mode) the OS theme changing. No timer: idle is idle. The frame clock runs
    /// only for `--measure-startup`.
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![event::listen_with(on_event)];
        if self.settings.appearance.mode == ThemeMode::System {
            subs.push(iced::system::theme_changes().map(Message::OsTheme));
        }
        if self.measure.is_some() {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        // (a marked setting fades back after a moment: a 250 ms beat only while one is marked)
        if self.mark.is_some() {
            subs.push(lucidra_kit::motion::beats().map(Message::MarkTick));
        }
        Subscription::batch(subs)
    }

    /// The iced theme (iced's own widgets' defaults): light or dark as the kit theme.
    pub fn iced_theme(&self) -> iced::Theme {
        match self.theme().light {
            true => iced::Theme::Light,
            false => iced::Theme::Dark,
        }
    }
}

/// The Settings page's scroll area back at its top (another page).
fn to_top() -> Task<Message> {
    iced::widget::operation::snap_to(
        SETTINGS_PAGE_ID,
        iced::widget::operation::RelativeOffset::START,
    )
}

/// The shell's keys and window events (a plain `fn`: `listen_with` keys its subscription by it).
fn on_event(event: Event, status: event::Status, id: window::Id) -> Option<Message> {
    let free = status == event::Status::Ignored;
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => match key.as_ref() {
            Key::Named(Named::ArrowLeft) if modifiers.alt() => Some(Message::ArrowKey(true)),
            Key::Named(Named::ArrowRight) if modifiers.alt() => Some(Message::ArrowKey(false)),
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
                match c.to_lowercase().as_str() {
                    "b" => Some(Message::ToggleSidebar),
                    "," => Some(Message::OpenSettings),
                    "k" => Some(Message::FocusSearch),
                    _ => None,
                }
            }
            Key::Character("?") if free && !modifiers.command() => Some(Message::ToggleShortcuts),
            _ => None,
        },
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)) => Some(Message::Back),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Forward)) => Some(Message::Forward),
        Event::Window(window::Event::Moved(p)) => Some(Message::WindowMoved(p)),
        Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(id, size)),
        Event::Window(window::Event::CloseRequested) => Some(Message::CloseRequested(id)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: Key, modifiers: keyboard::Modifiers) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k.clone(),
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    }

    fn msg(e: Event, status: event::Status) -> Option<Message> {
        on_event(e, status, window::Id::unique())
    }

    #[test]
    fn the_shell_keys_map_to_their_messages() {
        use event::Status::{Captured, Ignored};
        // Ctrl on Windows and Linux, ⌘ on macOS (`modifiers.command()`)
        let ctrl = keyboard::Modifiers::COMMAND;
        let ch = |c: &str| Key::Character(c.into());
        let is = |m: Option<Message>, want: &str| {
            assert_eq!(format!("{m:?}"), want);
        };
        is(msg(key(ch("b"), ctrl), Ignored), "Some(ToggleSidebar)");
        is(msg(key(ch("B"), ctrl), Captured), "Some(ToggleSidebar)");
        is(msg(key(ch(","), ctrl), Ignored), "Some(OpenSettings)");
        is(msg(key(ch("k"), ctrl), Ignored), "Some(FocusSearch)");
        is(
            msg(key(ch("?"), keyboard::Modifiers::SHIFT), Ignored),
            "Some(ToggleShortcuts)",
        );
        is(
            msg(key(ch("?"), keyboard::Modifiers::SHIFT), Captured),
            "None",
        );
        is(
            msg(
                key(Key::Named(Named::ArrowLeft), keyboard::Modifiers::ALT),
                Ignored,
            ),
            "Some(ArrowKey(true))",
        );
        is(
            msg(key(Key::Named(Named::ArrowLeft), ctrl), Ignored),
            "None",
        );
        is(
            msg(
                key(Key::Named(Named::Escape), keyboard::Modifiers::empty()),
                Ignored,
            ),
            "Some(Escape)",
        );
        is(
            msg(
                key(Key::Named(Named::Escape), keyboard::Modifiers::empty()),
                Captured,
            ),
            "Some(EscapeCaptured)",
        );
        is(
            msg(
                key(Key::Named(Named::ArrowDown), keyboard::Modifiers::empty()),
                Ignored,
            ),
            "Some(SearchMove(1))",
        );
        is(
            msg(
                key(Key::Named(Named::ArrowUp), keyboard::Modifiers::empty()),
                Ignored,
            ),
            "Some(SearchMove(-1))",
        );
        is(msg(key(Key::Named(Named::ArrowUp), ctrl), Ignored), "None");
        is(
            msg(
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Back)),
                Ignored,
            ),
            "Some(Back)",
        );
        is(
            msg(
                Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::ORIGIN,
                }),
                Ignored,
            ),
            "None",
        );
    }

    #[test]
    fn navigation_remembers_the_route_and_arrows_mirror_in_rtl() {
        let mut s = State::new(Settings::default());
        assert_eq!(s.route(), Route::Timeline);
        let _ = s.update(Message::Go(Route::Music));
        let _ = s.update(Message::Go(Route::Trash));
        assert_eq!(s.settings.last_route, "trash");
        let _ = s.update(Message::ArrowKey(true));
        assert_eq!(s.route(), Route::Music);
        let _ = s.update(Message::ArrowKey(false));
        assert_eq!(s.route(), Route::Trash);
        let _ = s.update(Message::Language(Lang::of("ar")));
        let _ = s.update(Message::ArrowKey(false));
        assert_eq!(s.route(), Route::Music, "Alt+→ is back in RTL");
        assert_eq!(s.settings.last_route, "music");
        let s = State::new(Settings {
            last_route: "videos".into(),
            ..Settings::default()
        });
        assert_eq!(s.route(), Route::Videos, "the last route comes back");
        let s = State::new(Settings {
            last_route: "nonsense".into(),
            ..Settings::default()
        });
        assert_eq!(s.route(), Route::Timeline);
        crate::i18n::set(Lang::EN);
    }

    #[test]
    fn settings_is_a_dialog_not_a_route() {
        let mut s = State::new(Settings::default());
        let _ = s.update(Message::Go(Route::Albums));
        let _ = s.update(Message::OpenSettings);
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Appearance));
        assert_eq!(s.route(), Route::Albums);
        assert!(!s.history.can_forward());
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
        let _ = s.update(Message::OpenSettings);
        assert_eq!(
            s.modal,
            Modal::Settings(SettingsPage::Sources),
            "Ctrl+, keeps the page"
        );
        let _ = s.update(Message::Escape);
        assert_eq!(s.modal, Modal::None);
        let _ = s.update(Message::ToggleShortcuts);
        assert_eq!(s.modal, Modal::Shortcuts);
        let _ = s.update(Message::ToggleShortcuts);
        assert_eq!(s.modal, Modal::None);
    }

    #[test]
    fn settings_search_opens_hits_and_esc_clears_before_it_closes() {
        crate::i18n::set(Lang::EN);
        let mut s = State::new(Settings::default());
        let _ = s.update(Message::OpenSettings);
        let _ = s.update(Message::SettingsSearch("motion".into()));
        assert!(s.find.open());
        let first = s.find.hit(0).unwrap();
        assert_eq!((first.title)(i18n::s()), "Reduce motion");
        // Esc taken by the field: the results clear, the dialog stays
        let _ = s.update(Message::EscapeCaptured);
        assert!(!s.find.open());
        assert!(matches!(s.modal, Modal::Settings(_)));
        // ↓ then Enter opens the second hit's page and marks its row
        let _ = s.update(Message::SettingsPage(SettingsPage::Sources));
        let _ = s.update(Message::SettingsSearch("density".into()));
        let _ = s.update(Message::SearchMove(1));
        let _ = s.update(Message::SearchMove(-1));
        let _ = s.update(Message::SettingsSearchGo);
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Appearance));
        assert_eq!(s.mark.map(|m| m.0), Some(Spot::Density));
        assert!(!s.find.open());
        // the mark goes after a moment (the beat runs only while it is there)
        let later = Instant::now() + settings_search::MARK;
        let _ = s.update(Message::MarkTick(later));
        assert_eq!(s.mark, None);
        // a click on a hit
        let _ = s.update(Message::SettingsSearch("jellyfin".into()));
        let _ = s.update(Message::SettingsSearchPick(0));
        assert_eq!(s.modal, Modal::Settings(SettingsPage::Sources));
        assert_eq!(s.mark.map(|m| m.0), Some(Spot::Server(2)));
        // nothing typed: Esc closes the dialog
        let _ = s.update(Message::Escape);
        assert_eq!(s.modal, Modal::None);
        assert_eq!(s.mark, None);
    }

    #[test]
    fn appearance_picks_the_theme_by_mode_and_os() {
        let mut s = State::new(Settings::default());
        assert_eq!(s.theme().id, "sapphire", "System, the OS silent: dark");
        let _ = s.update(Message::OsTheme(iced::theme::Mode::Light));
        assert_eq!(s.theme().id, "daylight");
        let _ = s.update(Message::LightTheme("sandstone"));
        assert_eq!(s.theme().id, "sandstone");
        let _ = s.update(Message::Mode(ThemeMode::Dark));
        assert_eq!(s.theme().id, "sapphire");
        let _ = s.update(Message::DarkTheme("emerald"));
        assert_eq!(s.theme().id, "emerald");
        assert_eq!(s.settings.appearance.dark_theme, "emerald");
        let _ = s.update(Message::DarkTheme("daylight"));
        assert_eq!(s.theme().id, "sapphire", "a light id for dark falls back");
        themes::set(&themes::SAPPHIRE);
    }

    #[test]
    fn groups_and_the_sidebar_are_remembered() {
        let mut s = State::new(Settings::default());
        assert!(Group::ALL.iter().all(|g| s.group_open(*g)));
        let _ = s.update(Message::ToggleGroup(Group::Organise));
        assert!(!s.group_open(Group::Organise));
        assert_eq!(s.settings.sidebar.closed_groups, ["organise"]);
        let _ = s.update(Message::ToggleGroup(Group::Organise));
        assert!(s.group_open(Group::Organise));
        let _ = s.update(Message::ToggleSidebar);
        assert!(s.settings.sidebar.collapsed);
    }

    #[test]
    fn a_maximised_window_keeps_its_normal_size() {
        let mut s = State::new(Settings::default());
        let _ = s.update(Message::Maximized(Size::new(1500.0, 900.0), false));
        let _ = s.update(Message::Maximized(Size::new(2560.0, 1400.0), true));
        assert_eq!(s.settings.window.size(), (1500.0, 900.0));
        assert!(s.settings.window.maximized);
        let _ = s.update(Message::WindowMoved(Point::new(5.0, 5.0)));
        assert_eq!(
            s.settings.window.x, None,
            "a maximised window's place is not its own"
        );
    }

    #[test]
    fn the_window_opens_on_a_screen_even_when_it_was_saved_off_one() {
        use lucidra_core::placement::Rect;
        let mut settings = Settings::default();
        (settings.window.x, settings.window.y) = (Some(722), Some(100));
        (settings.window.width, settings.window.height) = (1440.0, 900.0);
        let hd = Monitor {
            work: Rect::new(0.0, 0.0, 1920.0, 1032.0),
            primary: true,
        };
        let w = State::window_settings(&settings, &[hd]);
        assert!(
            matches!(w.position, window::Position::Specific(p) if p == Point::new(480.0, 100.0))
        );
        assert_eq!(w.size, Size::new(1440.0, 900.0));
        // the platform knows no monitors: as saved
        let w = State::window_settings(&settings, &[]);
        assert!(
            matches!(w.position, window::Position::Specific(p) if p == Point::new(722.0, 100.0))
        );
    }

    #[test]
    fn idle_subscribes_to_events_only() {
        // (no timer: one event listener, plus the OS theme in System mode)
        let mut s = State::new(Settings::default());
        let _ = s.update(Message::Mode(ThemeMode::Dark));
        assert!(s.measure.is_none());
        let _ = s.subscription();
    }
}
