// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;

/// AC-UXF-4 (review): the grid scroll-back after the Viewer closes works on the Folders page
/// as it does on the Timeline: a photo far below the fold sends a scroll task, one already
/// on screen sends none.
#[test]
fn ac_uxf_4_closing_the_viewer_scrolls_a_folder_grid_to_the_photo() {
    use crate::library::{Which, tests::catalog};
    let units = |at: usize| {
        let mut s = State::new(settings::Settings::default());
        s.library.show(catalog(5000));
        let _ = s.update(Message::Go(Route::Folders));
        s.library.folder = Some(0);
        let which = Which::Folder(0);
        let _ = s
            .library
            .layout(which, 1200.0, lucidra_core::settings::GridLayout::Square);
        s.library.scroll.insert(which, (0.0, 900.0, 1200.0));
        assert_eq!(s.shown_grid(), Some(which));
        let cat = s.library.catalog.clone().unwrap();
        let id = s.library.items_of(which)[at];
        s.viewer.shown = true;
        s.viewer.files = vec![cat.path(id).unwrap()];
        s.viewer.index = 0;
        assert_eq!(s.shown_grid(), None, "the Viewer covers the grid");
        s.update(Message::Viewer(viewer::Msg::Library)).units()
    };
    assert!(
        units(4000) > units(1),
        "a far photo scrolls the grid, a near one does not"
    );
}

/// AC-UXF-4 (break B8): back to the very first photo from a grid scrolled far down is a
/// scroll to the top (not a stale offset); the same photo already on screen sends none.
#[test]
fn ac_uxf_4_closing_the_viewer_on_the_first_photo_scrolls_back_to_the_top() {
    use crate::library::{Which, tests::catalog};
    let units = |scrolled: f32| {
        let mut s = State::new(settings::Settings::default());
        s.library.show(catalog(5000));
        let which = Which::Timeline;
        let _ = s
            .library
            .layout(which, 1200.0, lucidra_core::settings::GridLayout::Justified);
        s.library.scroll.insert(which, (scrolled, 900.0, 1200.0));
        let cat = s.library.catalog.clone().unwrap();
        let id = s.library.items_of(which)[0];
        s.viewer.shown = true;
        s.viewer.files = vec![cat.path(id).unwrap()];
        s.viewer.index = 0;
        s.update(Message::Viewer(viewer::Msg::Library)).units()
    };
    assert!(units(5000.0) > units(0.0), "the grid goes back to the top");
}

/// Review (motion-rest, High): "Remove" confirmed once removes the folder once; the same
/// message again (a second click on the dialog's fading copy) or one for another folder does
/// nothing.
#[test]
fn review_remove_folder_is_confirmed_once() {
    let mut s = State::new(settings::Settings::default());
    let _ = s.update(Message::RemoveFolderConfirmed(1));
    assert_eq!(s.library.sent_count(), 0, "no dialog open: nothing removed");
    s.modal = Modal::RemoveFolder(1, None);
    let _ = s.update(Message::RemoveFolderConfirmed(2));
    assert_eq!(
        s.library.sent_count(),
        0,
        "another folder's confirm: nothing"
    );
    let _ = s.update(Message::RemoveFolderConfirmed(1));
    assert_eq!(s.library.sent_count(), 1);
    assert_eq!(s.modal, Modal::None);
    let _ = s.update(Message::RemoveFolderConfirmed(1));
    assert_eq!(
        s.library.sent_count(),
        1,
        "the second click removes nothing"
    );
}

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

/// AC-SCALE-2: a monitor size (as iced reports it: divided by the app's own factor too)
/// recomputes Auto; moving to another monitor recomputes again; the layout's window follows
/// at once, the percent is remembered, the Viewer gets the new device scale.
#[test]
fn ac_scale_2_monitor_change_recomputes() {
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1440.0, 860.0);
    assert_eq!(
        s.ui_percent(),
        100,
        "no monitor known: the last one's (100)"
    );
    // the 1080p monitor at 100 %, the app at 100 %: iced says 1920 × 1080
    let _ = s.update(Message::MonitorSize(Some(Size::new(1920.0, 1080.0))));
    assert_eq!(s.ui_percent(), 120);
    assert_eq!(s.settings.appearance.auto_percent, 120, "remembered");
    assert!((s.scale_factor() - 1.2).abs() < 1e-6);
    assert!(
        (s.window_size.width - 1200.0).abs() < 0.01,
        "the UI's window shrinks"
    );
    // the same monitor reported again at 120 % (1600 × 900): stable, no loop
    let _ = s.update(Message::MonitorSize(Some(Size::new(1600.0, 900.0))));
    assert_eq!(s.ui_percent(), 120);
    // to the laptop: 2880 × 1800 at 200 % = 1440 × 900, reported at 120 %: 1200 × 750
    let _ = s.update(Message::Rescaled(2.0));
    assert!((s.device_scale() - 2.4).abs() < 1e-6, "OS 200 % × 120 %");
    let _ = s.update(Message::MonitorSize(Some(Size::new(1200.0, 750.0))));
    assert_eq!(s.ui_percent(), 100);
    assert!((s.device_scale() - 2.0).abs() < 1e-6);
    assert_eq!(
        s.player.scale, 2.0,
        "the Player draws for the new device scale"
    );
}

/// AC-SCALE-3: a manual size wins over Auto on any monitor; Reduce transparency turns the
/// glass off; both are remembered.
#[test]
fn ac_scale_3_manual_size_wins() {
    use lucidra_core::scale::InterfaceSize;
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::MonitorSize(Some(Size::new(2560.0, 1440.0))));
    assert_eq!(s.ui_percent(), 150);
    let _ = s.update(Message::InterfaceSize(InterfaceSize::Percent(110)));
    assert_eq!(s.ui_percent(), 110);
    let _ = s.update(Message::MonitorSize(Some(Size::new(1300.0, 800.0))));
    assert_eq!(s.ui_percent(), 110, "the monitor does not matter");
    assert_eq!(
        s.settings.appearance.interface_size,
        InterfaceSize::Percent(110)
    );
    // (the kit's glass switch is process-wide and every test's `apply` sets it from its own
    // settings, so the setting `apply` follows is what is checked; CI run 47824381635)
    let _ = s.update(Message::ReduceTransparency(true));
    assert!(s.settings.appearance.reduce_transparency);
    let _ = s.update(Message::ReduceTransparency(false));
    assert!(!s.settings.appearance.reduce_transparency);
}

/// AC-GS-1: choosing a glass style is saved in the settings (what `apply` hands the kit; the
/// kit's style is process-wide and every test's `apply` sets it, so the setting is what is
/// checked, as for Reduce transparency above).
#[test]
fn ac_gs_1_choosing_a_glass_style_is_kept() {
    let mut s = State::new(Settings::default());
    assert_eq!(s.settings.appearance.glass, None, "never chosen");
    assert_eq!(s.glass_style(), GlassStyle::Tinted, "the default");
    for choice in [GlassStyle::Liquid, GlassStyle::Smoked, GlassStyle::Tinted] {
        let _ = s.update(Message::Glass(choice));
        assert_eq!(s.settings.appearance.glass, Some(choice));
        assert_eq!(s.glass_style(), choice);
    }
}

/// AC-GS-9 / AC-OLED-6: the OLED mode with no choice made renders Smoked (what `apply` hands
/// the kit and the Settings control shows); a choice wins on every theme.
#[test]
fn ac_gs_9_oled_is_smoked_until_a_style_is_chosen() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    assert_eq!(s.theme().id, "oled");
    assert_eq!(s.glass_style(), GlassStyle::Smoked);
    // (what `update`'s `apply` hands the kit; the kit's own switch is process-wide and every
    // test sets it, so it is not read here)
    assert_eq!(s.kit_glass(), lucidra_kit::glass::Style::Smoked);
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    assert_eq!(
        s.glass_style(),
        GlassStyle::Tinted,
        "other themes stay Tinted"
    );
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    let _ = s.update(Message::Glass(GlassStyle::Tinted));
    assert_eq!(s.glass_style(), GlassStyle::Tinted, "a choice wins in OLED");
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    assert_eq!(s.glass_style(), GlassStyle::Tinted);
}

/// AC-GS-9: clicking the style already shown (nothing chosen yet) is not a choice: OLED,
/// click Smoked, then Dark still shows Tinted; Sapphire, click Tinted, then OLED still
/// shows Smoked; and nothing is saved.
#[test]
fn ac_gs_9_clicking_the_shown_style_is_not_a_choice() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    let _ = s.update(Message::Glass(GlassStyle::Smoked));
    assert_eq!(s.settings.appearance.glass, None, "not saved as a choice");
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    assert_eq!(s.glass_style(), GlassStyle::Tinted);
    let _ = s.update(Message::Glass(GlassStyle::Tinted));
    assert_eq!(s.settings.appearance.glass, None);
    let _ = s.update(Message::Mode(ThemeMode::Oled));
    assert_eq!(s.glass_style(), GlassStyle::Smoked);
    // a different style is a choice, and then the same click is saved too
    let _ = s.update(Message::Glass(GlassStyle::Liquid));
    let _ = s.update(Message::Glass(GlassStyle::Smoked));
    assert_eq!(s.settings.appearance.glass, Some(GlassStyle::Smoked));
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
    // AC-SR-1: Ctrl+F focuses the search field too
    is(msg(key(ch("f"), ctrl), Ignored), "Some(FocusSearch)");
    // owner 2026-12-12: Ctrl+C copies the Viewer's picture; a text field's own Ctrl+C wins
    is(msg(key(ch("c"), ctrl), Ignored), "Some(CopyKey)");
    is(msg(key(ch("c"), ctrl), Captured), "None");
    // AC-FP-9: K / J / L and Ctrl+Shift+P (the floating player)
    let none = keyboard::Modifiers::empty();
    is(
        msg(key(ch("k"), none), Ignored),
        "Some(PlayerKey(PlayPause))",
    );
    is(
        msg(key(ch("j"), none), Ignored),
        "Some(PlayerKey(SeekBack))",
    );
    is(
        msg(key(ch("l"), none), Ignored),
        "Some(PlayerKey(SeekForward))",
    );
    is(msg(key(ch("k"), none), Captured), "None");
    // review: not while a text field has the focus (AC-FP-9)
    is(
        msg(key(ch("P"), ctrl | keyboard::Modifiers::SHIFT), Captured),
        "None",
    );
    is(
        msg(key(ch("P"), ctrl | keyboard::Modifiers::SHIFT), Ignored),
        "Some(Current(Toggle))",
    );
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
    // Ctrl+← / Ctrl+→: previous / next track (the player)
    is(
        msg(key(Key::Named(Named::ArrowLeft), ctrl), Ignored),
        "Some(PlayerKey(Previous))",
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
        "Some(MouseNav(true))",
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

/// AC-UXF-3 (review): a film over the Viewer takes the history's Forward (the Viewer is not
/// what the user sees).
#[test]
fn ac_uxf_3_forward_works_under_a_film_over_the_viewer() {
    let (mut s, _fake) = film_playing();
    s.video.mini = true;
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Back);
    assert_eq!(s.route(), Route::Timeline, "back one step");
    s.viewer.shown = true;
    s.video.mini = false;
    assert!(s.video.covers(), "the film covers the window");
    let _ = s.update(Message::Forward);
    assert_eq!(s.route(), Route::Music, "history forward");
}

