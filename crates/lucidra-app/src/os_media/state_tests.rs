// SPDX-License-Identifier: GPL-3.0-or-later
//! Fake-backend unit tests for `os_media` (`docs/specs/media-keys.md`, AC-MK-1..5).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lucidra_kit::float_player::Press as FloatPress;
use lucidra_platform::os_media::{Backend, Cover, Event, Metadata, Playback};
use lucidra_player::tags::{Art, Tags};

use crate::app::Message;
use crate::current::{self, Item};
use crate::os_media::{Controller, to_app_message};
use crate::player::{self, Player, Track};
use crate::video::{self, Video};

#[derive(Debug, Clone, PartialEq)]
enum Call {
    Update(Metadata, Option<Cover>, Playback),
    Unregister,
}

#[derive(Default, Clone)]
struct FakeBackend {
    calls: Arc<Mutex<Vec<Call>>>,
}

impl FakeBackend {
    fn take(&self) -> Vec<Call> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Backend for FakeBackend {
    fn update(&mut self, meta: Metadata, cover: Option<Cover>, playback: Playback) {
        self.calls
            .lock()
            .unwrap()
            .push(Call::Update(meta, cover, playback));
    }

    fn unregister(&mut self) {
        self.calls.lock().unwrap().push(Call::Unregister);
    }
}

/// Shared test constructor: disables the Windows HWND wait so controller tests that are not
/// testing HWND arrival run identically on every OS (review4_mk_1).
fn controller() -> Controller {
    let mut ctl = Controller::default();
    ctl.set_require_hwnd(false);
    ctl
}

fn song_player(playing: bool, pos: f64) -> Player {
    let mut pl = Player::default();
    let path = PathBuf::from("/music/track.flac");
    let mut track = Track::new(path.clone());
    track.tagged(Tags {
        title: Some("Glass Harbour".into()),
        artist: Some("A. Composer".into()),
        album: Some("Tides".into()),
        seconds: Some(240.0),
        art: Some(Art::Folder(PathBuf::from("/music/cover.jpg"))),
        ..Tags::default()
    });
    pl.queue.add(vec![track]);
    pl.queue.set_current(0);
    let mut settings = lucidra_core::settings::Settings::default();
    let _ = pl.update(
        player::Msg::Engine(lucidra_player::Event::Started {
            path,
            duration: Some(240.0),
        }),
        &mut settings.player,
    );
    pl.position = pos;
    pl.paused = !playing;
    pl
}

fn playing_video(playing: bool, pos: f64) -> Video {
    let mut v = Video::default();
    v.shown = true;
    v.loaded = true;
    v.path = Some(PathBuf::from("/films/Episode 3.mkv"));
    v.duration = Some(600.0);
    v.position = pos;
    v.paused = !playing;
    v
}

#[test]
fn ac_mk_1_registers_only_when_current_media_exists() {
    let fake = FakeBackend::default();
    let mut ctl = controller();
    ctl.set_backend(Box::new(fake.clone()));
    let pl = Player::default();
    let v = Video::default();
    let t0 = Instant::now();

    // Nothing playing: never registers, never calls backend.
    let _ = ctl.sync(true, None, &pl, &v, t0);
    assert!(!ctl.registered());
    assert!(fake.take().is_empty());

    // Song becomes current: registers and publishes metadata + cover + playback.
    let pl = song_player(true, 12.0);
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert!(ctl.registered());
    let calls = fake.take();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        Call::Update(meta, cover, pb) => {
            assert_eq!(meta.title, "Glass Harbour");
            assert_eq!(meta.artist.as_deref(), Some("A. Composer"));
            assert_eq!(meta.album.as_deref(), Some("Tides"));
            assert_eq!(meta.duration, Some(Duration::from_secs(240)));
            assert_eq!(cover, &Some(Cover::Path(PathBuf::from("/music/cover.jpg"))));
            assert_eq!(*pb, Playback::Playing(Duration::from_secs(12)));
        }
        other => panic!("expected Update, got {other:?}"),
    }
}

