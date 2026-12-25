// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-ML-7 and AC-ML-8 for the whole app (everything outside the viewer and the players): every
//! motion the shell, the library and Settings have is driven once through the app's own messages.
//! It must move (the one frame clock is wanted), the clock must be off again once it settles, and
//! with reduced motion (the OS's setting, or the app's own switch) none of them may move at all.
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Group, Message, SettingsPage, State};
use lucidra_app::library::{Filter, Msg, Which};
use lucidra_app::route::Route;
use lucidra_core::settings::{GridLayout, Settings, ThemeMode};

mod common;
use common::{catalog, gpu};

/// The reduced-motion flags are process-global: the tests of this file take turns (AC-ML-7/8 flake).
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// How the test says motion is reduced.
#[derive(Clone, Copy, PartialEq)]
enum Reduce {
    No,
    Os,
    App,
}

/// A window with a library, settled, in the given motion mode.
fn fresh(reduce: Reduce) -> State {
    gpu();
    lucidra_kit::motion::prefer_reduced(false);
    let mut settings = Settings::default();
    settings.appearance.reduce_motion = reduce == Reduce::App;
    let mut s = State::new(settings);
    s.apply();
    lucidra_kit::motion::set_reduced(reduce == Reduce::Os);
    s.window_size = Size::new(1280.0, 800.0);
    s.library.show(catalog(300));
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    s
}

/// The Viewer open on the middle of three decoded photos, its chrome up, everything settled.
fn open_viewer(s: &mut State, at: usize) {
    use lucidra_media::image::orient::Orientation;
    use lucidra_media::image::{Format, Header};
    let files: Vec<std::path::PathBuf> = (0..3)
        .map(|i| std::path::PathBuf::from(format!("/photos/{i}.jpg")))
        .collect();
    let header = Header {
        format: Format::Jpeg,
        width: 4000,
        height: 3000,
        orientation: Orientation::UPRIGHT,
        file_bytes: 3_000_000,
    };
    for i in 0..3 {
        s.viewer.show_decoded(
            files.clone(),
            i,
            header,
            (40, 30, vec![128; 40 * 30 * 4]),
            None,
        );
    }
    s.viewer.index = at;
    s.viewer.viewport = s.window_size;
    // (opened a while ago: every fade at rest, on real time like the viewer's own clock)
    s.fades = lucidra_app::fades::Fades::new(lucidra_app::fades::Targets::of(s), Instant::now());
    s.notes = lucidra_app::notes::Notes::new(Instant::now());
}

/// A film in the Player (no engine), its chrome up, everything settled.
fn open_video(s: &mut State) {
    let v = &mut s.video;
    v.shown = true;
    v.loaded = true;
    v.viewport = s.window_size;
    v.path = Some(std::path::PathBuf::from("/films/a.mkv"));
    s.fades = lucidra_app::fades::Fades::new(lucidra_app::fades::Targets::of(s), Instant::now());
    s.notes = lucidra_app::notes::Notes::new(Instant::now());
}

/// The song stage open on the first of two songs, everything settled.
fn open_song(s: &mut State) {
    use lucidra_app::player::Track;
    let tracks = ["/music/a.flac", "/music/b.flac"].map(|p| Track::new(p.into()));
    s.player.queue.add(tracks);
    s.player.queue.set_current(0);
    s.current.expanded = true;
    let _ = s.update(Message::Tick(Instant::now()));
    s.fades = lucidra_app::fades::Fades::new(lucidra_app::fades::Targets::of(s), Instant::now());
    s.notes = lucidra_app::notes::Notes::new(Instant::now());
}

type Act = fn(&mut State);