/// AC-UXF-3: in the Viewer the mouse's Back / Forward are the previous / next photo and leave
/// the history alone; elsewhere they are Back / Forward; the last Esc returns to the library.
#[test]
fn ac_uxf_3_mouse_buttons_and_esc_in_the_viewer() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Opened(window::Id::unique()));
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Back);
    assert_eq!(s.route(), Route::Timeline);
    let _ = s.update(Message::MouseNav(false));
    assert_eq!(
        s.route(),
        Route::Music,
        "outside the Viewer: history forward"
    );
    let _ = s.update(Message::MouseNav(true));
    let files: Vec<std::path::PathBuf> =
        (0..3).map(|i| format!("/nowhere/{i}.jpg").into()).collect();
    let _ = s
        .viewer
        .open_list(files, 1, iced::Size::new(800.0, 600.0), None);
    let _ = s.update(Message::MouseNav(false));
    assert_eq!(s.viewer.index, 2, "forward: the next photo");
    let _ = s.update(Message::MouseNav(true));
    let _ = s.update(Message::MouseNav(true));
    assert_eq!(s.viewer.index, 0, "back: the previous photo");
    assert_eq!(
        s.route(),
        Route::Timeline,
        "the history behind it did not move"
    );
    let _ = s.update(Message::Forward);
    assert_eq!(
        s.route(),
        Route::Timeline,
        "Alt+→ in the Viewer leaves the history alone"
    );
    let _ = s.update(Message::Escape);
    assert!(
        !s.viewer.shown,
        "Esc with nothing left to close returns to the library"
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

/// AC-ML-5 DOCK: the distance a drop leaves between the pointer's place and the new corner.
#[test]
fn ac_ml_5_the_float_left_edge_follows_a_drag_and_each_corner() {
    use lucidra_core::settings::Corner;
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.window_size = Size::new(1280.0, 800.0);
    let inset = lucidra_kit::float_player::INSET;
    let (a, b) = (
        s.float_left(Corner::Start, 0.0),
        s.float_left(Corner::End, 0.0),
    );
    assert_eq!(a, inset);
    assert!(b > a, "the end corner is further along");
    let dragged = s.float_left(Corner::Start, 200.0);
    assert_eq!(dragged, inset + 200.0);
    assert!(
        dragged - b < 0.0,
        "let go left of the end corner: it glides right"
    );
}

/// AC-ML-5 DOCK (review): a drop into the other corner wires `dock_from` with the distance
/// between where it was let go and the new corner, and it glides to 0; a drop in its own corner
/// starts nothing.
#[test]
fn ac_ml_5_a_drop_in_the_other_corner_starts_the_dock_glide() {
    use crate::player::Track;
    use lucidra_core::settings::Corner;
    use lucidra_kit::motion::Moving;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1280.0, 800.0);
    s.player.queue.add([Track::new("/m/a.flac".into())]);
    s.player.queue.set_current(0);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!(s.settings.player.corner, Corner::End);
    let mid = s.window_size.width / 2.0;
    // a drag that ends in its own corner: no glide
    s.current.drag = Some(current::Drag {
        from: Some(mid),
        at: mid + 300.0,
    });
    let _ = s.update(Message::Current(current::Msg::Dropped));
    assert!(!s.current.dock.moving(s.now), "same corner: nothing");
    // let go a little past the middle: it changes corner and settles from where it was let go
    s.current.drag = Some(current::Drag {
        from: Some(mid),
        at: 200.0,
    });
    let _ = s.update(Message::Current(current::Msg::Dropped));
    assert_eq!(s.settings.player.corner, Corner::Start);
    let from = s.current.dock.get(0, s.now);
    assert!(from != 0.0 && s.current.dock.moving(s.now), "from {from}");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    let (a, d) = (s.animating(), s.current.dock.get(0, s.now));
    assert!(!a && d == 0.0, "settled: animating {a}, dock {d}");
}

/// AC-UXF-7: a copy that worked says "Copied" for a moment, and the note goes by itself; a
/// failed launch says so in the failure line.
#[test]
fn ac_uxf_7_copied_note_and_failure_line() {
    use crate::activity::{Msg, notices::TOAST_FOR};
    let mut s = State::new(Settings::default());
    assert!(s.activity.notices.toast.is_none());
    let _ = s.update(Message::Ctx(context::Msg::Copied(Ok(
        lucidra_platform::clipboard::Copied::Files,
    ))));
    let (_, at) = s
        .activity
        .notices
        .toast
        .expect("a copy that worked shows the note");
    let _ = s.update(Message::Activity(Msg::Beat(at + TOAST_FOR / 2)));
    assert!(s.activity.notices.toast.is_some(), "it stays a moment");
    let _ = s.update(Message::Activity(Msg::Beat(at + TOAST_FOR)));
    assert!(s.activity.notices.toast.is_none(), "and goes");
    // the info panel's Copy path is a copy too
    s.viewer.files = vec!["/p/a.jpg".into()];
    s.viewer.shown = true;
    let _ = s.update(Message::Viewer(viewer::Msg::CopyPath));
    assert!(s.activity.notices.toast.is_some());
    // a Show in folder that did not work: the failure line, with its words
    let _ = s.update(Message::Ctx(context::Msg::Launched(
        false,
        Err(lucidra_platform::reveal::Failure::Failed),
    )));
    assert!(s.ctx_failed.is_some());
}

/// AC-SR-1: a dialog covers the title bar, so Ctrl+K has no field to focus there and does not
/// close the open dialog for it.
#[test]
fn ac_sr_1_ctrl_k_does_nothing_while_a_dialog_covers_the_search_field() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::FocusSearch);
    assert!(matches!(s.modal, Modal::Settings(_)));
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
    let _ = s.update(Message::SettingsSearch("interface size".into()));
    let _ = s.update(Message::SearchMove(1));
    let _ = s.update(Message::SearchMove(-1));
    let _ = s.update(Message::SettingsSearchGo);
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Appearance));
    assert_eq!(s.mark.map(|m| m.0), Some(Spot::InterfaceSize));
    // AC-UXF-7: the query survives the page switch, and Esc clears it
    assert!(s.find.open() && s.find.query == "interface size");
    let _ = s.update(Message::SettingsPage(SettingsPage::Library));
    assert_eq!(
        s.find.query, "interface size",
        "a page switch keeps the query"
    );
    let _ = s.update(Message::EscapeCaptured);
    assert!(!s.find.open());
    let _ = s.update(Message::SettingsSearch("interface size".into()));
    let _ = s.update(Message::SettingsSearchGo);
    // the mark goes after a moment (the beat runs only while it is there)
    let later = Instant::now() + settings_search::MARK;
    let _ = s.update(Message::MarkTick(later));
    assert_eq!(s.mark, None);
    // a click on a hit
    let _ = s.update(Message::SettingsSearch("jellyfin".into()));
    let _ = s.update(Message::SettingsSearchPick(0));
    assert_eq!(s.modal, Modal::Settings(SettingsPage::Sources));
    assert_eq!(s.mark.map(|m| m.0), Some(Spot::Server(2)));
    // the query is still there: the first Esc clears it, the next closes the dialog
    let _ = s.update(Message::Escape);
    assert!(matches!(s.modal, Modal::Settings(_)) && !s.find.open());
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
    let _ = s.update(Message::ToggleGroup(Group::Tidy));
    assert!(!s.group_open(Group::Tidy));
    assert_eq!(s.settings.sidebar.closed_groups, ["tidy"]);
    let _ = s.update(Message::ToggleGroup(Group::Tidy));
    assert!(s.group_open(Group::Tidy));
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

/// Owner, 2026-12-22: Windows reports a minimised window as 160 x 28 and not maximised; Nyra saved
/// that, and the next start forgot the window. A small Player window is a real one: it counts.
#[test]
fn owner_2026_12_22_a_minimised_window_is_not_remembered() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Maximized(Size::new(1500.0, 900.0), false));
    let _ = s.update(Message::Maximized(Size::new(2560.0, 1400.0), true));
    let _ = s.update(Message::Maximized(Size::new(160.0, 28.0), false));
    assert!(s.settings.window.maximized, "still maximised");
    assert_eq!(
        (s.settings.window.width, s.settings.window.height),
        (1500.0, 900.0)
    );
    // the Player's least window: not maximised any more, the library's size kept
    let _ = s.update(Message::Maximized(crate::video::PLAYER_MIN, false));
    assert!(!s.settings.window.maximized);
    assert_eq!(s.settings.window.size(), (1500.0, 900.0));
}

#[test]
fn the_window_opens_on_a_screen_even_when_it_was_saved_off_one() {
    use lucidra_core::placement::Rect;
    let mut settings = Settings::default();
    (settings.window.x, settings.window.y) = (Some(722), Some(100));
    (settings.window.width, settings.window.height) = (1440.0, 900.0);
    let hd = Monitor {
        work: Rect::new(0.0, 0.0, 1920.0, 1032.0),
        screen: (1920.0, 1032.0),
        primary: true,
    };
    let w = State::window_settings(&settings, &[hd]);
    assert!(matches!(w.position, window::Position::Specific(p) if p == Point::new(480.0, 100.0)));
    assert_eq!(w.size, Size::new(1440.0, 900.0));
    // the platform knows no monitors: as saved
    let w = State::window_settings(&settings, &[]);
    assert!(matches!(w.position, window::Position::Specific(p) if p == Point::new(722.0, 100.0)));
}

