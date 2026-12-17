//! docs/specs/background-music.md, AC-BG-1..8.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use lucidra_platform::os_media::{Backend, Cover, Metadata, Playback};
use lucidra_platform::tray::Event as TrayEvent;
use lucidra_player::tags::Tags;

use super::*;
use crate::player::{self, Track};

#[test]
fn ac_bg_8_on_close_decides_for_every_input() {
    use OnClose::*;
    let song = Some(Item::Song);
    // (keep, item, tray) -> action
    assert_eq!(on_close(true, song, true, false), Hide);
    assert_eq!(on_close(true, song, false, false), Minimise);
    assert_eq!(on_close(false, song, true, false), Quit);
    assert_eq!(on_close(false, song, false, false), Quit);
    for tray in [true, false] {
        assert_eq!(on_close(true, None, tray, false), Quit);
        assert_eq!(on_close(true, Some(Item::Video), tray, false), Quit);
        assert_eq!(on_close(false, Some(Item::Video), tray, false), Quit);
        assert_eq!(on_close(false, None, tray, false), Quit);
    }
}

#[test]
fn ac_bg_4_tooltip_is_title_dash_artist() {
    assert_eq!(
        tooltip("Glass Harbour", Some("A. Composer")),
        "Glass Harbour — A. Composer"
    );
    assert_eq!(tooltip("Glass Harbour", None), "Glass Harbour");
    assert_eq!(tooltip("Glass Harbour", Some("  ")), "Glass Harbour");
    assert_eq!(tooltip("", Some("A. Composer")), "A. Composer");
    assert_eq!(tooltip("", None), "Nyra");
}

#[derive(Default, Clone)]
struct Media(Arc<Mutex<Vec<&'static str>>>);

impl Media {
    fn take(&self) -> Vec<&'static str> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

impl Backend for Media {
    fn update(&mut self, _: Metadata, _: Option<Cover>, _: Playback) {
        self.0.lock().unwrap().push("update");
    }
    fn unregister(&mut self) {
        self.0.lock().unwrap().push("unregister");
    }
}

/// A state with a paused song loaded, the OS media session registered, and a window open;
/// `tray`: act as if a tray could be made.
fn app(tray: bool) -> (State, Media, Arc<player::tests::Fake>, window::Id) {
    let mut s = State::new(lucidra_core::settings::Settings::default());
    let media = Media::default();
    s.os_media.set_backend(Box::new(media.clone()));
    s.os_media.set_require_hwnd(false);
    s.bg.pretend = tray;
    let engine = Arc::new(player::tests::Fake::default());
    s.player = player::Player::with_engine(engine.clone());
    let path = PathBuf::from("/music/track.flac");
    let mut track = Track::new(path.clone());
    track.tagged(Tags {
        title: Some("Glass Harbour".into()),
        artist: Some("A. Composer".into()),
        seconds: Some(240.0),
        ..Tags::default()
    });
    s.player.queue.add(vec![track]);
    s.player.queue.play(0);
    let id = window::Id::unique();
    let _ = s.update(Message::Opened(id));
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Started {
            path,
            duration: Some(240.0),
        },
    )));
    s.player.paused = true;
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Position(10.0),
    )));
    media.take();
    engine.take();
    (s, media, engine, id)
}

#[test]
fn ac_bg_1_close_with_a_song_hides_and_it_plays_on() {
    let (mut s, media, engine, id) = app(true);
    assert_eq!(s.current_item(), Some(Item::Song));
    let _ = s.update(Message::CloseRequested(id));
    assert!(s.bg.hidden, "the window is hidden");
    assert!(
        s.os_media.registered(),
        "the OS media session stays (SMTC needs the window)"
    );
    assert!(!media.take().contains(&"unregister"));
    assert!(
        engine
            .take()
            .iter()
            .all(|c| !c.contains("stop") && !c.contains("quit")),
        "the engine is left alone"
    );
    // (the title bar's ✕ goes the same way)
    let (mut s, ..) = app(true);
    let _ = s.update(Message::Chrome(Chrome::Caption(Caption::Close)));
    assert!(s.bg.hidden);
}

#[test]
fn ac_bg_2_close_with_nothing_loaded_quits() {
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.bg.pretend = true;
    assert_eq!(s.current_item(), None);
    let _ = s.update(Message::CloseRequested(window::Id::unique()));
    assert!(!s.bg.hidden);
}