#[test]
fn ac_mk_1_and_3_events_route_to_existing_player_and_video_commands() {
    let pl_playing = song_player(true, 30.0);
    let pl_paused = song_player(false, 30.0);
    let v_playing = playing_video(true, 45.0);
    let v_paused = playing_video(false, 45.0);

    // No current media -> events ignored.
    assert!(to_app_message(Event::Toggle, None, &pl_paused, &v_paused).is_none());

    // Song: Toggle, Next, Previous, Stop route through existing current::Msg::Press.
    assert!(matches!(
        to_app_message(Event::Toggle, Some(Item::Song), &pl_playing, &v_paused),
        Some(Message::Current(current::Msg::Press(FloatPress::PlayPause)))
    ));
    assert!(matches!(
        to_app_message(Event::Next, Some(Item::Song), &pl_playing, &v_paused),
        Some(Message::Current(current::Msg::Press(FloatPress::Next)))
    ));
    assert!(matches!(
        to_app_message(Event::Previous, Some(Item::Song), &pl_playing, &v_paused),
        Some(Message::Current(current::Msg::Press(FloatPress::Previous)))
    ));
    assert!(matches!(
        to_app_message(Event::Stop, Some(Item::Song), &pl_playing, &v_paused),
        Some(Message::Current(current::Msg::Press(FloatPress::Stop)))
    ));

    // Play/Pause are idempotent: Play when already playing is a no-op.
    assert!(to_app_message(Event::Play, Some(Item::Song), &pl_playing, &v_paused).is_none());
    assert!(matches!(
        to_app_message(Event::Play, Some(Item::Song), &pl_paused, &v_paused),
        Some(Message::Current(current::Msg::Press(FloatPress::PlayPause)))
    ));
    assert!(to_app_message(Event::Pause, Some(Item::Video), &pl_paused, &v_paused).is_none());
    assert!(matches!(
        to_app_message(Event::Pause, Some(Item::Video), &pl_paused, &v_playing),
        Some(Message::Video(video::Msg::PlayPause))
    ));

    // Seek routes to existing player::Msg::Seek and video::Msg::SeekDone.
    assert!(matches!(
        to_app_message(Event::SeekTo(90.0), Some(Item::Song), &pl_playing, &v_paused),
        Some(Message::Player(player::Msg::Seek(t))) if (t - 90.0).abs() < 0.01
    ));
    assert!(matches!(
        to_app_message(Event::SeekBy(10.0), Some(Item::Video), &pl_paused, &v_playing),
        Some(Message::Video(video::Msg::SeekDone(t))) if (t - 55.0).abs() < 0.01
    ));
}

#[test]
fn ac_mk_2_throttles_position_while_playing_and_silent_while_paused() {
    let fake = FakeBackend::default();
    let mut ctl = controller();
    ctl.set_backend(Box::new(fake.clone()));
    let pl = Player::default();
    let mut v = playing_video(true, 10.0);
    let t0 = Instant::now();

    let _ = ctl.sync(true, Some(Item::Video), &pl, &v, t0);
    assert_eq!(fake.take().len(), 1);

    // 400 ms later: throttled.
    v.position = 10.4;
    let _ = ctl.sync(
        true,
        Some(Item::Video),
        &pl,
        &v,
        t0 + Duration::from_millis(400),
    );
    assert!(fake.take().is_empty());

    // 1000 ms later: updates once.
    v.position = 11.0;
    let _ = ctl.sync(
        true,
        Some(Item::Video),
        &pl,
        &v,
        t0 + Duration::from_secs(1),
    );
    assert_eq!(fake.take().len(), 1);

    // Paused: sends transition once, then zero updates on subsequent ticks.
    v.paused = true;
    let _ = ctl.sync(
        true,
        Some(Item::Video),
        &pl,
        &v,
        t0 + Duration::from_millis(1200),
    );
    assert_eq!(fake.take().len(), 1);
    let _ = ctl.sync(
        true,
        Some(Item::Video),
        &pl,
        &v,
        t0 + Duration::from_secs(5),
    );
    assert!(fake.take().is_empty());
}