/// Owner 2026-12-15: Alt+Tab and the taskbar preview showed the system's blank icon; the window
/// carries the app icon.
#[test]
fn the_window_carries_the_app_icon() {
    assert!(
        State::window_settings(&Settings::default(), &[])
            .icon
            .is_some()
    );
}

#[test]
fn a_second_bar_press_soon_after_maximises_instead_of_dragging() {
    let t = Instant::now();
    assert!(!is_double_click(None, t));
    assert!(is_double_click(Some(t), t + Duration::from_millis(300)));
    assert!(!is_double_click(Some(t), t + Duration::from_millis(900)));
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Opened(window::Id::unique()));
    let drag = Chrome::Caption(Caption::Drag);
    let _ = s.chrome(drag, t);
    assert_eq!(s.last_bar_press, Some(t), "the first press drags");
    let _ = s.chrome(drag, t + Duration::from_millis(250));
    assert_eq!(s.last_bar_press, None, "the second one maximises");
    let _ = s.chrome(drag, t + Duration::from_millis(500));
    assert!(s.last_bar_press.is_some(), "a third one drags again");
}

/// AC-UXF-1 (break B1): the song stage collapsed from a hovered top bar and opened again
/// (through the app's own messages) starts with no region held.
#[test]
fn ac_uxf_1_a_song_stage_collapsed_and_reopened_forgets_the_hover() {
    let mut s = State::new(Settings::default());
    s.player.queue.add([player::Track::new("/m/a.flac".into())]);
    s.player.queue.play(0);
    let _ = s.update(Message::Current(current::Msg::Toggle));
    assert!(s.song_expanded());
    s.current.over.set(current::region::TOP, true);
    let _ = s.update(Message::Current(current::Msg::Collapse));
    let _ = s.update(Message::Current(current::Msg::Toggle));
    assert!(s.song_expanded());
    assert!(
        !s.current.over.any(),
        "a stage that opens anew holds nothing"
    );
}

/// AC-UXF-1 (break B3): what closes a menu (Esc, a click outside) starts the idle clock again:
/// the Viewer's and the film's chrome stay for a full IDLE after it.
#[test]
fn ac_uxf_1_closing_a_menu_restarts_the_idle_clock() {
    let old = Instant::now() - viewer::IDLE;
    // the Viewer's zoom menu, closed by Esc
    let mut s = State::new(Settings::default());
    s.viewer.shown = true;
    s.viewer.chrome = true;
    s.viewer.files = vec!["a.jpg".into()];
    s.viewer.menu = true;
    s.viewer.last_move = old;
    let _ = s.update(Message::Escape);
    assert!(!s.viewer.menu);
    let _ = s.update(Message::Viewer(viewer::Msg::Beat(Instant::now())));
    assert!(
        s.viewer.chrome,
        "the Viewer's chrome stays after the menu closed"
    );
    // the film's speed menu, closed by Esc
    let (mut s, _f) = film_playing();
    s.video.chrome = true;
    let _ = s.update(Message::Video(video::Msg::Menu(video::Menu::More)));
    s.video.last_move = old;
    let _ = s.update(Message::Escape);
    assert!(s.video.menu.is_none());
    let _ = s.update(Message::Video(video::Msg::Beat(Instant::now())));
    assert!(
        s.video.chrome,
        "the film's chrome stays after the menu closed"
    );
    // a context menu closed by a press outside
    let (mut s, _f) = film_playing();
    s.video.chrome = true;
    let at = iced::Point::new(10.0, 10.0);
    let _ = s.update(Message::Ctx(context::Msg::Open(
        Place::VideoStage,
        at,
        false,
    )));
    assert!(s.ctx.is_some(), "the menu opened");
    {
        s.video.last_move = old;
        let _ = s.update(Message::Ctx(context::Msg::Close));
        let _ = s.update(Message::Video(video::Msg::Beat(Instant::now())));
        assert!(s.video.chrome, "a closed context menu restarts the clock");
    }
}

/// AC-FP-11: a paused pill on screen asks for no timer and no frames (idle CPU ~0 %).
#[test]
fn ac_fp_11_an_idle_pill_needs_no_timer() {
    let mut s = State::new(Settings::default());
    s.player.queue.add([player::Track::new("/m/a.flac".into())]);
    s.player.queue.play(0);
    let later = Instant::now() + Duration::from_secs(1);
    let _ = s.update(Message::Current(current::Msg::Frame(later)));
    assert!(s.float_shown().is_some());
    assert!(!s.current.moving(), "no frames");
    assert!(!s.current.needs_beat(s.song_may_hide()), "no beat");
    assert!(!s.video.needs_beat());
}

/// AC-ML-7: one shared frame clock: nothing is subscribed at rest, an animation (a dialog
/// opening, then a menu) turns it on, and it is off again once everything has settled.
#[test]
fn ac_ml_7_the_one_frame_clock_runs_only_while_something_moves() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    assert!(!s.animating(), "idle: no frame clock");
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.animating(), "a dialog is opening");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.animating(), "settled: the clock stops");
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.animating(), "and it is closing");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(4)));
    assert!(!s.animating());
    // reduced motion: nothing ever runs
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::ToggleShortcuts);
    assert!(!s.animating());
    lucidra_kit::motion::set_reduced(false);
    let _ = s.subscription();
}

/// The identity of each recipe of a subscription (what iced compares to keep or replace it).
fn recipes<T: 'static>(sub: iced::Subscription<T>) -> Vec<u64> {
    use iced::advanced::subscription::{Hasher, into_recipes};
    use std::hash::Hasher as _;
    into_recipes(sub)
        .into_iter()
        .map(|r| {
            let mut h = Hasher::default();
            r.hash(&mut h);
            h.finish()
        })
        .collect()
}

/// AC-OL-3: with nothing animating the app subscribes to no frame clock at all (idle CPU ~0 %,
/// no timer, no redraw loop); while something moves it is the window's own redraw, so animations
/// follow the screen's refresh.
#[test]
fn ac_ol_3_no_frame_subscription_at_rest_and_the_screens_while_moving() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let screen = recipes(iced::window::frames().map(Message::Tick));
    let mut s = State::new(Settings::default());
    assert!(!s.animating());
    assert!(
        !recipes(s.subscription()).contains(&screen[0]),
        "at rest: no frame clock"
    );
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.animating());
    assert!(
        recipes(s.subscription()).contains(&screen[0]),
        "moving: the window's frames"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(
        !recipes(s.subscription()).contains(&screen[0]),
        "settled: the clock is gone again"
    );
}

/// AC-ML-3: a navigation slides the page (`PAGE`): the page on screen and the one that left it
/// are both drawn for the length of the switch, then only the new one; the frame clock runs
/// exactly that long; Back comes from the other side; reduced motion is instant.
#[test]
fn ac_ml_3_a_navigation_slides_the_page_and_the_clock_stops_after() {
    // (a test beside this one may set the app to Arabic, where the page comes from the left)
    let _ltr = lucidra_kit::dir::scope(false);
    let words = |s: &State| lucidra_kit::testing::shot::texts(crate::view::view(s)).join("|");
    let prep = || {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::glass::assume_hardware();
        lucidra_kit::motion::set_reduced(false);
    };
    prep();
    let mut s = State::new(Settings::default());
    let (a, b) = (Route::Albums, Route::Wallpapers);
    let _ = s.update(Message::Go(a));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert!(!s.animating());
    prep();
    let before = words(&s);
    assert!(
        before.contains(soon(a)) && !before.contains(soon(b)),
        "{before}"
    );
    prep();
    let _ = s.update(Message::Go(b));
    assert!(s.animating(), "the page is sliding");
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(60)));
    prep();
    let mid = words(&s);
    // (the leaving page is drawn but inert: operations, so `texts`, do not see it)
    assert!(
        mid.contains(soon(b)),
        "the new page is live while it slides: {mid}"
    );
    assert!(
        s.pages.offset(s.now) > 0.0,
        "forward comes from the end edge"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(600)));
    assert!(!s.animating(), "settled: the clock stops");
    prep();
    let after = words(&s);
    assert!(
        after.contains(soon(b)) && !after.contains(soon(a)),
        "{after}"
    );
    // Back: the page comes from the start edge (the new page's offset is negative in LTR)
    prep();
    let _ = s.update(Message::Back);
    assert_eq!(s.route(), a);
    assert!(
        s.pages.offset(s.now) < 0.0,
        "back slides in from the start edge"
    );
    // reduced motion: instant
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::Go(b));
    assert!(!s.animating());
    lucidra_kit::motion::set_reduced(false);
}

/// The headline of a page that is not built yet (it shows on that page only, not in the sidebar).
fn soon(route: Route) -> &'static str {
    let s = crate::i18n::s();
    match route {
        Route::Albums => s.soon_albums,
        _ => s.soon_wallpapers,
    }
}

/// AC-ML-3: collapsing the sidebar and closing a group move (EXPAND): the frame clock runs while
/// they do and stops after; reduced motion is instant.
#[test]
fn ac_ml_3_the_sidebar_and_its_groups_animate_and_the_clock_stops() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    assert!(!s.animating());
    let _ = s.update(Message::ToggleSidebar);
    assert!(s.animating(), "the card is turning into the rail");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.animating());
    let _ = s.update(Message::ToggleGroup(Group::Tidy));
    assert!(s.animating(), "a group is closing");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.animating());
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::ToggleSidebar);
    let _ = s.update(Message::ToggleGroup(Group::Tidy));
    assert!(!s.animating(), "reduced motion: at once");
    lucidra_kit::motion::set_reduced(false);
}

