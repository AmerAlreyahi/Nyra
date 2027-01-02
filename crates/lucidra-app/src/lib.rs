// SPDX-License-Identifier: GPL-3.0-or-later
//! Lucidra's app shell: the library window (sidebar, top bar, content card), navigation with a
//! back / forward stack, the Settings dialog, the shortcut sheet, i18n and remembered settings.
//! The binary (`main.rs`) only parses its flags and runs [`run`].
pub mod activity;
pub mod app;
pub mod cast;
pub mod cds;
pub mod context;
pub mod covers;
pub mod current;
#[cfg(windows)]
pub mod direct3d;
pub mod fades;
pub mod files;
pub mod film_frames;
pub mod fullscreen;
pub mod grid;
mod hide;
pub mod hover;
pub mod i18n;
pub mod instance;
pub mod jobs;
mod keys;
pub mod library;
pub mod lively;
pub mod look_fade;
pub mod music_filter;
pub mod network;
pub mod notes;
pub mod onboarding;
pub mod origin;
pub mod os_media;
pub mod player;
pub mod prefs;
pub mod reflow;
pub mod route;
pub mod sample;
pub mod saver;
pub mod search_window;
pub mod select;
pub mod servers;
pub mod settings_order;
pub mod settings_search;
pub mod smart;
pub mod storage;
pub mod trace;
pub mod trash;
pub mod trash_clock;
pub mod undo;
pub mod updates;
pub mod video;
pub mod view;
pub mod viewer;
pub mod warm;
#[cfg(test)]
#[path = "wire_tests.rs"]
mod wire_tests;
pub mod zoom;

pub use app::{Message, Options, State};

/// Runs the library window until it closes.
pub fn run(options: Options) -> iced::Result {
    use lucidra_core::scale::InterfaceSize;
    // the bundled faces (Inter, Noto Sans Arabic, JetBrains Mono, the icons) into iced's font system
    // a new version that never started well is put back before anything else (ADR 0026 §8)
    if !options.no_settings && updates::boot(lucidra_core::paths::cache_dir()) {
        return Ok(());
    }
    lucidra_kit::text::load();
    let mut start = app::load(&options);
    let monitors = lucidra_platform::monitors::work_areas();
    let at = lucidra_core::placement::place(&start.settings.window, &monitors);
    // (the interface size of the screen it opens on, before anything is laid out or decoded for it;
    // learnt from the open window it came late, and the first photo was made three times)
    let a = &mut start.settings.appearance;
    if let (InterfaceSize::Auto, Some(m)) = (a.interface_size, at.monitor(&monitors)) {
        a.auto_percent = a.interface_size.percent(Some(m.screen), a.auto_percent);
    }
    start.opens_at =
        lucidra_platform::monitors::scale().map(|s| (at.opens_at(&monitors).into(), s));
    let window = State::window_settings(&start.settings, &monitors);
    if !options.open.is_empty() {
        iced_winit::reveal::hold(lucidra_kit::motion::OPEN_HOLD);
    }
    let boot_options = options.clone();
    let boot = move || State::start(start.clone(), &boot_options);
    iced::application(boot, State::update, view::view)
        .title(|_: &State| lucidra_core::APP_NAME.to_string())
        .subscription(State::subscription)
        // Interface size (Auto: the UI takes a similar share of every screen)
        .scale_factor(State::scale_factor)
        .theme(State::iced_theme)
        .style(|_: &State, _| iced::theme::Style {
            background_color: lucidra_kit::themes::c().sidebar,
            text_color: lucidra_kit::themes::c().text,
        })
        // (`--tray`: where a tray exists the window starts hidden; elsewhere it opens and
        // minimises, `State::start_hidden`)
        .window(iced::window::Settings {
            visible: !(options.tray && lucidra_platform::tray::AVAILABLE),
            ..window
        })
        .default_font(lucidra_kit::text::ui_font())
        .antialiasing(true)
        .run()
}