#[test]
fn ac_mk_4_and_5_setting_off_and_stop_unregister_cleanly() {
    let fake = FakeBackend::default();
    let mut ctl = controller();
    ctl.set_backend(Box::new(fake.clone()));
    let pl = song_player(true, 5.0);
    let v = Video::default();
    let t0 = Instant::now();

    // Active session
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert!(ctl.registered());
    fake.take();

    // Turning off Settings › Player › Media keys unregisters immediately (AC-MK-4).
    let _ = ctl.sync(
        false,
        Some(Item::Song),
        &pl,
        &v,
        t0 + Duration::from_secs(1),
    );
    assert!(!ctl.registered());
    assert_eq!(fake.take(), vec![Call::Unregister]);

    // Turning back on re-registers.
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(2));
    assert!(ctl.registered());
    assert_eq!(fake.take().len(), 1);

    // Closing / stopping media (item = None) unregisters (AC-MK-5).
    let _ = ctl.sync(true, None, &pl, &v, t0 + Duration::from_secs(3));
    assert!(!ctl.registered());
    assert_eq!(fake.take(), vec![Call::Unregister]);

    // Repeated unregister is a no-op.
    ctl.unregister();
    assert!(fake.take().is_empty());
}

#[test]
fn review_mk_1_waits_for_hwnd_when_required_then_starts_on_arrival() {
    let fake = FakeBackend::default();
    let mut ctl = Controller::default();
    ctl.set_backend(Box::new(fake.clone()));
    ctl.set_require_hwnd(true);
    let pl = song_player(true, 10.0);
    let v = Video::default();
    let t0 = Instant::now();

    // Without HWND: must not register or call backend.
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert!(!ctl.registered(), "must wait for HWND before registering");
    assert!(fake.take().is_empty());

    // Once HWND arrives, next sync registers immediately.
    ctl.set_hwnd(0x1234);
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(1));
    assert!(ctl.registered(), "must register once HWND arrives");
    assert_eq!(fake.take().len(), 1);
}

#[test]
fn review_mk_5_fast_key_skips_unchanged_ticks_and_shares_arc_cover() {
    let fake = FakeBackend::default();
    let mut ctl = controller();
    ctl.set_backend(Box::new(fake.clone()));
    let mut pl = song_player(true, 10.0);
    // Replace art with embedded cover so we test Arc<[u8]> sharing.
    if let Some(t) = pl.queue.get_mut(0) {
        t.tagged(Tags {
            title: Some("Glass Harbour".into()),
            artist: Some("A. Composer".into()),
            album: Some("Tides".into()),
            seconds: Some(240.0),
            art: Some(Art::Embedded(PathBuf::from("/music/track.flac"))),
            ..Tags::default()
        });
    }
    let v = Video::default();
    let t0 = Instant::now();

    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert_eq!(fake.take().len(), 1);

    // 60 unchanged ticks at the same second short-circuit via FastKey (zero backend calls).
    for i in 1..=60 {
        let _ = ctl.sync(
            true,
            Some(Item::Song),
            &pl,
            &v,
            t0 + Duration::from_millis(i * 16),
        );
    }
    assert!(fake.take().is_empty());

    // Delivering embedded cover bytes as Arc<[u8]> invalidates FastKey and resends the same Arc.
    let key = pl.queue.get(0).unwrap().art_key().unwrap().to_string();
    let shared: Arc<[u8]> = Arc::from(b"\x89PNG\r\n\x1a\nembedded".as_slice());
    let ptr = shared.as_ptr();
    ctl.cover_loaded(key, Some(shared));
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(2));
    let calls = fake.take();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        Call::Update(_, Some(Cover::Bytes { bytes, .. }), _) => {
            assert_eq!(
                bytes.as_ptr(),
                ptr,
                "cover bytes must be shared via Arc, not cloned"
            );
        }
        other => panic!("expected Update with Arc cover bytes, got {other:?}"),
    }
}