/// AC-ML-3 / AC-ACT-1d: the pill's bar glides to each share (GLIDE) and the clock stops after;
/// the model keeps the run until the last event, which ends it.
#[test]
fn ac_ml_3_the_pills_bar_glides_and_the_clock_stops() {
    use crate::library::{Inbox, Msg};
    use lucidra_library::{Event, Progress};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let p = |done| Progress {
        root: 1,
        of: 1,
        done_roots: 0,
        found: 100,
        done,
        changed: 0,
        walked: true,
        paused: false,
    };
    let at = s.now;
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Progress(p(
        0,
    ))))));
    assert!(s.activity.indexing.is_some(), "the run is in the model");
    let _ = s.update(Message::Tick(at + Duration::from_secs(2)));
    assert!(!s.animating(), "at rest: no clock");
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Progress(p(
        50,
    ))))));
    let t = s.now;
    let mid = s.index_share.get(0, t + Duration::from_millis(60));
    assert!(mid > 0.0 && mid < 0.55, "the bar glides: {mid}");
    assert!(s.animating());
    let _ = s.update(Message::Tick(t + Duration::from_secs(2)));
    assert!((s.index_share.get(0, s.now) - 0.5).abs() < 0.01);
    let _ = s.update(Message::Library(Msg::In(Inbox::Event(Event::Idle))));
    assert!(
        s.activity.indexing.is_none(),
        "nothing changed: no announcement"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.animating());
}

/// AC-ML-3 (GLIDE): the sidebar's open mark is handed from the row the page leaves to the row it
/// reaches (both partly lit on the way) and the clock stops after.
#[test]
fn ac_ml_3_the_open_rows_mark_glides_to_the_next_row() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    assert_eq!((s.lit(Route::Timeline), s.lit(Route::Folders)), (1.0, 0.0));
    let _ = s.update(Message::Go(Route::Folders));
    assert!(s.animating());
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(60)));
    let (from, to) = (s.lit(Route::Timeline), s.lit(Route::Folders));
    assert!(
        from > 0.0 && from < 1.0 && to > 0.0 && to < 1.0,
        "{from} {to}"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert_eq!((s.lit(Route::Timeline), s.lit(Route::Folders)), (0.0, 1.0));
    assert!(!s.animating());
}

/// AC-ML-4 (GLIDE): a segmented control's thumb glides from the old option to the new one
/// (the Timeline's layout switch, Settings' skip interval) and the clock stops after.
#[test]
fn ac_ml_4_a_segmented_thumb_glides_and_the_clock_stops() {
    use crate::lively::Pick;
    use lucidra_core::settings::GridLayout;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    let next = match s.settings.library.layout {
        GridLayout::Justified => GridLayout::Square,
        _ => GridLayout::Justified,
    };
    let _ = s.update(Message::Library(library::Msg::Layout(next)));
    assert!(s.animating());
    let t = s.thumbs.get(Pick::Layout);
    assert_eq!((t.from(), t.to()), (0, 1));
    let mid = t.progress(s.now + Duration::from_millis(70));
    assert!(mid > 0.05 && mid < 0.95, "{mid}");
    // a setting changed on the Settings page glides the same way
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    let _ = s.update(Message::Player(crate::player::Msg::Skip(10)));
    assert!(
        s.animating() && s.thumbs.get(Pick::Skip).to() == 1,
        "{:?}",
        s.settings.player.skip()
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
}

/// AC-ML-5 (CROSSFADE): on the song stage a new track's cover and words fade over the old
/// ones and the clock stops after; opening the stage shows them as they are (no fade of
/// their own); closed, nothing is kept; reduced motion is instant.
#[test]
fn ac_ml_5_the_stage_words_crossfade_on_a_track_change() {
    use crate::player::Track;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.player
        .queue
        .add(["/m/a.flac", "/m/b.flac"].map(|p| Track::new(p.into())));
    s.player.queue.set_current(0);
    let _ = s.update(Message::Current(current::Msg::Toggle));
    assert!(s.song_expanded() && s.stage.value().is_some());
    let _ = s.update(Message::Tick(s.now)); // (the grow begins at its first frame, AC-OL-4)
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating(), "opening: no crossfade of its own");
    s.player.queue.set_current(1);
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(1)));
    assert!(s.animating(), "a new track fades over the old");
    assert_eq!(
        s.stage.value().as_ref().map(|w| w.title.as_str()),
        Some("b"),
        "the new words are current at once"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating(), "the clock stops");
    lucidra_kit::motion::set_reduced(true);
    s.player.queue.set_current(0);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(6)));
    assert!(!s.animating(), "reduced motion: instant");
    lucidra_kit::motion::set_reduced(false);
    let _ = s.update(Message::Current(current::Msg::Collapse));
    assert!(s.stage.value().is_none(), "closed: nothing kept");
}

/// AC-ML-5 (review): the stage's words are rebuilt only when what they are made of changes (a
/// tick or a position update builds none), and the folding copy keeps the words the stage
/// had, even when the queue is cleared as it folds.
#[test]
fn ac_ml_5_the_stage_words_are_kept_for_the_fold_and_not_rebuilt_per_update() {
    use crate::player::Track;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.player
        .queue
        .add(["/m/a.flac", "/m/b.flac"].map(|p| Track::new(p.into())));
    s.player.queue.set_current(0);
    let _ = s.update(Message::Current(current::Msg::Toggle));
    let key = crate::view::song::words_key(&s, crate::i18n::s());
    assert!(key.is_some() && key == s.stage_key);
    s.stage = lucidra_kit::anim::Crossfade::new(None, s.now); // a marker the tick must keep
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(50)));
    assert!(s.stage.value().is_none(), "same inputs: not rebuilt");
    s.player.queue.set_current(1);
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(60)));
    assert!(s.stage.value().is_some(), "a new track: rebuilt");
    // the stage folds, and the queue is cleared while it does
    let _ = s.update(Message::Current(current::Msg::Collapse));
    s.player.queue.clear();
    let _ = s.update(Message::Tick(s.now + Duration::from_millis(40)));
    assert_eq!(
        s.stage_fold.as_ref().map(|w| w.title.as_str()),
        Some("b"),
        "the copy keeps the words it had"
    );
    let _ = crate::view::view(&s);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(s.stage_fold.is_none(), "let go once it is gone");
}

/// AC-ML-5 (GLIDE): the expanded player's Up next | Info tabs share one thumb that glides
/// from the old tab to the new one, and the frame clock stops after.
#[test]
fn ac_ml_5_the_player_tab_thumb_glides_and_the_clock_stops() {
    use crate::current::{Msg, Tab};
    use crate::lively::Pick;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    let _ = s.update(Message::Current(Msg::Tab(Tab::Info)));
    assert!(s.animating());
    let t = s.thumbs.get(Pick::PlayerTab);
    assert_eq!((t.from(), t.to()), (0, 1));
    let mid = t.progress(s.now + Duration::from_millis(70));
    assert!(mid > 0.05 && mid < 0.95, "{mid}");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::Current(Msg::Tab(Tab::UpNext)));
    assert!(!s.animating(), "reduced motion: instant");
    lucidra_kit::motion::set_reduced(false);
}

/// AC-ML-4 (GLIDE): the Timeline's filter chips share one thumb that glides from the old chip
/// to the new one, and the frame clock stops after.
#[test]
fn ac_ml_4_the_filter_chip_thumb_glides_and_the_clock_stops() {
    use crate::lively::Pick;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    let _ = s.update(Message::Library(library::Msg::Filter(
        library::Filter::Videos,
    )));
    assert!(s.animating());
    let t = s.thumbs.get(Pick::Filter);
    assert_eq!((t.from(), t.to()), (0, 2));
    let mid = t.progress(s.now + Duration::from_millis(70));
    assert!(mid > 0.05 && mid < 0.95, "{mid}");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
}

/// AC-ML-4 (GLIDE): a jump to a date glides the scroll offset (the frame clock runs while it
/// does and stops after), and a scroll that is not the glide's own (the wheel) lets it go.
#[test]
fn ac_ml_4_a_jump_to_a_date_glides_the_scroll_and_the_wheel_lets_it_go() {
    use library::{Msg, Which};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        100.0,
        700.0,
        900.0,
    )));
    let _ = s.update(Message::Library(Msg::Jump(2100.0)));
    assert!(s.animating() && s.library.fading());
    let t = s.now;
    let mid = s.library.jump_at(t + Duration::from_millis(80)).unwrap();
    assert!(mid > 100.0 && mid < 2100.0, "{mid}");
    // a frame scrolls to the glide's place, and the wheel in the middle lets it go
    let _ = s.update(Message::Tick(t + Duration::from_millis(80)));
    let _ = s.update(Message::Library(Msg::Scrolled(
        Which::Timeline,
        20.0,
        700.0,
        900.0,
    )));
    assert!(s.library.jump_at(s.now).is_none(), "the wheel took it");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    // an undisturbed jump runs to its end and stops the clock
    let _ = s.update(Message::Library(Msg::Jump(3000.0)));
    assert!(s.animating());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(s.library.jump_at(s.now).is_none() && !s.animating());
}