/// Every motion of the app, by what the user does: (name, what they do).
fn scenarios() -> Vec<(&'static str, Act)> {
    vec![
        ("page switch (PAGE)", |s| {
            let _ = s.update(Message::Go(Route::Folders));
        }),
        ("page switch to Videos, back", |s| {
            let _ = s.update(Message::Go(Route::Videos));
            let _ = s.update(Message::Back);
        }),
        ("sidebar collapse + grid reflow (EXPAND, LIST)", |s| {
            let _ = s.update(Message::ToggleSidebar);
        }),
        ("sidebar group (EXPAND)", |s| {
            let _ = s.update(Message::ToggleGroup(Group::YourMedia));
        }),
        ("filter chips (GLIDE) + grid stagger", |s| {
            let _ = s.update(Message::Library(Msg::Filter(Filter::Photos)));
        }),
        ("layout switch (GLIDE)", |s| {
            let _ = s.update(Message::Library(Msg::Layout(GridLayout::Square)));
        }),
        ("scroll to a date (GLIDE)", |s| {
            let _ = s.update(Message::Library(Msg::Scrolled(
                Which::Timeline,
                100.0,
                700.0,
                900.0,
            )));
            let _ = s.update(Message::Library(Msg::Jump(2100.0)));
        }),
        (
            "Settings opens, changes page, closes (DIALOG, SWITCH)",
            |s| {
                let _ = s.update(Message::OpenSettings);
                let _ = s.update(Message::SettingsPage(SettingsPage::Appearance));
                // (a frame is drawn between the presses, or there is nothing to fade out)
                let _ = s.update(Message::Tick(s.now + Duration::from_millis(16)));
                let _ = s.update(Message::CloseModal);
            },
        ),
        ("shortcut sheet (DIALOG)", |s| {
            let _ = s.update(Message::ToggleShortcuts);
        }),
        ("Settings search results (SWITCH, CROSSFADE)", |s| {
            let _ = s.update(Message::OpenSettings);
            let _ = s.update(Message::SettingsSearch("a".into()));
        }),
        ("theme change (CROSSFADE)", |s| {
            let other = match s.theme().light {
                true => ThemeMode::Dark,
                false => ThemeMode::Light,
            };
            // (the old frame is asked for from the window and arrives as a message)
            let _ = s.update(Message::Opened(iced::window::Id::unique()));
            let _ = s.update(Message::Mode(other));
            let ticket = s.look_fade.pending().unwrap_or(0);
            let shot = lucidra_app::look_fade::Shot::new(1, 1, vec![255u8; 4].into(), 1.0);
            let _ = s.update(Message::LookShot(ticket, shot, s.now));
        }),
        ("viewer chrome hides (CHROME slide)", |s| {
            open_viewer(s, 1);
            let t = Instant::now() + Duration::from_secs(30);
            let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Beat(t)));
        }),
        ("next photo (SLIDE)", |s| {
            use lucidra_app::viewer::{Go, Msg as V};
            open_viewer(s, 1);
            let _ = s.update(Message::Viewer(V::Go(Go::Next)));
        }),
        ("last photo wraps with a note (Appear)", |s| {
            use lucidra_app::viewer::{Go, Msg as V};
            open_viewer(s, 2);
            let _ = s.update(Message::Viewer(V::Go(Go::Next)));
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
            let _ = s.update(Message::Viewer(V::Go(Go::Next)));
        }),
        ("rotate the photo (GLIDE)", |s| {
            open_viewer(s, 1);
            let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Rotate(true)));
        }),
        ("info panel (PANEL)", |s| {
            open_viewer(s, 1);
            let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Info));
        }),
        ("zoom menu (MENU)", |s| {
            open_viewer(s, 1);
            let _ = s.update(Message::Viewer(lucidra_app::viewer::Msg::Menu));
        }),
        ("video speed menu (MENU)", |s| {
            use lucidra_app::video::{Menu, Msg};
            open_video(s);
            let _ = s.update(Message::Video(Msg::Menu(Menu::More)));
        }),
        ("video subtitle menu, then closed (MENU)", |s| {
            use lucidra_app::video::{Menu, Msg};
            open_video(s);
            let _ = s.update(Message::Video(Msg::Menu(Menu::Subtitles)));
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
            let _ = s.update(Message::Video(Msg::CloseMenu));
        }),
        ("video resume card (Appear)", |s| {
            open_video(s);
            s.video.resume = Some(lucidra_app::video::Resume {
                at: 2467.0,
                since: None,
            });
            let _ = s.update(Message::Tick(Instant::now()));
        }),
        ("video error card (Appear)", |s| {
            open_video(s);
            s.video.failure = Some(lucidra_app::video::Failure::Unplayable("x".into()));
            let _ = s.update(Message::Tick(Instant::now()));
        }),
        ("song stage: next track (CROSSFADE)", |s| {
            open_song(s);
            s.player.queue.set_current(1);
            let _ = s.update(Message::Tick(Instant::now()));
        }),
        ("song stage folds into the pill (HERO)", |s| {
            open_song(s);
            let _ = s.update(Message::Current(lucidra_app::current::Msg::Collapse));
        }),
        ("floating player: × leaves as a copy (Appear exit)", |s| {
            use lucidra_app::player::Track;
            s.player.queue.add([Track::new("/music/a.flac".into())]);
            s.player.queue.set_current(0);
            let _ = s.update(Message::Tick(Instant::now()));
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
            let _ = s.update(Message::Current(lucidra_app::current::Msg::Press(
                lucidra_kit::float_player::Press::Stop,
            )));
        }),
        ("floating player: picked up by a drag (1.04)", |s| {
            use lucidra_app::player::Track;
            s.player.queue.add([Track::new("/music/a.flac".into())]);
            s.player.queue.set_current(0);
            let _ = s.update(Message::Tick(Instant::now()));
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
            s.current.drag = Some(lucidra_app::current::Drag {
                from: Some(100.0),
                at: 220.0,
            });
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
        }),
        ("floating player: dropped in the other corner (DOCK)", |s| {
            use lucidra_app::player::Track;
            use lucidra_core::settings::Corner;
            s.player.queue.add([Track::new("/music/a.flac".into())]);
            s.player.queue.set_current(0);
            let _ = s.update(Message::Tick(Instant::now()));
            let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(5)));
            // let go far toward the corner it is not in
            let to = match s.settings.player.corner {
                Corner::End => 20.0,
                _ => s.window_size.width - 20.0,
            };
            s.current.drag = Some(lucidra_app::current::Drag {
                from: Some(s.window_size.width / 2.0),
                at: to,
            });
            let _ = s.update(Message::Current(lucidra_app::current::Msg::Dropped));
        }),
        ("queue: a row removed, the rows glide (LIST)", |s| {
            use lucidra_app::player::{Key, Msg as P, Track};
            open_song(s);
            s.player
                .queue
                .add((0..4).map(|i| Track::new(format!("/music/q{i}.flac").into())));
            s.settings.player.panel = true;
            s.player.focus = Some(2);
            let _ = s.update(Message::Player(P::Key(Key::Remove)));
        }),
        ("player panel tab (GLIDE)", |s| {
            use lucidra_app::current::{Msg, Tab};
            let _ = s.update(Message::Current(Msg::Tab(Tab::Info)));
        }),
        ("drop target (APPEAR)", |s| {
            let _ = s.update(Message::DropOver(Some(
                lucidra_platform::dropped::Held::Files("/p/beach.jpg".into(), 1),
            )));
        }),
    ]
}