fn app_with_song() -> (
    crate::app::State,
    FakeBackend,
    Arc<crate::player::tests::Fake>,
) {
    let mut s = crate::app::State::new(lucidra_core::settings::Settings::default());
    let media_fake = FakeBackend::default();
    s.os_media.set_backend(Box::new(media_fake.clone()));
    s.os_media.set_require_hwnd(false);
    let eng_fake = Arc::new(crate::player::tests::Fake::default());
    s.player = Player::with_engine(eng_fake.clone());
    let path = PathBuf::from("/music/track.flac");
    let mut track = Track::new(path.clone());
    track.tagged(Tags {
        title: Some("Glass Harbour".into()),
        artist: Some("A. Composer".into()),
        album: Some("Tides".into()),
        seconds: Some(240.0),
        art: Some(Art::Embedded(path.clone())),
        ..Tags::default()
    });
    s.player.queue.add(vec![track]);
    s.player.queue.play(0);
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Started {
            path,
            duration: Some(240.0),
        },
    )));
    s.player.paused = true;
    // Sync once via a harmless update so the session is registered.
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Position(10.0),
    )));
    media_fake.take();
    eng_fake.take();
    (s, media_fake, eng_fake)
}

#[test]
fn review_mk_9_media_keys_toggle_off_unregisters_through_state_update() {
    let (mut s, fake, _) = app_with_song();
    assert!(s.os_media.registered());

    let _ = s.update(Message::MediaKeys(false));
    assert!(!s.settings.player.media_keys);
    assert!(!s.os_media.registered());
    assert_eq!(fake.take(), vec![Call::Unregister]);

    let _ = s.update(Message::MediaKeys(true));
    assert!(s.settings.player.media_keys);
    assert!(s.os_media.registered());
    assert_eq!(fake.take().len(), 1);
}

#[test]
fn review_mk_9_quit_unregisters_through_state_update() {
    let (mut s, fake, _) = app_with_song();
    assert!(s.os_media.registered());
    // (✕ with a song hides instead since spec BG: the switch off is the plain quit)
    s.settings.general.close = lucidra_core::settings_v02::Close::Quit;

    let _ = s.update(Message::CloseRequested(iced::window::Id::unique()));
    assert!(!s.os_media.registered());
    assert_eq!(fake.take(), vec![Call::Unregister]);
}

#[test]
fn review_mk_9_os_media_event_routes_through_step_to_engine() {
    let (mut s, _, eng) = app_with_song();
    assert!(s.player.paused);

    // Event::Play on a paused song routes through step -> current::Msg::Press(PlayPause) -> engine.
    let _ = s.update(Message::OsMedia(crate::os_media::Msg::Event(Event::Play)));
    let cmds = eng.take();
    assert!(
        cmds.iter().any(|c| c.contains("pause")),
        "expected OS Play event to unpause player engine, got {cmds:?}"
    );

    // Event::SeekTo routes through step -> player::Msg::Seek -> engine.
    let _ = s.update(Message::OsMedia(crate::os_media::Msg::Event(
        Event::SeekTo(75.0),
    )));
    let cmds = eng.take();
    assert!(
        cmds.iter().any(|c| c.contains("seek")),
        "expected OS SeekTo event to seek player engine, got {cmds:?}"
    );
}