/// AC-ML-4 (EXPAND): a folder in the Folders tree opens by height: its subfolders' rows grow
/// and the row below the folder moves with them (between its closed and open places), and the
/// clock stops after.
#[test]
fn ac_ml_4_a_folder_opens_by_height_and_the_rows_below_follow() {
    use lucidra_library::{Catalog, Dir, Item, Kind, db::Root};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let dir = |parent: Option<u32>, name: &str, children: Vec<u32>, items: Vec<u32>| Dir {
        root: 0,
        parent,
        name: std::ffi::OsString::from(name),
        children,
        total: items.len() as u32,
        items,
        bytes: 0,
    };
    let mut cat = Catalog {
        roots: vec![Root {
            id: 1,
            path: std::path::PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![
            dir(None, "", vec![1, 3], vec![]),
            dir(Some(0), "alpha", vec![2], vec![]),
            dir(Some(1), "beta", vec![], vec![]),
            dir(Some(0), "gamma", vec![], vec![0]),
        ],
        ..Catalog::default()
    };
    cat.items.push(Item {
        id: [1; 32],
        kind: Kind::Image,
        dir: 3,
        name: std::ffi::OsString::from("a.jpg").into_boxed_os_str(),
        size: 1,
        width: 100,
        height: 100,
        date: 20_400 * 86_400,
        modified: 20_400 * 86_400,
        duration_ms: 0,
        favorite: false,
        file: 0,
    });
    cat.timeline.push(0);
    let mut s = State::new(Settings::default());
    s.library.show(cat);
    let _ = s.update(Message::Go(Route::Folders));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let y_of = |s: &mut State, word: &str, at: Instant| -> Option<f32> {
        let kept = std::mem::replace(&mut s.now, at);
        lucidra_kit::fade::set_cpu(false);
        let size = iced::Size::new(1280.0, 800.0);
        let y = lucidra_kit::testing::shot::texts_at(crate::view::view(s), size)
            .iter()
            .find(|(_, t)| t == word)
            .map(|(b, _)| b.y);
        s.now = kept;
        y
    };
    let at = s.now;
    let closed = y_of(&mut s, "gamma", at).expect("gamma");
    assert!(
        y_of(&mut s, "beta", at).is_none(),
        "closed: no subfolder row"
    );
    let _ = s.update(Message::Library(library::Msg::Toggle(1)));
    assert!(s.animating());
    let t = s.now;
    let mid = y_of(&mut s, "gamma", t + Duration::from_millis(70)).unwrap();
    let _ = s.update(Message::Tick(t + Duration::from_secs(5)));
    assert!(!s.animating());
    let at = s.now;
    let open = y_of(&mut s, "gamma", at).unwrap();
    assert!(open > closed + 25.0, "{closed} {open}");
    assert!(
        mid > closed + 1.0 && mid < open + 1.0,
        "{closed} {mid} {open}"
    );
    assert!(y_of(&mut s, "beta", at).is_some(), "open: its subfolder");
}

/// AC-ML-4 (CROSSFADE): the Timeline's empty state and its grid fade into each other when the
/// library gets its first folder (and from "nothing yet" the body is simply there); the clock
/// stops after.
#[test]
fn ac_ml_4_the_empty_state_and_the_grid_crossfade() {
    use crate::view::library::Body;
    use lucidra_library::{Catalog, Dir, db::Root};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert_eq!(*s.body.value(), Body::Empty);
    assert!(!s.animating(), "from nothing yet it is simply there");
    s.library.show(Catalog {
        roots: vec![Root {
            id: 1,
            path: std::path::PathBuf::from("/pics"),
            added_at: 0,
            last_scan_at: Some(0),
        }],
        root_dirs: vec![0],
        dirs: vec![Dir {
            root: 0,
            parent: None,
            name: std::ffi::OsString::new(),
            children: vec![],
            items: vec![],
            total: 0,
            bytes: 0,
        }],
        ..Catalog::default()
    });
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert_eq!(*s.body.value(), Body::Grid);
    assert!(
        s.animating(),
        "the empty state is fading out under the grid"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
}

/// AC-ML-4 (CROSSFADE): the Videos page's empty state and its grid fade into each other when
/// the first video arrives; the clock stops after.
#[test]
fn ac_ml_4_the_videos_page_crossfades_from_empty_to_grid() {
    use crate::view::library::Body;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.library.show(library::tests::catalog(2));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert_eq!(*s.videos_body.value(), Body::Empty);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    s.library.show(library::tests::catalog(4));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert_eq!(*s.videos_body.value(), Body::Grid);
    assert!(
        s.animating(),
        "the empty state is fading out under the grid"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
}

/// AC-ML-4 (LIST): toggling the sidebar (or resizing the window) changes the grid's width and
/// its tiles glide from the old layout to the new one; the glide ends on the new layout and the
/// clock stops; a filter change is not a reflow; reduced motion makes none.
#[test]
fn ac_ml_4_the_grid_reflows_by_gliding_and_the_clock_stops() {
    use crate::library::{Filter, Msg, Which};
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1440.0, 860.0);
    s.library.show(library::tests::catalog(300));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(
        s.reflow.is_none() && !s.animating(),
        "a first layout is not a reflow"
    );
    let mode = s.settings.library.layout;
    let from = crate::view::library::grid_width(s.content_width(), true).floor();
    let before = s.library.layout(Which::Timeline, from, mode);
    let _ = s.update(Message::ToggleSidebar);
    let to = crate::view::library::grid_width(s.content_width(), true).floor();
    assert!(
        to > from + 100.0,
        "the collapsed sidebar frees room: {from} -> {to}"
    );
    let r = s.reflow.clone().expect("the grid reflows");
    assert_eq!(r.to_w(), to);
    assert!(s.animating());
    let after = s.library.layout(Which::Timeline, to, mode);
    // a tile that moved is between its two places mid-glide, and at the new one after
    let k = (0..300u32)
        .find(|&k| before.place(k).map(|p| p.1) != after.place(k).map(|p| p.1))
        .expect("some tile changes row");
    let (a, b) = (before.place(k).unwrap(), after.place(k).unwrap());
    let mid = r
        .tile(
            &after,
            &crate::library::Ordered::default(),
            k,
            s.now + Duration::from_millis(60),
        )
        .unwrap();
    assert!(
        (mid.1 - a.1) * (mid.1 - b.1) < 0.0 || (mid.0 - a.0) * (mid.0 - b.0) < 0.0,
        "{a:?} {mid:?} {b:?}"
    );
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(s.reflow.is_none() && !s.animating());
    // a filter change is not a reflow
    let _ = s.update(Message::Library(Msg::Filter(Filter::Photos)));
    assert!(s.reflow.is_none());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    // reduced motion: the grid just jumps
    lucidra_kit::motion::set_reduced(true);
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1440.0, 860.0);
    s.library.show(library::tests::catalog(300));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::ToggleSidebar);
    assert!(s.reflow.is_none(), "reflow");
    assert!(!s.animating(), "animating");
    lucidra_kit::motion::set_reduced(false);
}

/// AC-ML-4 (APPEAR): files held over the window show its drop target (it fades in), leaving or
/// dropping hides it (it fades out as a copy), and the clock stops after each.
#[test]
fn ac_ml_4_the_drop_target_appears_while_files_are_held_over() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(1)));
    assert!(!s.drop_over.visible(s.now) && !s.animating());
    let _ = s.update(Message::DropOver(Some(
        lucidra_platform::dropped::Held::Files("/p/beach.jpg".into(), 1),
    )));
    assert!(s.drop_over.on() && s.animating());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(
        s.drop_over.visible(s.now) && !s.animating(),
        "shown at rest"
    );
    let _ = s.update(Message::DropOver(None));
    assert!(!s.drop_over.on() && s.animating(), "it fades out");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.drop_over.visible(s.now) && !s.animating());
    // a drop hides it too
    let _ = s.update(Message::DropOver(Some(
        lucidra_platform::dropped::Held::Files("/p/beach.jpg".into(), 1),
    )));
    let _ = s.update(Message::Dropped("/p/photo.jpg".into()));
    assert!(!s.drop_over.on());
}

/// AC-ML-6 (SWITCH): Settings' pages slide into each other (toward the page after it in the
/// list), the dialog just opened is simply there, and the clock stops after.
#[test]
fn ac_ml_6_settings_pages_slide_and_the_clock_stops() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating(), "an opened dialog is simply there");
    let _ = s.update(Message::SettingsPage(SettingsPage::Player));
    let at = s.now;
    assert!(
        lucidra_kit::motion::Moving::moving(&s.settings_pages, s.now),
        "the page slides"
    );
    assert_eq!(*s.settings_pages.key(), SettingsPage::Player);
    let off = s.settings_pages.offset(at + Duration::from_millis(60));
    assert!(off != 0.0, "{off}");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
    // closing and opening again does not slide from the page it was left on
    let _ = s.update(Message::CloseModal);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!lucidra_kit::motion::Moving::moving(
        &s.settings_pages,
        s.now
    ));
}

/// AC-ML-6 (CROSSFADE): a search hit's mark fades in with the hit, holds, fades back out after
/// `MARK` and is gone once it has; the clock stops after.
#[test]
fn ac_ml_6_the_search_hit_mark_fades_in_and_back() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::SettingsSearch("interface size".into()));
    let _ = s.update(Message::SettingsSearchGo);
    assert_eq!(s.mark.map(|m| m.0), Some(Spot::InterfaceSize));
    let t = s.now;
    let a = |at| s.mark_fade.alpha(at);
    assert!(a(t) < 0.3, "starts clear: {}", a(t));
    let mid = a(t + Duration::from_millis(100));
    assert!(mid > 0.05 && mid < 1.0, "fading in: {mid}");
    assert!(
        (a(t + Duration::from_millis(900)) - 1.0).abs() < 0.01,
        "held"
    );
    // at MARK it starts to fade out and the mark stays until it has
    // (from the mark's own clock: a slow machine sets it later than `t`)
    let from = s.mark.expect("set above").1;
    let start = from.max(t) + settings_search::MARK + Duration::from_millis(50);
    let _ = s.update(Message::MarkTick(start));
    assert!(s.mark.is_some(), "still there while it fades");
    let mid = s.mark_fade.alpha(start + Duration::from_millis(100));
    assert!(mid > 0.0 && mid < 1.0, "fading out: {mid}");
    let _ = s.update(Message::MarkTick(start + Duration::from_secs(1)));
    assert_eq!(s.mark, None);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!s.animating());
}

/// AC-ML-3: maximising glides the window's rim and corner radius to nothing, restoring glides
/// them back, and the frame clock stops after.
#[test]
fn ac_ml_3_maximise_glides_the_rim_and_the_radius() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    assert_eq!(
        s.rim.target(),
        [crate::view::RIM, crate::view::WINDOW_RADIUS]
    );
    let _ = s.update(Message::Maximized(iced::Size::new(800.0, 600.0), true));
    assert_eq!(s.rim.target(), [0.0, 0.0]);
    let mid = s.rim.get(1, s.now + Duration::from_millis(60));
    assert!(
        mid > 0.0 && mid < crate::view::WINDOW_RADIUS,
        "radius glides: {mid}"
    );
    assert!(s.animating());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.animating() && s.rim.get(1, s.now).abs() < 0.01);
    let _ = s.update(Message::Maximized(iced::Size::new(800.0, 600.0), false));
    assert_eq!(
        s.rim.target(),
        [crate::view::RIM, crate::view::WINDOW_RADIUS]
    );
}