#[test]
fn ac_bg_3_switch_off_makes_close_quit_with_the_teardown() {
    let (mut s, media, _, id) = app(true);
    let _ = s.update(Message::Prefs(crate::prefs::Msg::Close(
        lucidra_core::settings_v02::Close::Quit,
    )));
    assert_eq!(
        s.settings.general.close(),
        lucidra_core::settings_v02::Close::Quit
    );
    let _ = s.update(Message::CloseRequested(id));
    assert!(!s.bg.hidden);
    assert!(!s.os_media.registered());
    assert_eq!(media.take(), vec!["unregister"]);
}

#[test]
fn ac_bg_5_tray_quit_exits_with_todays_teardown() {
    let (mut s, media, _, id) = app(true);
    let _ = s.update(Message::CloseRequested(id));
    assert!(s.bg.hidden);
    let _ = s.update(Message::Tray(TrayEvent::Quit));
    assert!(
        !s.os_media.registered(),
        "the OS media session is unregistered"
    );
    assert!(media.take().contains(&"unregister"));
}

#[test]
fn ac_bg_5_tray_show_brings_the_window_back() {
    let (mut s, _, _, id) = app(true);
    let _ = s.update(Message::CloseRequested(id));
    assert!(s.bg.hidden);
    let _ = s.update(Message::Tray(TrayEvent::Show));
    assert!(!s.bg.hidden);
    assert!(s.os_media.registered());
}

#[test]
fn ac_bg_7_without_a_tray_close_minimises_and_never_hides() {
    // no tray could be made (`pretend` off: the seam `hide` asks), on every platform
    let (mut s, media, _, id) = app(false);
    let _ = s.update(Message::CloseRequested(id));
    assert!(!s.bg.hidden, "never hidden without a tray");
    assert!(s.os_media.registered(), "and still playing");
    assert!(!media.take().contains(&"unregister"), "not a quit");
}

#[test]
fn ac_bg_6_the_song_ending_while_hidden_keeps_the_app_running() {
    let (mut s, _, _, id) = app(true);
    let _ = s.update(Message::CloseRequested(id));
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Ended,
    )));
    assert!(
        s.bg.hidden,
        "still hidden, still running (ponytail: quit from the tray)"
    );
}

/// AC-SET2-2: Keep in tray hides while a song plays; Quit always quits (and with nothing loaded
/// Keep in tray quits too, so a staged update installs).
#[test]
fn ac_set2_2_close_choice_decides_the_close() {
    use lucidra_core::settings_v02::Close;
    let (mut s, _, _, id) = app(true);
    assert_eq!(s.settings.general.close(), Close::Tray);
    let _ = s.update(Message::Prefs(crate::prefs::Msg::Close(Close::Quit)));
    let _ = s.update(Message::CloseRequested(id));
    assert!(!s.bg.hidden, "Quit always quits");
    let (mut s, _, _, id) = app(true);
    let _ = s.update(Message::CloseRequested(id));
    assert!(s.bg.hidden, "Keep in tray hides while a song is loaded");
}

/// AC-SET2-2: `--tray` (the log-in entry) starts with the window hidden behind the tray.
#[test]
fn ac_set2_2_a_tray_start_hides_the_window_that_opens() {
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.bg.pretend = true;
    s.tray_start = true;
    let _ = s.update(Message::Opened(window::Id::unique()));
    assert!(s.bg.hidden && !s.tray_start);
    // a normal start shows it
    let mut s = State::new(lucidra_core::settings::Settings::default());
    s.bg.pretend = true;
    let _ = s.update(Message::Opened(window::Id::unique()));
    assert!(!s.bg.hidden);
}

/// AC-TAG-11: a tagging run the user wants kept going keeps the process like a song does (the tray
/// where there is one, a minimised window where there is not); without it, closing quits.
#[test]
fn ac_tag_11_close_keeps_the_process_for_a_background_run() {
    use OnClose::*;
    assert_eq!(on_close(false, None, true, true), Hide);
    assert_eq!(on_close(false, None, false, true), Minimise);
    assert_eq!(on_close(false, None, true, false), Quit);
    assert_eq!(on_close(true, Some(Item::Video), true, false), Quit);
    assert_eq!(on_close(true, Some(Item::Song), true, false), Hide);
}