#[test]
fn review_mk_9_embedded_cover_msg_resends_metadata_with_cover() {
    let (mut s, fake, _) = app_with_song();
    let key = s
        .player
        .queue
        .get(0)
        .unwrap()
        .art_key()
        .unwrap()
        .to_string();
    let bytes: Arc<[u8]> = Arc::from(b"\x89PNG\r\n\x1a\ncover-data".as_slice());

    let _ = s.update(Message::OsMedia(crate::os_media::Msg::Cover(
        key,
        Some(bytes.clone()),
    )));
    let calls = fake.take();
    assert_eq!(calls.len(), 1);
    match &calls[0] {
        Call::Update(_, Some(Cover::Bytes { bytes: got, .. }), _) => {
            assert_eq!(got.as_ptr(), bytes.as_ptr());
        }
        other => panic!("expected Update with embedded cover bytes, got {other:?}"),
    }
}

#[test]
fn review_mk_9_app_starts_without_hwnd_then_registers_on_os_media_hwnd() {
    let mut s = crate::app::State::new(lucidra_core::settings::Settings::default());
    let fake = FakeBackend::default();
    s.os_media.set_backend(Box::new(fake.clone()));
    s.os_media.set_require_hwnd(true);
    let eng_fake = Arc::new(crate::player::tests::Fake::default());
    s.player = Player::with_engine(eng_fake);
    let path = PathBuf::from("/music/track.flac");
    s.player.queue.add(vec![Track::new(path.clone())]);
    s.player.queue.play(0);
    let _ = s.update(Message::Player(player::Msg::Engine(
        lucidra_player::Event::Started {
            path,
            duration: Some(120.0),
        },
    )));
    assert!(
        !s.os_media.registered(),
        "must not register before OsMediaHwnd arrives"
    );
    assert!(fake.take().is_empty());

    let _ = s.update(Message::OsMediaHwnd(0x5678));
    assert!(
        s.os_media.registered(),
        "must register as soon as OsMediaHwnd arrives"
    );
    assert_eq!(fake.take().len(), 1);
}

#[test]
fn review_mk_13_unregister_drops_live_backend_and_ends_subscription() {
    // Use a fake backend factory (never touches the host's real D-Bus) to verify subscription is
    // Some while registered and None once unregister() drops the backend (review2_mk_10).
    let fake = FakeBackend::default();
    let mut ctl = controller();
    {
        let fake = fake.clone();
        ctl.set_backend_factory(move || Box::new(fake.clone()));
    }
    let pl = song_player(true, 5.0);
    let v = Video::default();
    let t0 = Instant::now();

    assert!(ctl.subscription().is_none());
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert!(ctl.registered());
    assert!(
        ctl.subscription().is_some(),
        "live session must expose an event subscription"
    );

    ctl.unregister();
    assert!(!ctl.registered());
    assert!(
        ctl.subscription().is_none(),
        "unregister must drop live backend so subscription ends"
    );
    assert!(fake.take().contains(&Call::Unregister));
}

#[test]
fn review_mk_13_close_without_window_id_unregisters() {
    let (mut s, fake, _) = app_with_song();
    // `State::new` starts with `window == None` (before `Window::Opened`).
    assert!(s.os_media.registered());

    let _ = s.update(Message::Chrome(lucidra_kit::header::Event::Caption(
        lucidra_kit::header::Caption::Close,
    )));
    assert!(!s.os_media.registered());
    assert_eq!(fake.take(), vec![Call::Unregister]);
}