/// AC-ML-4 (STAGGER): a filter change, a layout change and arriving on a grid page restart the
/// tiles' entrance; the clock runs while they enter and stops after.
#[test]
fn ac_ml_4_the_grid_staggers_on_enter_filter_and_layout() {
    use lucidra_core::settings::GridLayout;
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let moving = |s: &State| lucidra_kit::motion::Moving::moving(&s.library.stagger, s.now);
    assert!(!moving(&s) && !s.animating());
    let _ = s.update(Message::Go(Route::Folders));
    assert!(!moving(&s), "a page with no grid: no clock (R-low)");
    let _ = s.update(Message::Go(Route::Timeline));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Library(library::Msg::Filter(
        library::Filter::Videos,
    )));
    assert!(moving(&s), "a filter change");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    assert!(!moving(&s) && !s.animating());
    let next = match s.settings.library.layout {
        GridLayout::Justified => GridLayout::Square,
        _ => GridLayout::Justified,
    };
    let _ = s.update(Message::Library(library::Msg::Layout(next)));
    assert!(moving(&s), "a layout change");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Go(Route::Timeline));
    assert!(moving(&s), "arriving on a page with a grid");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Go(Route::Folders));
    lucidra_kit::motion::set_reduced(true);
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Go(Route::Timeline));
    assert!(!moving(&s), "reduced motion: at once");
    lucidra_kit::motion::set_reduced(false);
}

#[test]
fn idle_subscribes_to_events_only() {
    // (no timer: one event listener, plus the OS theme in System mode)
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Mode(ThemeMode::Dark));
    assert!(s.measure.is_none());
    let _ = s.subscription();
}

/// A state whose Player shows a film playing on a fake engine.
fn film_playing() -> (State, std::sync::Arc<crate::video::tests::Fake>) {
    let mut s = State::new(Settings::default());
    let (v, fake) = crate::video::tests::playing("film.mkv", 1000.0, &mut s.settings);
    s.video = v;
    (s, fake)
}

/// AC-TR-6 (owner 2027-01-01, "why i cant remove video?"): the Player's menu and Del ask with the
/// one delete card; the yes closes the film and moves the file, with the one Undo; Cancel leaves the
/// film playing.
#[test]
fn ac_tr_6_the_players_video_goes_to_the_trash() {
    use crate::select::Msg as Sel;
    use context::Action;
    let menu = |s: &mut State| {
        let at = iced::Point::new(300.0, 200.0);
        let _ = s.update(Message::Ctx(context::Msg::Open(
            Place::VideoStage,
            at,
            false,
        )));
        let rows = s.ctx.take().map_or_else(Vec::new, |m| m.rows);
        rows.iter().map(|r| r.action).collect::<Vec<_>>()
    };
    let (mut s, _f) = film_playing();
    let film = s.video.path.clone().unwrap();
    let rows = menu(&mut s);
    assert!(rows.contains(&Action::ShowInFolder) && rows.contains(&Action::MoveToTrash));
    for by_key in [true, false] {
        match by_key {
            true => drop(s.update(Message::Video(video::Msg::Key(video::Key::Trash)))),
            false => drop(s.ctx_act(Place::VideoStage, Action::MoveToTrash)),
        }
        let asked = s.prefs.trash.as_ref().expect("the card asks first");
        assert_eq!(asked.ask.files[0].path, film);
        // the card keeps the Player's keys from it
        let _ = s.update(Message::Video(video::Msg::Key(video::Key::PlayPause)));
        assert!(s.video.playing(), "the film plays on behind the card");
        let _ = s.update(Message::Escape);
        assert!(s.prefs.trash.is_none() && s.video.shown && !s.trashing);
    }
    let _ = s.update(Message::Video(video::Msg::Key(video::Key::Trash)));
    let _ = s.update(Message::Prefs(crate::prefs::Msg::TrashConfirm));
    assert!(!s.video.shown, "closed first: Windows moves no open file");
    assert!(s.trashing);
    let target = s.target_of(film.clone(), 0);
    let _ = s.update(Message::Select(Sel::Trashed(
        vec![target],
        vec![(film.clone(), Ok(()))],
    )));
    assert!(s.undo.live() && s.undo.newest(1)[0].path == film);

    // "Don't ask again": straight through
    let (mut s, _f) = film_playing();
    s.settings.general.ask_trash = false;
    let _ = s.update(Message::Video(video::Msg::Key(video::Key::Trash)));
    assert!(s.prefs.trash.is_none() && s.trashing && !s.video.shown);

    // a link has no file here: no rows, and Del does nothing
    let (mut s, _f) = film_playing();
    s.video.path = Some("https://example.com/film.mp4".into());
    let rows = menu(&mut s);
    assert!(!rows.contains(&Action::ShowInFolder) && !rows.contains(&Action::MoveToTrash));
    let _ = s.update(Message::Video(video::Msg::Key(video::Key::Trash)));
    assert!(s.prefs.trash.is_none() && s.video.shown && !s.trashing);
}

/// AC-TR-6: a tile trashed while its film plays in the floating card closes the card first; another
/// file leaves the film alone.
#[test]
fn ac_tr_6_a_trashed_tile_closes_its_own_film_only() {
    for own in [true, false] {
        let (mut s, _f) = film_playing();
        s.video.mini = true;
        let path = match own {
            true => s.video.path.clone().unwrap(),
            false => std::path::PathBuf::from("/films/another.mkv"),
        };
        let files = vec![s.target_of(path, 0)];
        let _ = s.trash_now(crate::select::Ask {
            files,
            viewer: false,
        });
        assert_eq!(s.video.shown, !own);
    }
}

/// Owner 2026-12-12: a queue the last run left playing (× did not stop it) comes back at
/// start as the floating pill, paused, no engine made; one × stopped stays hidden.
#[test]
fn owner_2026_12_12_a_restored_unstopped_queue_shows_the_paused_pill_at_start() {
    let start = |stopped: bool| {
        let mut settings = Settings::default();
        settings.player.queue = vec!["/music/a.flac".into(), "/music/b.flac".into()];
        settings.player.queue_index = Some(1);
        settings.player.queue_position = 42.0;
        settings.player.stopped = stopped;
        let (s, _) = State::start(
            Start {
                settings,
                found: Found::Missing,
                file: None,
                opens_at: None,
            },
            &Options {
                no_settings: true,
                ..Options::default()
            },
        );
        s
    };
    let s = start(false);
    assert_eq!(s.float_shown(), Some(Item::Song), "the pill shows");
    assert!(!s.player.playing(), "paused");
    assert!((s.player.position - 42.0).abs() < 1e-9, "at its place");
    assert!(!s.player.has_engine(), "no engine until play");
    let s = start(true);
    assert_eq!(s.float_shown(), None, "× stopped it: nothing shows");
}

/// Owner 2026-12-12: the Music page is Recently played; a row plays its song (one media at
/// a time: a film closes, its place saved), and the pill shows on the page (no transport of
/// its own any more).
#[test]
fn owner_2026_12_12_recently_played_rows_play_and_the_pill_shows_on_the_music_page() {
    let (mut s, fake) = film_playing();
    s.settings.player.recent = vec![lucidra_core::settings::Played {
        path: "/m/a.flac".into(),
        title: "A".into(),
        artist: None,
        at: 0,
        cover: None,
        embedded: false,
        cover_key: None,
    }];
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::PlayRecent(0));
    assert!(!s.video.shown, "the film handed over");
    assert!(fake.take().contains(&"stop".to_string()));
    // a row past the list does nothing
    let _ = s.update(Message::PlayRecent(9));
    let mut s = State::new(Settings::default());
    let _ = music_loaded(&mut s);
    let _ = s.update(Message::Go(Route::Music));
    assert_eq!(
        s.float_shown(),
        Some(Item::Song),
        "the pill on the Music page"
    );
}

/// A state whose music queue (two tracks, on a recording engine) is loaded and paused.
fn music_loaded(s: &mut State) -> std::sync::Arc<crate::player::tests::Fake> {
    let fake = std::sync::Arc::new(crate::player::tests::Fake::default());
    s.player = Player::with_engine(fake.clone());
    s.player.queue.add([
        player::Track::new("/m/a.flac".into()),
        player::Track::new("/m/b.flac".into()),
    ]);
    s.player.queue.play(0);
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Started {
            path: "/m/a.flac".into(),
            duration: Some(200.0),
        },
    )));
    s.player.paused = true;
    fake.take();
    fake
}

/// Review blocker: on the Music page while a film is current, the film's card shows, and
/// playing the queue from Now playing hands over — the film closes with its place saved,
/// the music is current (no `stopped` left), never two audio streams.
#[test]
fn review_blocker_music_page_play_while_a_film_is_current_hands_over() {
    let (mut s, fake) = film_playing();
    let _ = music_loaded(&mut s);
    s.settings.player.stopped = true; // (the film stopped the music, as `open_video` does)
    let _ = s.update(Message::Video(video::Msg::Engine(
        lucidra_player::video::VideoEvent::Position(321.0),
    )));
    let _ = s.update(Message::Video(video::Msg::Collapse));
    let _ = s.update(Message::Go(Route::Music));
    assert_eq!(
        s.float_shown(),
        Some(Item::Video),
        "the film's card is on the Music page"
    );
    // Now playing's play button
    let _ = s.update(Message::Player(player::Msg::Press(
        lucidra_kit::now_playing::Press::PlayPause,
    )));
    assert!(s.player.playing());
    assert!(!s.video.shown, "the film handed over");
    assert!(fake.take().contains(&"stop".to_string()));
    assert_eq!(s.settings.video.resume_at("/films/film.mkv"), Some(321.0));
    assert!(!s.settings.player.stopped, "the music is current");
    assert_eq!(s.current_item(), Some(Item::Song));
    // (and after × on a song, play from the Music page makes it current again)
    let _ = s.update(Message::Go(Route::Videos));
    let _ = s.update(Message::Current(current::Msg::Press(
        lucidra_kit::float_player::Press::Stop,
    )));
    assert_eq!(s.current_item(), None);
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Player(player::Msg::Press(
        lucidra_kit::now_playing::Press::PlayPause,
    )));
    let _ = s.update(Message::Go(Route::Videos));
    assert_eq!(s.float_shown(), Some(Item::Song), "what plays is shown");
}