/// AC-ML-7 (the whole app): each motion moves, and once it settles nothing is subscribed to the
/// frame clock (idle CPU ~0); a frame of the window while it moves still builds and lays out.
#[test]
fn ac_ml_7_every_app_motion_moves_then_the_clock_is_off() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    lucidra_kit::motion::set_reduced(false);
    let mut renderer = lucidra_kit::testing::shot::renderer();
    for (name, act) in scenarios() {
        let mut s = fresh(Reduce::No);
        assert!(!s.animating(), "{name}: settled before");
        act(&mut s);
        assert!(s.animating(), "{name}: it moves");
        // (a frame of the window mid-motion builds and lays out)
        gpu();
        let size = s.window_size;
        let _ = iced_runtime::user_interface::UserInterface::build(
            lucidra_app::view::view(&s),
            size,
            iced_runtime::user_interface::Cache::default(),
            &mut renderer,
        );
        let _ = s.update(Message::Tick(s.now + Duration::from_secs(10)));
        assert!(!s.animating(), "{name}: the clock is off once it settled");
    }
}

/// AC-ML-8 (the whole app): with the OS's reduce-motion, and with Settings > Appearance > Reduce
/// motion, none of those motions moves: no frame is ever wanted.
#[test]
fn ac_ml_8_reduced_motion_makes_every_app_motion_instant() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for reduce in [Reduce::Os, Reduce::App] {
        for (name, act) in scenarios() {
            let mut s = fresh(reduce);
            act(&mut s);
            assert!(
                !s.animating(),
                "{name}: moves under {} reduced motion",
                if reduce == Reduce::Os { "OS" } else { "app" }
            );
        }
    }
    lucidra_kit::motion::set_reduced(false);
    lucidra_kit::motion::prefer_reduced(false);
}
