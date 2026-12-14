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
    let mut ctl = Controller::default();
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
    let mut ctl = Controller::default();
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
    let mut ctl = Controller::default();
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
    let mut ctl = Controller::default();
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