/// Review: a drag released outside the content card or the window still drops (the
/// release reaches the app); the pointer leaving the window drops too; Esc cancels.
#[test]
fn review_drag_released_outside_the_card_drops_and_esc_cancels() {
    use lucidra_core::settings::Corner;
    use lucidra_kit::float_player::Press;
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let id = window::Id::unique();
    let mut s = State::new(Settings::default());
    s.window_size = Size::new(1280.0, 800.0);
    let _ = music_loaded(&mut s);
    let drag = |s: &mut State, to: f32| {
        let _ = s.update(Message::Current(current::Msg::Press(Press::Grab)));
        let _ = s.update(Message::Current(current::Msg::Dragged(Point::new(
            900.0, 700.0,
        ))));
        let _ = s.update(Message::Current(current::Msg::Dragged(Point::new(
            to, 700.0,
        ))));
    };
    drag(&mut s, 150.0);
    // (released over the sidebar: the layer's own area never hears it)
    let m = drag_event(release.clone(), event::Status::Ignored, id).expect("heard");
    let _ = s.update(m);
    assert!(s.current.drag.is_none());
    assert_eq!(s.settings.player.corner, Corner::Start);
    // the pointer leaves the window mid-drag: dropped where it was
    drag(&mut s, 1100.0);
    let m = drag_event(
        Event::Mouse(mouse::Event::CursorLeft),
        event::Status::Ignored,
        id,
    )
    .expect("heard");
    let _ = s.update(m);
    assert!(s.current.drag.is_none());
    assert_eq!(s.settings.player.corner, Corner::End);
    // Esc: back to its corner, nothing saved, nothing expanded
    drag(&mut s, 150.0);
    let _ = s.update(Message::Escape);
    assert!(s.current.drag.is_none() && !s.expanded());
    assert_eq!(s.settings.player.corner, Corner::End);
    // (a release after the Esc changes nothing)
    let _ = s.update(drag_event(release, event::Status::Ignored, id).unwrap());
    assert!(!s.expanded());
}

/// Review: the song's place saved on close is current even while the window is not focused
/// (positions keep coming while it plays).
#[test]
fn review_positions_while_playing_unfocused() {
    let mut s = State::new(Settings::default());
    let _ = music_loaded(&mut s);
    let _ = s.update(Message::Player(player::Msg::Press(
        lucidra_kit::now_playing::Press::PlayPause,
    )));
    let _ = s.update(Message::Focus(false));
    assert!(s.player.positions_wanted(), "positions while it plays");
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Position(26.0),
    )));
    s.player.remember(&mut s.settings.player);
    assert_eq!(s.settings.player.queue_position, 26.0);
    // paused and unfocused: none needed
    let _ = s.update(Message::Player(player::Msg::Press(
        lucidra_kit::now_playing::Press::PlayPause,
    )));
    assert!(!s.player.positions_wanted());
}

/// Review (AC-FP-1): music over a film saves the film's place.
#[test]
fn review_ac_fp_1_music_over_a_film_saves_its_place() {
    let (mut s, _fake) = film_playing();
    let _ = s.update(Message::Video(video::Msg::Engine(
        lucidra_player::video::VideoEvent::Position(321.0),
    )));
    let _ = s.update(Message::Dropped("/m/song.flac".into()));
    assert!(!s.video.shown);
    assert_eq!(s.settings.video.resume_at("/films/film.mkv"), Some(321.0));
}

/// Review (AC-FP-4): × on the film's card, then Resume: the film plays again from its place,
/// back in the card.
#[test]
fn review_resume_after_stop_on_a_film_card() {
    let (mut s, _fake) = film_playing();
    let _ = s.update(Message::Video(video::Msg::Collapse));
    let _ = s.update(Message::Video(video::Msg::Engine(
        lucidra_player::video::VideoEvent::Position(600.0),
    )));
    let _ = s.update(Message::Current(current::Msg::Press(
        lucidra_kit::float_player::Press::Stop,
    )));
    assert!(!s.video.shown && s.current.toast.is_some());
    let _ = s.update(Message::Current(current::Msg::Resume));
    assert!(s.video.shown && s.video.mini, "back in the card");
    assert!(s.video.resume.is_none(), "no resume card: it plays on");
    let fake = std::sync::Arc::new(crate::video::tests::Fake::default());
    s.video.engine_ready(fake.clone(), &s.settings);
    assert_eq!(
        fake.take().first().map(String::as_str),
        Some("load film.mkv 600 false")
    );
}

/// AC-OF-2d: the pointer leaves the window from the film card's ✕ corner: no "left" comes from
/// the corner, so the window's own `CursorLeft` hides the ✕.
#[test]
fn ac_of_2d_leaving_the_window_from_the_corner_hides_the_x() {
    let (mut s, _fake) = film_playing();
    let _ = s.update(Message::Video(video::Msg::Collapse));
    let _ = s.update(Message::Current(current::Msg::Press(
        lucidra_kit::float_player::Press::CloseZone(true),
    )));
    assert!(s.current.over.has(current::region::CLOSE));
    let m = on_event(
        Event::Mouse(mouse::Event::CursorLeft),
        event::Status::Ignored,
        window::Id::unique(),
    )
    .expect("heard");
    let _ = s.update(m);
    assert!(!s.current.over.has(current::region::CLOSE));
}

/// Review: K / J / L (and Space) drive a film collapsed into its card.
#[test]
fn review_kjl_drive_a_collapsed_film() {
    let (mut s, fake) = film_playing();
    let _ = s.update(Message::Video(video::Msg::Collapse));
    fake.take();
    let _ = s.update(Message::PlayerKey(PlayerKey::PlayPause));
    let _ = s.update(Message::PlayerKey(PlayerKey::SeekForward));
    let calls = fake.take();
    assert!(calls.contains(&"pause true".to_string()), "{calls:?}");
    assert!(calls.iter().any(|c| c.starts_with("seek")), "{calls:?}");
}

/// Review (film card cost): the card publishes at most `CARD_FPS` pictures a second, a
/// minimised window one; the expanded Player all of them.
#[test]
fn review_film_card_and_hidden_window_hold_frames_back() {
    let (mut s, _fake) = film_playing();
    let frames = s.video.frames.clone().expect("the engine's frames");
    assert_eq!(frames.gap(), Duration::ZERO);
    let _ = s.update(Message::Video(video::Msg::Collapse));
    assert_eq!(
        frames.gap(),
        Duration::from_micros(1_000_000 / u64::from(video::CARD_FPS))
    );
    let _ = s.update(Message::Minimised(true));
    assert_eq!(frames.gap(), Duration::from_secs(1));
    let _ = s.update(Message::Focus(true));
    let _ = s.update(Message::Video(video::Msg::Expand));
    assert_eq!(frames.gap(), Duration::ZERO);
}

/// Breaker 3: music opened (Ctrl+O, the command line) or dropped while a film plays closes
/// the Player first — never two audio streams; its place is saved.
#[test]
fn breaker3_music_opened_or_dropped_over_a_film_closes_the_player() {
    let (mut s, fake) = film_playing();
    let _ = s.update(Message::Video(video::Msg::Engine(
        lucidra_player::VideoEvent::Position(120.0),
    )));
    let _ = s.update(Message::Picked(vec!["/m/song.mp3".into()]));
    assert!(!s.video.shown, "the Player closed");
    assert!(
        fake.take().contains(&"stop".to_string()),
        "the film stopped"
    );
    assert_eq!(s.settings.video.resume_at("/films/film.mkv"), Some(120.0));
    let (mut s, fake) = film_playing();
    let _ = s.update(Message::Dropped("/m/song.flac".into()));
    assert!(!s.video.shown);
    assert!(fake.take().contains(&"stop".to_string()));
    // a file that is neither (a text file) changes nothing
    let (mut s, _fake) = film_playing();
    let _ = s.update(Message::Dropped("/m/notes.txt".into()));
    assert!(s.video.shown);
}

fn fwd(path: &str, folder: bool) -> lucidra_platform::instance::Item {
    lucidra_platform::instance::Item {
        path: path.into(),
        folder,
    }
}

/// AC-SI-9: what another launch forwards opens as the command line would: an image in the
/// Viewer (over an open dialog, which closes), music in the player (a film closes first: one
/// media at a time), a film in the Player, a folder in the Viewer; nothing: no change.
#[test]
fn ac_si_9_forwarded_paths_open_as_the_command_line_opens_them() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Forwarded(vec![]));
    assert!(!s.viewer.shown && s.player.queue.is_empty() && !s.video.shown);
    let _ = s.update(Message::OpenSettings);
    let _ = s.update(Message::Forwarded(vec![fwd("/p/رحلة وادي رم.jpg", false)]));
    assert!(s.viewer.shown, "the Viewer opened");
    assert_eq!(s.modal, Modal::None, "the dialog closed");
    let (mut s, fake) = film_playing();
    let _ = s.update(Message::Forwarded(vec![fwd("/m/song.flac", false)]));
    assert!(!s.video.shown, "the film closed for the music");
    assert!(fake.take().contains(&"stop".to_string()));
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Forwarded(vec![fwd("/films/a film.mkv", false)]));
    assert!(s.video.shown && s.video.covers(), "the Player opened");
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Forwarded(vec![
        fwd("/p/Wadi Rum", true),
        fwd("/p/other.jpg", false),
    ]));
    // (first it is looked into: a disc's folder is a film, AC-DI-14)
    let (folder, came) = ("/p/Wadi Rum".into(), drive::Came::Launch);
    let _ = s.update(Message::Drive(drive::DriveMsg::Looked(folder, came, None)));
    assert!(s.viewer.shown, "the folder in the Viewer");
}

/// Break B4 / AC-SI-9: a cold start opens the same set a forward does (it used to open the
/// first path only: "Open with" on a song and a film opened the song when Lucidra was
/// closed, the film when it ran).
#[test]
fn breaker_b4_a_cold_start_opens_what_a_forward_opens() {
    let paths = vec![fwd("/m/one.flac", false), fwd("/films/a film.mkv", false)];
    let (cold, _) = State::start(
        Start {
            settings: Settings::default(),
            found: Found::Missing,
            file: None,
            opens_at: None,
        },
        &Options {
            no_settings: true,
            open: paths.clone(),
            ..Options::default()
        },
    );
    let mut warm = State::new(Settings::default());
    let _ = warm.update(Message::Forwarded(paths));
    assert!(warm.video.shown, "a forward opens the film among them");
    assert!(cold.video.shown, "so does a cold start");
}