#[test]
fn review2_mk_6_dead_backend_restarts_at_most_once_per_media_change() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[derive(Clone)]
    struct DyingFake {
        alive: Arc<AtomicBool>,
        updates: Arc<AtomicUsize>,
    }
    impl Backend for DyingFake {
        fn update(&mut self, _: Metadata, _: Option<Cover>, _: Playback) {
            self.updates.fetch_add(1, Ordering::Relaxed);
        }
        fn unregister(&mut self) {}
        fn is_alive(&self) -> bool {
            self.alive.load(Ordering::Acquire)
        }
    }

    let starts = Arc::new(AtomicUsize::new(0));
    let updates = Arc::new(AtomicUsize::new(0));
    let alive = Arc::new(AtomicBool::new(true));
    let mut ctl = controller();
    {
        let starts = starts.clone();
        let updates = updates.clone();
        let alive = alive.clone();
        ctl.set_backend_factory(move || {
            starts.fetch_add(1, Ordering::Relaxed);
            alive.store(true, Ordering::Release);
            Box::new(DyingFake {
                alive: alive.clone(),
                updates: updates.clone(),
            })
        });
    }

    let mut pl = song_player(true, 10.0);
    let v = Video::default();
    let t0 = Instant::now();

    // Initial start.
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    assert_eq!(starts.load(Ordering::Relaxed), 1);
    assert!(ctl.registered());

    // First death on same track -> restarts once.
    alive.store(false, Ordering::Release);
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(1));
    assert_eq!(starts.load(Ordering::Relaxed), 2);
    assert!(ctl.registered());

    // Second death on same track -> must NOT loop-restart.
    alive.store(false, Ordering::Release);
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(2));
    assert_eq!(starts.load(Ordering::Relaxed), 2);
    assert!(!ctl.registered());

    // Changing to a different track -> allowed to restart once for the new media.
    if let Some(t) = pl.queue.get_mut(0) {
        t.title = "Second Track".into();
    }
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(3));
    assert_eq!(starts.load(Ordering::Relaxed), 3);
    assert!(ctl.registered());
}

#[test]
fn review3_mk_5_identical_tags_and_repeat_one_bump_play_seq() {
    let fake = FakeBackend::default();
    let mut ctl = controller();
    ctl.set_backend(Box::new(fake.clone()));
    let mut pl = song_player(true, 10.0);
    // Add a second track with identical title/artist/album tags.
    let mut track2 = Track::new(PathBuf::from("/music/track_copy.flac"));
    track2.tagged(Tags {
        title: Some("Glass Harbour".into()),
        artist: Some("A. Composer".into()),
        album: Some("Tides".into()),
        seconds: Some(240.0),
        ..Tags::default()
    });
    pl.queue.add(vec![track2]);
    let v = Video::default();
    let t0 = Instant::now();

    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0);
    let seq1 = match fake.take().pop().unwrap() {
        Call::Update(m, _, _) => m.play_seq,
        other => panic!("expected Update, got {other:?}"),
    };

    // Repeat-one / restart of the same track (10 s -> 0 s): play_seq must bump.
    pl.position = 0.0;
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(2));
    let seq2 = match fake.take().pop().unwrap() {
        Call::Update(m, _, _) => m.play_seq,
        other => panic!("expected Update, got {other:?}"),
    };
    assert!(seq2 > seq1, "repeat-one restart must bump play_seq");

    // Next track with identical tags: play_seq must bump again.
    pl.queue.set_current(1);
    let _ = ctl.sync(true, Some(Item::Song), &pl, &v, t0 + Duration::from_secs(4));
    let seq3 = match fake.take().pop().unwrap() {
        Call::Update(m, _, _) => m.play_seq,
        other => panic!("expected Update, got {other:?}"),
    };
    assert!(
        seq3 > seq2,
        "new item with identical tags must bump play_seq"
    );
}

/// AC-MK-9: a key press and the shell's copy of it count once; a later press counts again;
/// a different command and seeks are never swallowed.
#[test]
fn ac_mk_9_identical_command_within_150ms_acts_once() {
    let mut c = Controller::default();
    let t0 = Instant::now();
    assert!(c.accept(Event::Toggle, t0));
    assert!(!c.accept(Event::Toggle, t0 + Duration::from_millis(40)));
    assert!(c.accept(Event::Next, t0 + Duration::from_millis(50)));
    assert!(c.accept(Event::Next, t0 + Duration::from_millis(400)));
    assert!(c.accept(Event::SeekBy(5.0), t0 + Duration::from_millis(401)));
    assert!(c.accept(Event::SeekBy(5.0), t0 + Duration::from_millis(402)));
}