/// Breaker 3: an image dropped on a film shows in the Viewer, never behind the Player
/// where nothing visible happens; the film collapses into the floating card and plays on
/// under the Viewer (floating-player §3.7).
#[test]
fn breaker3_an_image_dropped_on_a_film_shows_in_the_viewer() {
    let (mut s, _fake) = film_playing();
    let _ = s.update(Message::Dropped("/p/photo.jpg".into()));
    assert!(s.video.shown && !s.video.covers());
    assert!(s.viewer.shown);
    assert_eq!(s.float_shown(), None, "hidden under the Viewer");
}

/// Review: the Player's volume and mute are the music's too (AC-VIDEO-5): the music engine
/// hears them at once, not only Settings.
#[test]
fn review_video_volume_and_mute_reach_the_music_engine() {
    let (mut s, _fake) = film_playing();
    let music = std::sync::Arc::new(crate::player::tests::Fake::default());
    s.player = crate::player::Player::with_engine(music.clone());
    let _ = s.update(Message::Video(video::Msg::Volume(40)));
    let _ = s.update(Message::Video(video::Msg::Mute));
    let calls = music.take();
    assert!(calls.contains(&"volume 40".to_string()), "{calls:?}");
    assert!(calls.contains(&"muted true".to_string()), "{calls:?}");
}

/// Review: AC-VIDEO-3 — the chrome never hides while a dialog is open over the Player.
#[test]
fn review_the_chrome_stays_while_a_dialog_is_open() {
    let (mut s, _fake) = film_playing();
    assert!(s.video.may_hide());
    let _ = s.update(Message::ToggleShortcuts);
    assert!(s.modal != Modal::None);
    assert!(!s.video.may_hide(), "a dialog holds the chrome");
    let _ = s.update(Message::Escape);
    assert_eq!(s.modal, Modal::None);
    assert!(s.video.may_hide());
}

/// AC-MV-1: Ctrl+1 / 2 / 3 are the Music page's views (a plain 1 is not).
#[test]
fn ac_mv_1_ctrl_1_2_3_pick_the_music_view() {
    use lucidra_core::music_view::MusicView;
    let ctrl = keyboard::Modifiers::COMMAND;
    for (k, v) in [
        ("1", MusicView::Covers),
        ("2", MusicView::Songs),
        ("3", MusicView::Artists),
    ] {
        let m = msg(key(Key::Character(k.into()), ctrl), event::Status::Ignored);
        assert!(
            matches!(m, Some(Message::MusicView(x)) if x == v),
            "Ctrl+{k}"
        );
    }
    let plain = msg(
        key(Key::Character("1".into()), keyboard::Modifiers::empty()),
        event::Status::Ignored,
    );
    assert!(!matches!(plain, Some(Message::MusicView(_))));
}

fn recent_paths(s: &State) -> Vec<String> {
    s.recent_shown().iter().map(|r| r.path.clone()).collect()
}

/// Owner 2026-12-15: Recently played does not reorder while the Music page is shown: songs that
/// start playing move up in the saved list, but the page keeps its order (so a row never jumps
/// under the pointer, and a click still plays the row it showed); it follows the live list when
/// the user comes back to Music, or the library refreshes.
#[test]
fn owner_2026_12_15_recently_played_is_frozen_while_music_is_shown() {
    let mut s = State::new(Settings::default());
    let _ = music_loaded(&mut s);
    s.player.queue.add([player::Track::new("/m/c.flac".into())]);
    // (a song loaded paused counts once it plays)
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Paused(false),
    )));
    let _ = s.update(Message::Go(Route::Music));
    let _ = s.update(Message::Tick(s.now));
    assert_eq!(recent_paths(&s), ["/m/a.flac"]);
    let advance = |s: &mut State, p: &str| {
        let _ = s.update(Message::Player(player::Msg::Engine(
            lucidra_player::Event::Advanced {
                path: p.into(),
                duration: Some(60.0),
            },
        )));
    };
    advance(&mut s, "/m/b.flac");
    advance(&mut s, "/m/c.flac");
    let live: Vec<&str> = s
        .settings
        .player
        .recent
        .iter()
        .map(|r| r.path.as_str())
        .collect();
    assert_eq!(
        live,
        ["/m/c.flac", "/m/b.flac", "/m/a.flac"],
        "saved: newest first"
    );
    assert_eq!(recent_paths(&s), ["/m/a.flac"], "the page keeps its order");
    // leave and come back: updated
    let _ = s.update(Message::Go(Route::Videos));
    let _ = s.update(Message::Go(Route::Music));
    assert_eq!(recent_paths(&s), ["/m/c.flac", "/m/b.flac", "/m/a.flac"]);
    // a library refresh updates it too
    let _ = s.update(Message::Tick(s.now));
    advance(&mut s, "/m/a.flac");
    assert_eq!(recent_paths(&s)[0], "/m/c.flac", "frozen again");
    s.library.generation += 1;
    let _ = s.update(Message::Tick(s.now));
    assert_eq!(
        recent_paths(&s)[0],
        "/m/a.flac",
        "the refresh reads it again"
    );
}

/// Music plays on while you view photos (owner decision, option B): closing the Viewer by any
/// route closes only the Viewer; the song keeps its place and the pill comes back.
#[test]
fn ac_fp_music_plays_on_when_the_viewer_opens_and_closes_by_any_route() {
    use crate::player::Track;
    for name in ["x", "esc", "back"] {
        let mut s = State::new(Settings::default());
        let _ = s.update(Message::Opened(window::Id::unique()));
        s.window_size = iced::Size::new(1280.0, 800.0);
        s.player
            .queue
            .add(["/m/a.flac", "/m/b.flac"].map(|p| Track::new(p.into())));
        s.player.queue.set_current(0);
        let _ = s.update(Message::Player(player::Msg::Engine(
            lucidra_player::Event::Started {
                path: "/m/a.flac".into(),
                duration: Some(200.0),
            },
        )));
        s.player.paused = false;
        s.player.position = 42.0;
        assert!(s.player.playing() && s.float_shown() == Some(Item::Song));
        // (the song view up, as `via` says: the photo opens over it)
        if name != "x" {
            let _ = s.update(Message::Current(current::Msg::Toggle));
            assert!(s.song_expanded());
        }
        let _ = s.open_paths(vec!["/nowhere/0.jpg".into()], true, false);
        let _ = s.update(Message::Tick(s.now + Duration::from_millis(50)));
        assert!(s.viewer.shown && s.player.playing(), "{name}: opening");
        let _ = s.update(match name {
            "x" => Message::Viewer(viewer::Msg::Library),
            "esc" => Message::Escape,
            _ => Message::Back,
        });
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
        assert!(!s.viewer.shown, "{name}: the Viewer closed");
        assert!(s.player.playing(), "{name}: still playing");
        assert_eq!(s.player.position, 42.0, "{name}: same place");
        assert!(!s.settings.player.stopped, "{name}: not stopped");
        assert_eq!(
            s.float_shown(),
            Some(Item::Song),
            "{name}: the pill is back"
        );
    }
}

/// AC-MK-8: the keyboard's hardware media keys reach the one OS-media mapping, whether or not a
/// widget captured the key, so they control the song, the video and the mini player alike.
#[test]
fn ac_mk_8_hardware_media_keys_become_os_media_events() {
    use lucidra_platform::os_media::Event as Os;
    for (named, want) in [
        (Named::MediaPlayPause, Os::Toggle),
        (Named::MediaPlay, Os::Play),
        (Named::MediaPause, Os::Pause),
        (Named::MediaTrackNext, Os::Next),
        (Named::MediaTrackPrevious, Os::Previous),
        (Named::MediaStop, Os::Stop),
    ] {
        for status in [event::Status::Ignored, event::Status::Captured] {
            let got = msg(
                key(Key::Named(named), keyboard::Modifiers::default()),
                status,
            );
            assert!(
                matches!(got, Some(Message::OsMedia(os_media::Msg::Event(e))) if e == want),
                "{named:?} {status:?}: {got:?}"
            );
        }
    }
}

/// AC-MK-8: with "Media keys and system controls" off, a media key does nothing.
#[test]
fn ac_mk_8_media_keys_setting_off_ignores_the_keyboard_keys() {
    let mut s = State::new(Settings::default());
    s.settings.player.media_keys = false;
    let _ = s.update(Message::OsMedia(os_media::Msg::Event(
        lucidra_platform::os_media::Event::Toggle,
    )));
    assert!(
        s.os_media
            .accept(lucidra_platform::os_media::Event::Toggle, s.now)
    );
    // (accept was not consumed by the update above: the setting stopped it first)
}

/// Player review 2: the shell's letter shortcuts on an Arabic layout (Ctrl+K, Ctrl+A, Ctrl+Z,
/// K for play); a text field keeps its own.
#[test]
fn review_the_shells_letters_work_on_an_arabic_layout() {
    use iced::keyboard::Modifiers;
    use iced::keyboard::key::Code;
    let press = crate::keys::tests::press;
    let send = |e, st| on_event(e, st, window::Id::unique());
    let free = event::Status::Ignored;
    let ctrl = Modifiers::COMMAND;
    assert!(matches!(
        send(press("ن", Code::KeyK, ctrl), free),
        Some(Message::FocusSearch)
    ));
    assert!(matches!(
        send(press("لا", Code::KeyB, ctrl), free),
        Some(Message::ToggleSidebar)
    ));
    assert!(matches!(
        send(press("ش", Code::KeyA, ctrl), free),
        Some(Message::Select(crate::select::Msg::AllKey))
    ));
    assert!(matches!(
        send(press("ئ", Code::KeyZ, ctrl), free),
        Some(Message::Undo(crate::undo::Msg::Last))
    ));
    assert!(matches!(
        send(press("ن", Code::KeyK, Modifiers::empty()), free),
        Some(Message::PlayerKey(PlayerKey::PlayPause))
    ));
    // (a focused field took it: its Ctrl+A selects its text, its letter is typed)
    let taken = event::Status::Captured;
    assert!(send(press("ش", Code::KeyA, ctrl), taken).is_none());
    assert!(send(press("ن", Code::KeyK, Modifiers::empty()), taken).is_none());
}
