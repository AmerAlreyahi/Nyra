// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_player::disc::Pick;
use std::sync::Mutex as StdMutex;

/// A recording engine (no mpv): what the Player asked of it.
#[derive(Default)]
pub struct Fake {
    pub calls: StdMutex<Vec<String>>,
    frames: Arc<Frames>,
    /// What `want_position` was told last.
    pub wanted: std::sync::atomic::AtomicBool,
}

impl Fake {
    fn log(&self, s: String) {
        self.calls.lock().unwrap().push(s);
    }
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl VideoEngine for Fake {
    fn load_part(&self, path: &Path, pick: Pick, start: f64, paused: bool) {
        let part = match pick {
            Pick::Film => String::new(),
            other => format!(" {other:?}"),
        };
        self.log(format!(
            "load {}{part} {start} {paused}",
            path.file_name().unwrap().to_string_lossy()
        ));
    }
    fn disc_key(&self, key: lucidra_player::disc::Key) {
        self.log(format!("disc {key:?}"));
    }
    fn set_paused(&self, paused: bool) {
        self.log(format!("pause {paused}"));
    }
    fn seek(&self, secs: f64, exact: bool) {
        self.log(format!("seek {secs} {exact}"));
    }
    fn frame_step(&self, forward: bool) {
        self.log(format!("step {forward}"));
    }
    fn set_speed(&self, speed: f64) {
        self.log(format!("speed {speed}"));
    }
    fn set_ab_loop(&self, a: Option<f64>, b: Option<f64>) {
        self.log(format!("ab {a:?} {b:?}"));
    }
    fn set_loop_file(&self, on: bool) {
        self.log(format!("loop-file {on}"));
    }
    fn set_volume(&self, percent: u8) {
        self.log(format!("volume {percent}"));
    }
    fn set_muted(&self, muted: bool) {
        self.log(format!("mute {muted}"));
    }
    fn set_audio(&self, id: Option<i64>) {
        self.log(format!("aid {id:?}"));
    }
    fn set_subtitle(&self, id: Option<i64>) {
        self.log(format!("sid {id:?}"));
    }
    fn add_subtitle(&self, path: &Path) {
        self.log(format!(
            "sub-add {}",
            path.file_name().unwrap().to_string_lossy()
        ));
    }
    fn set_hwdec(&self, on: bool) {
        self.log(format!("hwdec {on}"));
    }
    fn set_subtitle_position(&self, percent: u32) {
        self.log(format!("sub-pos {percent}"));
    }
    fn set_subtitle_delay(&self, secs: f64) {
        self.log(format!("sub-delay {secs}"));
    }
    fn set_subtitle_scale(&self, scale: f64) {
        self.log(format!("sub-scale {scale}"));
    }
    fn set_view(&self, view: lucidra_player::View) {
        // (a step of a change of size says by how much)
        let step = match view.scale {
            (1.0, 1.0) => String::new(),
            (x, y) => format!(" x{x:.3} {y:.3}"),
        };
        self.log(format!(
            "view {:?} {:.3} {:.3} {:.3}{step}",
            view.size, view.zoom, view.pan.0, view.pan.1
        ));
    }
    fn set_second_subtitle(&self, id: Option<i64>) {
        self.log(format!("sid2 {id:?}"));
    }
    fn set_subtitle_style(&self, style: &lucidra_core::film::SubStyle) {
        self.log(format!("sub-style {style:?}"));
    }
    fn set_look(&self, look: &lucidra_core::film::Look, smooth: bool) {
        self.log(format!("look {look:?} {smooth}"));
    }
    fn set_equaliser(&self, gains: Option<lucidra_core::film::Gains>) {
        self.log(format!("eq {gains:?}"));
    }
    fn set_audio_delay(&self, secs: f64) {
        self.log(format!("audio-delay {secs}"));
    }
    fn set_audio_device(&self, name: &str) {
        self.log(format!("audio-device {name}"));
    }
    fn add_sound(&self, path: &Path) {
        self.log(format!("audio-add {}", path.display()));
    }
    fn set_speakers(&self, speakers: lucidra_core::film::Speakers) {
        self.log(format!("speakers {speakers:?}"));
    }
    fn set_even_sound(&self, on: bool) {
        self.log(format!("even {on}"));
    }
    fn watch_devices(&self) {
        self.log("devices".into());
    }
    fn save_picture(&self, to: &Path) {
        self.log(format!("save {}", to.display()));
    }
    fn record(&self, to: &Path) {
        let name = to.file_name().unwrap_or_default();
        self.log(format!("record {}", name.to_string_lossy()));
    }
    fn record_stop(&self) {
        self.log("record-stop".into());
    }
    fn want_position(&self, wanted: bool) {
        self.wanted
            .store(wanted, std::sync::atomic::Ordering::Relaxed);
    }
    fn stop(&self) {
        self.log("stop".into());
    }
    fn frames(&self) -> Arc<Frames> {
        self.frames.clone()
    }
}

/// A Player showing `name`, loaded and playing on a fake engine of `secs`.
pub fn playing(name: &str, secs: f64, settings: &mut Settings) -> (Video, Arc<Fake>) {
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open(PathBuf::from(format!("/films/{name}")), settings);
    v.engine_ready(fake.clone(), settings);
    let path = v.path.clone().unwrap();
    send(
        &mut v,
        Msg::Engine(VideoEvent::Loaded {
            path,
            duration: Some(secs),
        }),
        settings,
    );
    let paused = v.resume.is_some();
    send(&mut v, Msg::Engine(VideoEvent::Paused(paused)), settings);
    // (its first picture came)
    v.still_since = None;
    fake.take();
    (v, fake)
}

/// Stress test 2026-12-25: a film that is over before its first picture (a damaged file; a link whose server cannot give
/// a part of a file) says that it cannot play: no black stage, no old picture, and it was not watched. One whose places
/// were not told, because nobody saw them, is over like another.
#[test]
fn a_film_that_shows_nothing_says_so() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    v.still_since = Some(Instant::now());
    let fx = send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert_eq!(v.failure, Some(Failure::Unplayable(NOTHING_CAME.into())));
    assert!(!v.loaded && !v.ended && fx.seen.is_none());
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    v.still_since = Instant::now().checked_sub(Duration::from_secs(99));
    let fx = send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.ended && v.failure.is_none() && fx.seen.is_some());
    // (a picture that lasts a moment)
    let (mut v, _f) = playing("a.gif", 0.04, &mut s);
    v.still_since = Some(Instant::now());
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.ended && v.failure.is_none());
}

pub fn send(v: &mut Video, msg: Msg, settings: &mut Settings) -> Effects {
    v.update(msg, settings).1
}

fn calls(f: &Fake) -> Vec<String> {
    f.take()
        .into_iter()
        .filter(|c| !c.starts_with("sub-pos"))
        .collect()
}

#[test]
fn ac_video_1_open_loads_the_film_playing_and_makes_the_engine_once() {
    let mut s = Settings::default();
    let mut v = Video::default();
    let (_, fx) = v.open(PathBuf::from("/films/a.mkv"), &mut s);
    assert!(v.shown && v.starting && !fx.save);
    assert!(v.engine.is_none(), "made on a worker thread, not here");
    let fake = Arc::new(Fake::default());
    v.engine_ready(fake.clone(), &s);
    assert_eq!(calls(&fake), ["load a.mkv 0 false"]);
    // a second film replaces it on the same engine
    let _ = v.open(PathBuf::from("/films/b.mkv"), &mut s);
    assert!(!v.starting);
    assert_eq!(calls(&fake), ["load b.mkv 0 false"]);
}

/// Owner, 2026-12-24: the engine opens the film while the window is still being made. Then it is only
/// let go, not asked again; another film, or the same from another place, is loaded as ever.
#[test]
fn an_engine_that_opens_the_film_already_is_not_asked_again() {
    let mut s = Settings::default();
    let asked = |name: &str, start: f64| {
        Some(Asked {
            path: PathBuf::from(format!("/films/{name}")),
            start,
            paused: false,
        })
    };
    for (film, want) in [
        (asked("a.mkv", 0.0), "pause false"),
        (asked("b.mkv", 0.0), "load a.mkv 0 false"),
        (asked("a.mkv", 9.0), "load a.mkv 0 false"),
        (None, "load a.mkv 0 false"),
    ] {
        let mut v = Video::default();
        let _ = v.open(PathBuf::from("/films/a.mkv"), &mut s);
        let (fake, g) = (Arc::new(Fake::default()), v.generation);
        let started = Msg::Started(g, Ok(Engine(fake.clone(), film.clone())));
        send(&mut v, started, &mut s);
        assert_eq!(calls(&fake), [want], "{film:?}");
    }
}

#[test]
fn ac_video_2_a_stale_engine_and_stale_events_are_dropped() {
    let mut s = Settings::default();
    let (mut v, _fake) = playing("a.mkv", 100.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Loaded {
            path: "/films/old.mkv".into(),
            duration: Some(5.0),
        }),
        &mut s,
    );
    assert_eq!(v.duration, Some(100.0), "another file's Loaded is ignored");
    let g = v.generation;
    let _ = v.close(&mut s);
    assert!(
        v.engine.is_none() && v.frames.is_none(),
        "closing drops the engine"
    );
    assert!(v.generation > g);
    let late = Arc::new(Fake::default());
    send(&mut v, Msg::Started(g, Ok(Engine(late, None))), &mut s);
    assert!(
        v.engine.is_none(),
        "an engine made for a closed Player is dropped"
    );
}

#[test]
fn ac_video_3_the_chrome_hides_after_idle_but_not_while_over_or_in_a_menu() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    assert!(v.chrome && v.may_hide());
    let t0 = Instant::now();
    v.idle_since(t0);
    send(&mut v, Msg::Beat(t0 + Duration::from_millis(1900)), &mut s);
    assert!(v.chrome);
    send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
    assert!(!v.chrome, "hidden after 2 s");
    assert!(!v.needs_beat(), "no clock while hidden");
    // a 2 px move does not wake it; a 10 px one does
    send(&mut v, Msg::Moved(Point::new(100.0, 100.0)), &mut s);
    v.chrome = false;
    send(&mut v, Msg::Moved(Point::new(102.0, 100.0)), &mut s);
    assert!(!v.chrome);
    send(&mut v, Msg::Moved(Point::new(112.0, 100.0)), &mut s);
    assert!(v.chrome);
    // paused it hides too (owner 2026-12-23: a still frame can be looked at bare)
    let (mut p, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut p, Msg::Engine(VideoEvent::Paused(true)), &mut s);
    p.idle_since(t0);
    send(&mut p, Msg::Beat(t0 + IDLE), &mut s);
    assert!(!p.chrome && !p.needs_beat());
    for hold in [Msg::Over(region::CARD, true), Msg::Menu(Menu::More)] {
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, hold, &mut s);
        v.idle_since(t0);
        send(&mut v, Msg::Beat(t0 + IDLE * 3), &mut s);
        assert!(v.chrome);
    }
    // a menu picked under the pointer: its hover goes with it, the chrome may hide again
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Menu(Menu::More), &mut s);
    send(&mut v, Msg::Over(region::MENU, true), &mut s);
    send(&mut v, Msg::Speed(2.0), &mut s);
    assert!(!v.over.any() && v.may_hide());
    // while scrubbing, at the end, and over the error card it stays too
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Seek(10.0), &mut s);
    assert!(!v.may_hide());
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(!v.may_hide());
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Failed {
            path: "/films/a.mkv".into(),
            message: "x".into(),
        }),
        &mut s,
    );
    assert!(!v.may_hide());
}

/// AC-UXF-1: the video chrome stays while any region is hovered or a context menu / focus
/// holds it; a click, key or leaving a region restarts the idle clock.
#[test]
fn ac_uxf_1_the_video_chrome_stays_while_used() {
    let mut s = Settings::default();
    let t0 = Instant::now();
    // two regions: leaving one while on the other keeps it
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Over(region::TOP, true), &mut s);
    send(&mut v, Msg::Over(region::CARD, true), &mut s);
    send(&mut v, Msg::Over(region::TOP, false), &mut s);
    assert!(!v.may_hide());
    send(&mut v, Msg::Over(region::CARD, false), &mut s);
    assert!(v.may_hide());
    // a context menu / keyboard focus (set by the app) holds it
    v.held = true;
    assert!(!v.may_hide());
    v.held = false;
    // leaving a card restarts the clock: no hide on the very next beat
    v.idle_since(t0 - IDLE * 3);
    send(&mut v, Msg::Over(region::CARD, false), &mut s);
    send(&mut v, Msg::Beat(Instant::now()), &mut s);
    assert!(v.chrome, "the exit was activity");
    // a key (volume, seek) and a menu pick restart it
    for msg in [
        Msg::Key(Key::VolumeUp),
        Msg::Key(Key::Seek {
            forward: true,
            fine: false,
        }),
        Msg::Speed(1.5),
    ] {
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        v.idle_since(t0 - IDLE * 3);
        send(&mut v, msg.clone(), &mut s);
        send(&mut v, Msg::Beat(Instant::now()), &mut s);
        assert!(v.chrome, "{msg:?} restarts the clock");
    }
}

#[test]
fn ac_video_3_the_subtitle_is_lifted_over_the_card_while_it_shows() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    // a 1280 × 720 film in a 1280 × 720 stage: no bar, the card's top 128 px up
    f.frames.set_video(1280, 720);
    send(&mut v, Msg::Viewport(Size::new(1280.0, 720.0)), &mut s);
    assert_eq!(f.take(), ["sub-pos 82"]);
    // in a 1280 × 800 stage the 40 px bar under the picture takes part of it
    send(&mut v, Msg::Viewport(Size::new(1280.0, 800.0)), &mut s);
    assert_eq!(f.take(), ["sub-pos 88"]);
    let t0 = Instant::now();
    v.idle_since(t0);
    send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
    assert_eq!(f.take(), ["sub-pos 100"]);
}

#[test]
fn ac_video_4_keys_seek_clamped_and_never_mirrored() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    v.position = 50.0;
    let key = |v: &mut Video, k, s: &mut Settings| send(v, Msg::Key(k), s);
    key(
        &mut v,
        Key::Seek {
            forward: true,
            fine: false,
        },
        &mut s,
    );
    key(
        &mut v,
        Key::Seek {
            forward: false,
            fine: true,
        },
        &mut s,
    );
    key(&mut v, Key::Jump { forward: true }, &mut s);
    key(&mut v, Key::Jump { forward: false }, &mut s);
    key(&mut v, Key::End, &mut s);
    key(&mut v, Key::Jump { forward: true }, &mut s);
    key(&mut v, Key::Start, &mut s);
    key(
        &mut v,
        Key::Seek {
            forward: false,
            fine: false,
        },
        &mut s,
    );
    assert_eq!(
        calls(&f),
        [
            "seek 55 true",
            "seek 54 true",
            "seek 64 true",
            "seek 54 true",
            "seek 100 true",
            "seek 100 true",
            "seek 0 true",
            "seek 0 true"
        ]
    );
    // the scrubber: keyframes while it moves, exact at the end; mpv positions wait
    send(&mut v, Msg::Seek(30.0), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(3.0)), &mut s);
    assert_eq!(v.position, 30.0);
    send(&mut v, Msg::SeekDone(31.0), &mut s);
    assert_eq!(calls(&f), ["seek 30 false", "seek 31 true"]);
    // play / pause, and Replay at the end
    send(&mut v, Msg::PlayPause, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    send(&mut v, Msg::PlayPause, &mut s);
    assert_eq!(calls(&f), ["pause true", "seek 0 true", "pause false"]);
}

#[test]
fn ac_video_4_the_keys_map_and_ignore_what_a_widget_took() {
    use iced::keyboard::{self, Key as K, key::Named};
    let ev = |k: K, m| {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers: m,
            text: None,
            repeat: false,
        })
    };
    let map = |e, st| match on_event(e, st, window::Id::unique()) {
        Some(Msg::Key(k)) => Some(k),
        _ => None,
    };
    let free = iced::event::Status::Ignored;
    let none = keyboard::Modifiers::empty();
    assert_eq!(
        map(ev(K::Named(Named::Space), none), free),
        Some(Key::PlayPause)
    );
    let ctrl = keyboard::Modifiers::COMMAND;
    assert_eq!(
        map(ev(K::Character("r".into()), ctrl), free),
        Some(Key::Record)
    );
    assert_eq!(
        map(
            ev(K::Named(Named::ArrowLeft), keyboard::Modifiers::SHIFT),
            free
        ),
        Some(Key::Seek {
            forward: false,
            fine: true
        })
    );
    for (c, k) in [
        ("k", Key::PlayPause),
        ("J", Key::Jump { forward: false }),
        (".", Key::Frame { forward: true }),
        ("]", Key::Faster),
        ("\\", Key::NormalSpeed),
        ("c", Key::Captions),
        ("v", Key::NextSubtitle),
        ("a", Key::AudioMenu),
        ("f", Key::Fullscreen),
        ("m", Key::Mute),
    ] {
        assert_eq!(map(ev(K::Character(c.into()), none), free), Some(k), "{c}");
    }
    assert_eq!(
        map(
            ev(K::Named(Named::Space), none),
            iced::event::Status::Captured
        ),
        None
    );
    assert_eq!(
        map(
            ev(K::Character("f".into()), keyboard::Modifiers::CTRL),
            free
        ),
        None
    );
}

#[test]
fn ac_video_5_volume_and_mute_are_the_players_and_remembered() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    s.player.volume = 98;
    let fx = send(&mut v, Msg::Key(Key::VolumeUp), &mut s);
    assert!(fx.save);
    assert_eq!(s.player.volume, 100);
    send(&mut v, Msg::Key(Key::VolumeDown), &mut s);
    send(&mut v, Msg::Key(Key::Mute), &mut s);
    assert!(s.player.muted);
    // a volume change unmutes
    send(&mut v, Msg::Volume(40), &mut s);
    assert!(!s.player.muted);
    assert_eq!(
        calls(&f),
        [
            "volume 100",
            "volume 95",
            "mute true",
            "volume 40",
            "mute false"
        ]
    );
}

#[test]
fn ac_video_6_speed_steps_within_the_range() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    for _ in 0..20 {
        send(&mut v, Msg::Key(Key::Faster), &mut s);
    }
    assert_eq!(v.speed, SPEED_MAX);
    send(&mut v, Msg::Key(Key::NormalSpeed), &mut s);
    for _ in 0..20 {
        send(&mut v, Msg::Key(Key::Slower), &mut s);
    }
    assert_eq!(v.speed, SPEED_MIN);
    send(&mut v, Msg::Menu(Menu::More), &mut s);
    send(&mut v, Msg::Speed(1.5), &mut s);
    assert_eq!(v.menu, None, "picking closes the menu");
    assert_eq!(calls(&f).last().unwrap(), "speed 1.5");
}

pub fn track(kind: TrackKind, id: i64, selected: bool) -> Track {
    Track {
        kind,
        id,
        title: None,
        lang: None,
        codec: None,
        channels: None,
        external: false,
        file: None,
        selected,
    }
}

#[test]
fn ac_video_7_tracks_menus_and_v_cycles_with_off() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    let subs = |sel: Option<i64>| {
        vec![
            track(TrackKind::Video, 1, true),
            track(TrackKind::Audio, 1, true),
            track(TrackKind::Subtitle, 1, sel == Some(1)),
            track(TrackKind::Subtitle, 2, sel == Some(2)),
        ]
    };
    send(&mut v, Msg::Engine(VideoEvent::Tracks(subs(None))), &mut s);
    assert!(!v.subtitles_on());
    assert_eq!(v.next_subtitle(), Some(1));
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(subs(Some(1)))),
        &mut s,
    );
    assert_eq!(v.next_subtitle(), Some(2));
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(subs(Some(2)))),
        &mut s,
    );
    assert_eq!(v.next_subtitle(), None, "Off after the last");
    send(&mut v, Msg::Key(Key::NextSubtitle), &mut s);
    send(&mut v, Msg::Menu(Menu::Subtitles), &mut s);
    assert_eq!(v.menu, Some(Menu::Subtitles));
    send(&mut v, Msg::Key(Key::AudioMenu), &mut s);
    assert_eq!(v.menu, Some(Menu::Audio), "one menu at a time");
    send(&mut v, Msg::Audio(Some(2)), &mut s);
    assert_eq!(v.menu, None);
    v.add_subtitle(Path::new("/films/a.en.srt"));
    assert_eq!(
        calls(&f),
        ["sid None", "devices", "aid Some(2)", "sub-add a.en.srt"]
    );
}

#[test]
fn ac_video_7_track_labels() {
    let s = crate::i18n::LANGUAGES[0].strings;
    let mut t = track(TrackKind::Audio, 2, false);
    assert_eq!(label(&t, s), "Track 2");
    t.lang = Some("ara".into());
    t.channels = Some(6);
    assert_eq!(label(&t, s), "العربية · 5.1");
    t.title = Some("Commentary".into());
    assert_eq!(label(&t, s), "Commentary · العربية · 5.1");
    let mut sub = track(TrackKind::Subtitle, 1, false);
    sub.title = Some("English (SDH)".into());
    sub.lang = Some("eng".into());
    assert_eq!(label(&sub, s), "English (SDH)");
    sub.lang = Some("xyz".into());
    sub.title = None;
    assert_eq!(label(&sub, s), "xyz");
}

#[test]
fn ac_video_8_frame_steps() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Key(Key::Frame { forward: true }), &mut s);
    send(&mut v, Msg::Key(Key::Frame { forward: false }), &mut s);
    assert_eq!(calls(&f), ["step true", "step false"]);
}

#[test]
fn ac_video_9_resume_is_offered_between_30_s_and_95_percent() {
    let mut s = Settings::default();
    // left at 600 s of 1000: remembered on close
    let (mut v, _f) = playing("film.mkv", 1000.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(600.0)), &mut s);
    let fx = send(&mut v, Msg::Close, &mut s);
    assert!(fx.save);
    assert_eq!(s.video.resume_at("/films/film.mkv"), Some(600.0));
    // opened again: the card, paused at the first frame, counting once it shows
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    assert_eq!(v.resume.map(|r| r.at), Some(600.0));
    assert!(v.resume.unwrap().since.is_some() && v.needs_beat());
    // Enter resumes
    send(&mut v, Msg::Key(Key::Enter), &mut s);
    assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
    assert!(v.resume.is_none());
    // after 8 s it resumes by itself
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    let since = v.resume.unwrap().since.unwrap();
    send(&mut v, Msg::Beat(since + Duration::from_secs(7)), &mut s);
    assert!(v.resume.is_some());
    send(&mut v, Msg::Beat(since + RESUME_AFTER), &mut s);
    assert!(v.resume.is_none());
    assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
    // Start over plays from the start; Esc is Resume
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    send(&mut v, Msg::StartOver, &mut s);
    assert_eq!(calls(&f), ["pause false"]);
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    let _ = v.escape(&mut s);
    assert_eq!(calls(&f), ["seek 600 true", "pause false"]);
    // watched past 95 %: forgotten; under 30 s: nothing to resume
    send(&mut v, Msg::Engine(VideoEvent::Position(960.0)), &mut s);
    let _ = v.close(&mut s);
    assert_eq!(s.video.resume_at("/films/film.mkv"), None);
    let (mut v, _f) = playing("short.mkv", 1000.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(20.0)), &mut s);
    let _ = v.close(&mut s);
    assert_eq!(s.video.resume_at("/films/short.mkv"), None);
    let (v, _f) = playing("short.mkv", 1000.0, &mut s);
    assert!(v.resume.is_none());
}

#[test]
fn ac_video_9_a_saved_place_past_the_watched_mark_plays_from_the_start() {
    let mut s = Settings::default();
    s.video.remember("/films/f.mkv", Some(990.0));
    let (v, _f) = playing("f.mkv", 1000.0, &mut s);
    assert!(v.resume.is_none());
    assert_eq!(s.video.resume_at("/films/f.mkv"), None);
}

#[test]
fn ac_video_10_errors_show_the_card_and_retry() {
    let mut s = Settings::default();
    let mut v = Video::default();
    let _ = v.open(PathBuf::from("/films/a.mkv"), &mut s);
    let g = v.generation;
    send(
        &mut v,
        Msg::Started(g, Err(mpv::Error::Missing("libmpv.so.2: not found".into()))),
        &mut s,
    );
    assert!(matches!(v.failure, Some(Failure::Missing(_))));
    assert!(!v.starting && !v.playable());
    // Retry makes the engine again
    send(&mut v, Msg::Retry, &mut s);
    assert!(v.starting && v.failure.is_none());
    // an unplayable file: the card; the controls are off; Retry loads it again
    let (mut v, f) = playing("bad.mkv", 10.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Failed {
            path: "/films/bad.mkv".into(),
            message: "unrecognized file format".into(),
        }),
        &mut s,
    );
    assert_eq!(
        v.failure,
        Some(Failure::Unplayable("unrecognized file format".into()))
    );
    send(&mut v, Msg::PlayPause, &mut s);
    send(
        &mut v,
        Msg::Key(Key::Seek {
            forward: true,
            fine: false,
        }),
        &mut s,
    );
    assert!(calls(&f).is_empty(), "play and seek are off");
    send(&mut v, Msg::Retry, &mut s);
    assert_eq!(calls(&f), ["load bad.mkv 0 false"]);
    // a failure never remembers a position
    let _ = v.close(&mut s);
    assert_eq!(s.video.resume_at("/films/bad.mkv"), None);
}

#[test]
fn ac_video_11_esc_order_and_the_sleep_hold_follows_playing() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    assert_eq!(v.awake.is_some(), cfg!(any(windows, target_os = "macos")));
    v.fullscreen = true;
    v.menu = Some(Menu::Audio);
    let _ = v.escape(&mut s);
    assert!(v.menu.is_none() && v.fullscreen && v.shown);
    let _ = v.escape(&mut s);
    assert!(!v.fullscreen && v.shown);
    send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
    assert!(v.awake.is_none(), "paused: the OS may sleep");
    let _ = v.escape(&mut s);
    // AC-FP-9: then the Player collapses into the floating card (it does not stop)
    assert!(
        v.shown && v.mini && !v.covers(),
        "then the Player collapses"
    );
    assert!(!f.take().contains(&"stop".to_string()));
    // × stops it
    send(&mut v, Msg::Close, &mut s);
    assert!(!v.shown);
    assert!(f.take().contains(&"stop".to_string()));
    // a double press on the stage toggles fullscreen
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(!v.fullscreen);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.fullscreen);
}

#[test]
fn ac_video_12_hwdec_applies_at_once() {
    let mut s = Settings::default();
    let (v, f) = playing("a.mkv", 100.0, &mut s);
    v.set_hwdec(false);
    assert_eq!(calls(&f), ["hwdec false"]);
    assert!(options(&s).hwdec, "on by default");
}

/// Breaker 1: a film watched without touching the mouse (the chrome hidden after 2 s) still
/// saves its place: positions keep coming while the Player shows.
#[test]
fn breaker1_hands_off_viewing_saves_the_place() {
    use std::sync::atomic::Ordering;
    let mut s = Settings::default();
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    let t0 = Instant::now();
    v.idle_since(t0);
    send(&mut v, Msg::Beat(t0 + IDLE), &mut s);
    assert!(!v.chrome, "the chrome hid");
    assert!(f.wanted.load(Ordering::Relaxed), "positions still wanted");
    send(&mut v, Msg::Engine(VideoEvent::Position(45.0)), &mut s);
    send(&mut v, Msg::Close, &mut s);
    assert_eq!(s.video.resume_at("/films/film.mkv"), Some(45.0));
    // the window closing saves it too
    let (mut v, _f) = playing("other.mkv", 1000.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(300.0)), &mut s);
    assert!(v.remember(&mut s));
    assert_eq!(s.video.resume_at("/films/other.mkv"), Some(300.0));
}

/// Review: Esc or Enter before the resume card shows (the engine starting, the file
/// loading) must not throw the saved place away; Esc then leaves the Player.
#[test]
fn review_esc_and_enter_before_the_resume_card_shows_keep_the_place() {
    let mut s = Settings::default();
    s.video.remember("/films/film.mkv", Some(600.0));
    let mut v = Video::default();
    let _ = v.open(PathBuf::from("/films/film.mkv"), &mut s);
    assert!(v.resume.is_some() && !v.resume_shown());
    send(&mut v, Msg::Key(Key::Enter), &mut s);
    assert!(v.resume.is_some(), "Enter does nothing yet");
    let _ = v.escape(&mut s);
    assert!(v.mini, "Esc collapses (AC-FP-9)");
    send(&mut v, Msg::Close, &mut s);
    assert!(!v.shown, "× leaves");
    assert_eq!(s.video.resume_at("/films/film.mkv"), Some(600.0));
    // the engine there, the file still loading: the same
    let mut v = Video::default();
    let _ = v.open(PathBuf::from("/films/film.mkv"), &mut s);
    let fake = Arc::new(Fake::default());
    v.engine_ready(fake.clone(), &s);
    fake.take();
    send(&mut v, Msg::Resume, &mut s);
    assert!(v.resume.is_some());
    assert!(calls(&fake).is_empty(), "no seek into a file still loading");
}

/// Review: a seek back after the end is no longer "ended": Space plays on from there and
/// closing saves that place.
#[test]
fn review_a_seek_after_the_end_clears_ended() {
    let mut s = Settings::default();
    let (mut v, f) = playing("film.mkv", 1000.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    send(
        &mut v,
        Msg::Key(Key::Seek {
            forward: false,
            fine: false,
        }),
        &mut s,
    );
    assert!(!v.ended);
    f.take();
    send(&mut v, Msg::Key(Key::PlayPause), &mut s);
    assert_eq!(
        calls(&f),
        ["pause true"],
        "plays on (a toggle), not Replay from 0"
    );
    let (mut v, _f) = playing("film.mkv", 1000.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    send(&mut v, Msg::Seek(500.0), &mut s);
    send(&mut v, Msg::SeekDone(500.0), &mut s);
    let _ = v.close(&mut s);
    assert_eq!(s.video.resume_at("/films/film.mkv"), Some(500.0));
}

/// Breaker 3: a subtitle dropped while the engine starts or the file loads is added once
/// it has loaded, not lost.
#[test]
fn breaker3_a_subtitle_dropped_while_loading_is_added_after_load() {
    let mut s = Settings::default();
    let mut v = Video::default();
    let _ = v.open(PathBuf::from("/films/a.mkv"), &mut s);
    v.add_subtitle(Path::new("/films/early.srt"));
    let fake = Arc::new(Fake::default());
    v.engine_ready(fake.clone(), &s);
    v.add_subtitle(Path::new("/films/later.srt"));
    assert!(!calls(&fake).iter().any(|c| c.starts_with("sub-add")));
    send(
        &mut v,
        Msg::Engine(VideoEvent::Loaded {
            path: "/films/a.mkv".into(),
            duration: Some(10.0),
        }),
        &mut s,
    );
    assert_eq!(calls(&fake), ["sub-add early.srt", "sub-add later.srt"]);
}

/// Breaker 10: an audio-only file shows the error card, never a black stage forever.
#[test]
fn breaker10_an_audio_only_file_shows_the_error_card() {
    let mut s = Settings::default();
    let (mut v, f) = playing("song.mkv", 100.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(vec![track(TrackKind::Audio, 1, true)])),
        &mut s,
    );
    assert_eq!(v.failure, Some(Failure::Unplayable(NO_PICTURE.into())));
    assert!(calls(&f).contains(&"stop".to_string()), "its sound stops");
}

/// Owner 2026-12-23 (was AC-UXF-5): a click on the picture never plays or pauses; two are full
/// screen and back, the playback untouched.
#[test]
fn owner_2026_12_23_a_click_never_pauses_and_a_double_click_is_full_screen() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(!v.chrome && v.away && !v.fullscreen, "one click hides them");
    send(&mut v, Msg::StagePress, &mut s);
    assert!(
        v.fullscreen && v.chrome,
        "two: full screen, the controls as they were"
    );
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.fullscreen, "a third click is a first again");
    send(&mut v, Msg::StagePress, &mut s);
    assert!(!v.fullscreen, "and back");
    // two slow clicks are not a double click
    send(&mut v, Msg::StagePress, &mut s);
    v.last_press = Some(Instant::now() - DOUBLE_CLICK * 2);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(!v.fullscreen);
    // the click that closes a menu closes it only
    v.last_press = None;
    send(&mut v, Msg::Menu(Menu::More), &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.menu.is_none() && v.last_press.is_none());
    assert!(calls(&f).is_empty(), "the film played on all along");
}

/// AC-UXF-5: the wheel is the volume (with an indicator that goes by itself), Shift+wheel
/// seeks.
#[test]
fn ac_uxf_5_the_wheel_is_the_volume_and_shift_seeks() {
    use iced::mouse::ScrollDelta;
    let mut s = Settings::default();
    s.player.volume = 50;
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    v.position = 50.0;
    let up = ScrollDelta::Lines { x: 0.0, y: 1.0 };
    let fx = send(&mut v, Msg::Wheel(up), &mut s);
    assert_eq!(s.player.volume, 55);
    assert!(fx.save && v.volume_note.is_some(), "saved, and shown");
    assert_eq!(calls(&f), ["volume 55"], "no seek");
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -3.0 }),
        &mut s,
    );
    assert_eq!(s.player.volume, 40);
    f.take();
    // it goes by itself, and a beat is wanted until then
    assert!(v.needs_beat());
    let at = v.volume_note.unwrap();
    send(&mut v, Msg::Beat(at + VOLUME_NOTE_FOR), &mut s);
    assert!(v.volume_note.is_none());
    // Shift: seek, volume untouched
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    send(&mut v, Msg::Wheel(up), &mut s);
    assert_eq!(calls(&f), ["seek 55 true"]);
    assert_eq!(s.player.volume, 40);
}

/// AC-UXF-5 (break B4): a hostile wheel delta (NaN, infinity, huge) neither panics nor
/// poisons the position, the volume or the pixel remainder.
#[test]
fn ac_uxf_5_a_hostile_wheel_delta_changes_nothing_dangerous() {
    use iced::mouse::ScrollDelta::{Lines, Pixels};
    let mut s = Settings::default();
    s.player.volume = 50;
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    v.position = 50.0;
    send(
        &mut v,
        Msg::Wheel(Lines {
            x: 0.0,
            y: f32::INFINITY,
        }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(Lines {
            x: 0.0,
            y: f32::NAN,
        }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(Pixels {
            x: 0.0,
            y: f32::NAN,
        }),
        &mut s,
    );
    send(&mut v, Msg::Wheel(Pixels { x: 0.0, y: 1e30 }), &mut s);
    assert!(s.player.volume <= 100);
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(Pixels {
            x: 0.0,
            y: f32::NAN,
        }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(Pixels {
            x: 0.0,
            y: f32::INFINITY,
        }),
        &mut s,
    );
    send(&mut v, Msg::Wheel(Lines { x: 0.0, y: 1e30 }), &mut s);
    assert!(v.position.is_finite() && (0.0..=100.0).contains(&v.position));
    assert!(v.wheel_px.is_finite(), "the remainder stays a number");
}

/// AC-UXF-5 (break B6): clicks on an ended film or over the resume card neither replay nor throw
/// the saved place away.
#[test]
fn ac_uxf_5_clicks_keep_the_ended_state_and_the_resume_card() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(100.0)), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.ended, "one click");
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.ended && v.fullscreen, "two");
    // the resume card
    let mut s = Settings::default();
    s.video.remember("/films/r.mkv", Some(60.0));
    let (mut v, f) = playing("r.mkv", 100.0, &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.resume_shown(), "one click: the card stays");
    send(&mut v, Msg::StagePress, &mut s);
    assert!(v.resume_shown() && v.fullscreen, "two: too");
    assert!(calls(&f).is_empty());
}

/// AC-UXF-5 (break B9): a film with no audio or subtitle track still takes the remembered
/// speed.
#[test]
fn ac_uxf_5_a_silent_film_takes_the_remembered_speed() {
    let mut s = Settings::default();
    s.video.speed = 1.5;
    let (mut v, f) = playing("silent.mkv", 100.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(vec![track(TrackKind::Video, 1, true)])),
        &mut s,
    );
    assert!((v.speed - 1.5).abs() < 1e-9);
    assert!(
        calls(&f).iter().any(|c| c.starts_with("speed")),
        "the engine is told"
    );
}

/// AC-UXF-5: subtitles on / off, the preferred languages and the speed are remembered and
/// applied to the next film.
#[test]
fn ac_uxf_5_the_choices_carry_to_the_next_film() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    let lang = |mut t: Track, l: &str| {
        t.lang = Some(l.into());
        t
    };
    let tracks = |sub: Option<i64>, aud: i64| {
        vec![
            track(TrackKind::Video, 1, true),
            lang(track(TrackKind::Audio, 1, aud == 1), "eng"),
            lang(track(TrackKind::Audio, 2, aud == 2), "ara"),
            lang(track(TrackKind::Subtitle, 1, sub == Some(1)), "eng"),
            lang(track(TrackKind::Subtitle, 2, sub == Some(2)), "ara"),
        ]
    };
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(tracks(None, 1))),
        &mut s,
    );
    f.take();
    let fx = send(&mut v, Msg::Subtitle(Some(2)), &mut s);
    send(&mut v, Msg::Audio(Some(2)), &mut s);
    send(&mut v, Msg::Speed(1.5), &mut s);
    assert!(fx.save);
    assert!(s.video.subtitles);
    assert_eq!(
        (
            s.video.sub_lang.as_str(),
            s.video.audio_lang.as_str(),
            s.video.speed
        ),
        ("ara", "ara", 1.5)
    );
    // the next film: its tracks arrive with the first ones selected; ours are chosen
    let (mut next, g) = playing("b.mkv", 100.0, &mut s);
    send(
        &mut next,
        Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 1))),
        &mut s,
    );
    assert_eq!(calls(&g), ["sid Some(2)", "aid Some(2)", "speed 1.5"]);
    // a second tracks event of the same film does not override a later choice
    send(
        &mut next,
        Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 1))),
        &mut s,
    );
    assert!(calls(&g).is_empty());
    // subtitles off are remembered too
    send(&mut next, Msg::Subtitle(None), &mut s);
    assert!(!s.video.subtitles);
    let (mut third, h) = playing("c.mkv", 100.0, &mut s);
    send(
        &mut third,
        Msg::Engine(VideoEvent::Tracks(tracks(Some(1), 2))),
        &mut s,
    );
    assert_eq!(calls(&h), ["sid None", "speed 1.5"]);
}

/// Review: AC-VIDEO-4 — the wheel over the stage seeks 5 s a notch, Ctrl 1 s; a touchpad's
/// pixels add up to notches.
#[test]
fn review_the_wheel_over_the_stage_seeks() {
    use iced::mouse::ScrollDelta;
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    v.position = 50.0;
    // (AC-UXF-5: the plain wheel is the volume; the seek is Shift+wheel)
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -2.0 }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: 1.0 }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y: 30.0 }),
        &mut s,
    );
    send(
        &mut v,
        Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y: 30.0 }),
        &mut s,
    );
    assert_eq!(
        calls(&f),
        [
            "seek 55 true",
            "seek 45 true",
            "seek 46 true",
            "seek 47 true"
        ]
    );
    // the global listener sends the wheel only when no widget took it
    let wheel = iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
        delta: ScrollDelta::Lines { x: 0.0, y: 1.0 },
    });
    let id = window::Id::unique();
    assert!(on_event(wheel.clone(), iced::event::Status::Ignored, id).is_some());
    assert!(on_event(wheel, iced::event::Status::Captured, id).is_none());
}

/// Review nit: two non-UTF-8 names never share a resume entry.
#[cfg(unix)]
#[test]
fn review_resume_keys_are_lossless() {
    use std::os::unix::ffi::OsStrExt;
    let a = key(Path::new(std::ffi::OsStr::from_bytes(b"/f/\xff.mkv")));
    let b = key(Path::new(std::ffi::OsStr::from_bytes(b"/f/\xfe.mkv")));
    assert_ne!(a, b);
    assert!(a.starts_with("raw:"));
    assert_eq!(key(Path::new("/f/فيلم.mkv")), "/f/فيلم.mkv");
}

/// Review: AC-VIDEO-11 — the sleep hold goes with the end, an error and the close.
#[test]
fn review_the_sleep_hold_is_released_on_end_error_and_close() {
    let held = cfg!(any(windows, target_os = "macos"));
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    assert_eq!(v.awake.is_some(), held);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.awake.is_none(), "end");
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    send(
        &mut v,
        Msg::Engine(VideoEvent::Failed {
            path: "/films/a.mkv".into(),
            message: "x".into(),
        }),
        &mut s,
    );
    assert!(v.awake.is_none(), "error");
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    let _ = v.close(&mut s);
    assert!(v.awake.is_none(), "close");
    // a refused hold (Linux) is not asked again on every message
    let (v, _f) = playing("a.mkv", 100.0, &mut s);
    assert_eq!(v.awake_refused, !held);
}

/// Breaker 5: on the CPU renderer the newest frame becomes an image (rows without their
/// padding, opaque), at most one per `CPU_FRAME_EVERY`; a skipped one is drawn on pause.
#[test]
fn breaker5_frames_become_images_on_the_cpu_renderer() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    let mut back = lucidra_player::Frame::default();
    back.reserve(2, 2);
    back.data.fill(7);
    f.frames.loaded();
    f.frames.publish(&mut back);
    v.cpu_frame(false);
    let Some(Handle::Rgba {
        width,
        height,
        pixels,
        ..
    }) = v.cpu_frame.as_ref().cloned()
    else {
        panic!("an image");
    };
    assert_eq!((width, height), (2, 2));
    assert_eq!(&pixels[..8], &[7, 7, 7, 255, 7, 7, 7, 255]);
    // a frame right after: taken (the next wake-up needs it), drawn later
    back.reserve(2, 2);
    back.data.fill(9);
    f.frames.publish(&mut back);
    v.cpu_frame(false);
    assert!(v.cpu_stale);
    send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
    let Some(Handle::Rgba { pixels, .. }) = v.cpu_frame.as_ref().cloned() else {
        panic!()
    };
    assert_eq!(pixels[0], 9, "the skipped frame shows once paused");
    // re-review 7: the next image reuses those bytes (nothing else holds them)
    let before = pixels.as_ptr();
    drop(pixels);
    back.reserve(2, 2);
    back.data.fill(5);
    f.frames.publish(&mut back);
    v.cpu_frame(true);
    let Some(Handle::Rgba { pixels, .. }) = v.cpu_frame.as_ref() else {
        panic!()
    };
    assert_eq!(pixels[0], 5);
    assert_eq!(pixels.as_ptr(), before, "no allocation per frame");
}

/// AC-ROT-1: the subtitle lift reads the picture's shape as shown: a film flagged as rotated has
/// its sides swapped (a portrait film has side bars, no letterbox bars).
#[test]
fn ac_rot_1_the_subtitle_lift_uses_the_turned_shape() {
    let mut v = Video {
        viewport: iced::Size::new(1280.0, 1000.0),
        ..Video::default()
    };
    let frames = lucidra_player::Frames::new();
    frames.set_video(1920, 1080);
    v.frames = Some(frames.clone());
    let upright = v.sub_lift();
    frames.set_rotate(90);
    assert_ne!(
        v.sub_lift(),
        upright,
        "portrait is taller than the stage: no bar to lift over"
    );
}

/// AC-VIDEO-9 (player review 1): while the resume card shows, play in any form is Resume; only
/// Start over plays from 0, so the saved place is not lost.
#[test]
fn ac_video_9_play_on_the_resume_card_resumes() {
    for msg in [Msg::Key(Key::PlayPause), Msg::PlayPause] {
        let mut s = Settings::default();
        s.video.remember("/films/r.mkv", Some(60.0));
        let (mut v, f) = playing("r.mkv", 100.0, &mut s);
        assert!(v.resume_shown());
        send(&mut v, msg.clone(), &mut s);
        assert_eq!(calls(&f), ["seek 60 true", "pause false"], "{msg:?}");
        assert!(v.resume.is_none() && v.position == 60.0, "{msg:?}");
        // left at once: the place is still there
        let _ = v.close(&mut s);
        assert_eq!(s.video.resume_at("/films/r.mkv"), Some(60.0), "{msg:?}");
    }
}

/// AC-VIDEO-4 (player review 4): a key seek and an A-B point count from where the film is now,
/// not from the last whole-second report; paused, the report is exact.
#[test]
fn ac_video_4_keys_count_from_the_estimated_position() {
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    let shift_on = Msg::Key(Key::Seek {
        forward: true,
        fine: true,
    });
    let target = |f: &Fake| -> f64 {
        let c = calls(f);
        let seek = c.iter().find(|c| c.starts_with("seek ")).unwrap();
        seek.split(' ').nth(1).unwrap().parse().unwrap()
    };
    let wait = || std::thread::sleep(Duration::from_millis(400));
    send(&mut v, Msg::Engine(VideoEvent::Position(50.0)), &mut s);
    wait();
    send(&mut v, shift_on.clone(), &mut s);
    let t = target(&f);
    assert!((51.4..52.2).contains(&t), "{t}");
    // twice the speed, twice the distance
    v.speed = 2.0;
    send(&mut v, Msg::Engine(VideoEvent::Position(20.0)), &mut s);
    wait();
    send(&mut v, Msg::AbLoop(abloop::Action::CycleAb), &mut s);
    let a = v.abloop.a.unwrap();
    assert!((20.8..22.1).contains(&a), "{a}");
    // never more than one report's worth (a stalled or buffering film), never past the end
    v.speed = 1.0;
    send(&mut v, Msg::Engine(VideoEvent::Position(30.0)), &mut s);
    std::thread::sleep(Duration::from_millis(1500));
    f.take();
    send(&mut v, shift_on.clone(), &mut s);
    let t = target(&f);
    assert!((31.9..=32.0).contains(&t), "{t}");
    // paused: exactly the report; unpausing does not count the pause
    send(&mut v, Msg::Engine(VideoEvent::Paused(true)), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(40.0)), &mut s);
    wait();
    f.take();
    send(&mut v, shift_on.clone(), &mut s);
    assert_eq!(target(&f), 41.0);
    send(&mut v, Msg::Engine(VideoEvent::Position(40.0)), &mut s);
    wait();
    send(&mut v, Msg::Engine(VideoEvent::Paused(false)), &mut s);
    f.take();
    send(&mut v, shift_on, &mut s);
    assert_eq!(target(&f), 41.0);
}

/// AC-VIDEO-5 (player review 5): the volume and mute keys show the volume indicator.
#[test]
fn ac_video_5_volume_keys_show_the_indicator() {
    for key in [Key::VolumeUp, Key::VolumeDown, Key::Mute] {
        let mut s = Settings::default();
        let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
        send(&mut v, Msg::Key(key), &mut s);
        assert!(v.volume_note.is_some(), "{key:?}");
    }
}

/// Owner 2026-12-23 (as VLC): a click or H hides the controls and the pointer at once; the mouse
/// moved, a click or H brings them back. (The Viewer: the same rule, `crate::hide`.)
#[test]
fn owner_2026_12_23_a_click_hides_and_a_move_shows() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    for hide in [Msg::StagePress, Msg::Key(Key::Hide), Msg::Hide] {
        send(&mut v, Msg::Moved(Point::new(600.0, 300.0)), &mut s);
        v.last_press = None;
        send(&mut v, hide.clone(), &mut s);
        assert!(!v.chrome && !v.needs_beat(), "{hide:?}: away, no clock");
        send(&mut v, Msg::Moved(Point::new(610.0, 306.0)), &mut s);
        assert!(!v.chrome, "{hide:?}: a shaking hand is no move");
        send(&mut v, Msg::Moved(Point::new(660.0, 330.0)), &mut s);
        assert!(v.chrome && !v.away, "{hide:?}: a move shows them");
    }
    // a click while hidden, and H, bring them back
    for back in [Msg::StagePress, Msg::Key(Key::Hide)] {
        send(&mut v, Msg::Hide, &mut s);
        v.last_press = None;
        send(&mut v, back, &mut s);
        assert!(v.chrome && !v.away);
    }
}

/// Owner's approved design, 2026-12-23: a key says what it did, with the controls away too.
#[test]
fn design_a_a_key_answers_in_a_few_words() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 7200.0, &mut s);
    v.position = 100.0;
    v.position_at = None;
    v.tracks = vec![track(TrackKind::Subtitle, 1, false)];
    v.labels = vec!["English".into()];
    let seek = |forward, fine| Key::Seek { forward, fine };
    for (key, says) in [
        (seek(true, false), "\u{2066}+5 s · 0:01:45\u{2069}"),
        (seek(false, true), "\u{2066}\u{2212}1 s · 0:01:44\u{2069}"),
        (
            Key::Jump { forward: true },
            "\u{2066}+10 s · 0:01:54\u{2069}",
        ),
        (Key::Faster, "1.25×"),
        (Key::NextSubtitle, "Subtitles: English"),
        (Key::LoopFile, "Loop this video: On"),
    ] {
        send(&mut v, Msg::Key(key), &mut s);
        assert_eq!(v.said.as_deref(), Some(says), "{key:?}");
        assert!(v.volume_note.is_some());
    }
    // the volume takes the place back, and the line goes by itself
    send(&mut v, Msg::Key(Key::VolumeUp), &mut s);
    assert!(v.said.is_none() && v.volume_note.is_some());
    send(&mut v, Msg::Key(Key::Faster), &mut s);
    send(
        &mut v,
        Msg::Beat(Instant::now() + VOLUME_NOTE_FOR * 2),
        &mut s,
    );
    assert!(v.said.is_none() && v.volume_note.is_none());
}

/// The loading sign: not for a normal open or seek, yes for a slow one and for a film that stops
/// getting its data; never at rest (no beat then).
#[test]
fn design_a_the_loading_sign_waits_half_a_second() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    let now = Instant::now();
    assert!(!v.loading(now + WAIT_SHOWN * 4), "loaded: no wait");
    send(&mut v, Msg::Engine(VideoEvent::Waiting(true)), &mut s);
    assert!(!v.loading(Instant::now()) && v.needs_beat());
    assert!(v.loading(Instant::now() + WAIT_SHOWN));
    send(&mut v, Msg::Engine(VideoEvent::Waiting(false)), &mut s);
    assert!(!v.loading(Instant::now() + WAIT_SHOWN));
    // the same place a second later, playing: stalled; it moves on: not
    send(&mut v, Msg::Engine(VideoEvent::Position(5.0)), &mut s);
    v.position_at = Some(Instant::now() - Duration::from_secs(1));
    send(&mut v, Msg::Engine(VideoEvent::Position(5.0)), &mut s);
    assert!(v.loading(Instant::now() + WAIT_SHOWN), "stalled");
    send(&mut v, Msg::Engine(VideoEvent::Position(6.0)), &mut s);
    assert!(!v.loading(Instant::now() + WAIT_SHOWN));
    // a new film: waiting until it is loaded
    let _ = v.open(PathBuf::from("/films/slow.mkv"), &mut s);
    assert!(v.loading(Instant::now() + WAIT_SHOWN));
}

/// Subtitle timing goes in 0.1 s steps and is the film's; the size is every film's.
#[test]
fn design_a_subtitle_timing_and_size() {
    use lucidra_core::settings_v02::SubSize;
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    let _ = calls(&f);
    for _ in 0..3 {
        send(&mut v, Msg::SubDelay(true), &mut s);
    }
    send(&mut v, Msg::SubDelay(false), &mut s);
    assert_eq!(v.sub_delay, 0.2);
    send(&mut v, Msg::SubSize(SubSize::Large), &mut s);
    assert_eq!(
        calls(&f),
        [
            "sub-delay 0.1",
            "sub-delay 0.2",
            "sub-delay 0.3",
            "sub-delay 0.2",
            "sub-scale 1.35"
        ]
    );
    assert_eq!(s.video.sub_size, SubSize::Large);
    // the next film: its own timing (none), the same size (the engine has it already)
    let _ = v.open(PathBuf::from("/films/b.mkv"), &mut s);
    let c = calls(&f);
    assert!(c.contains(&"sub-delay 0".to_string()), "{c:?}");
    assert!(!c.iter().any(|x| x.starts_with("sub-scale")), "{c:?}");
}

/// The preview names the chapter under the pointer.
#[test]
fn design_a_chapters_reach_the_seek_bar() {
    let mut s = Settings::default();
    let (mut v, _f) = playing("a.mkv", 100.0, &mut s);
    let list = vec![
        (0.0, Some("One".into())),
        (40.0, None),
        (60.0, Some("Three".into())),
    ];
    send(&mut v, Msg::Engine(VideoEvent::Chapters(list)), &mut s);
    assert_eq!(v.chapter_at(10.0), Some("One"));
    assert_eq!(v.chapter_at(50.0), None);
    assert_eq!(v.chapter_at(99.0), Some("Three"));
}

/// Owner 2026-12-23 (familiar keys): C turns the subtitles on (the preferred track) and off, 0–9
/// go to that many tenths, Ctrl+arrows to the chapters (a minute without any), I to the small
/// player.
#[test]
fn owner_2026_12_23_familiar_keys_act() {
    let mut s = Settings::default();
    s.video.sub_lang = "ara".into();
    let (mut v, f) = playing("a.mkv", 1000.0, &mut s);
    let sub = |id, lang: &str, on| Track {
        lang: Some(lang.into()),
        ..track(TrackKind::Subtitle, id, on)
    };
    v.tracks = vec![sub(1, "eng", false), sub(2, "ara", false)];
    v.labels = vec!["English".into(), "العربية".into()];
    let _ = calls(&f);
    send(&mut v, Msg::Key(Key::Captions), &mut s);
    assert_eq!(calls(&f), ["sid Some(2)"]);
    assert_eq!(v.said.as_deref(), Some("Subtitles: العربية"));
    v.tracks[1].selected = true;
    send(&mut v, Msg::Key(Key::Captions), &mut s);
    assert_eq!(calls(&f), ["sid None"]);
    assert_eq!(v.said.as_deref(), Some("Subtitles: Off"));
    // tenths
    send(&mut v, Msg::Key(Key::Tenth(3)), &mut s);
    assert_eq!(v.position, 300.0);
    // no chapters: a minute
    v.paused = true;
    send(&mut v, Msg::Key(Key::Chapter { forward: true }), &mut s);
    assert_eq!(v.position, 360.0);
    // chapters: on, this one's start, then the one before
    v.chapters = vec![(0.0, None), (200.0, Some("Two".into())), (500.0, None)];
    let go = |v: &mut Video, forward, s: &mut Settings| {
        send(v, Msg::Key(Key::Chapter { forward }), s);
        v.position
    };
    assert_eq!(go(&mut v, true, &mut s), 500.0);
    assert_eq!(go(&mut v, true, &mut s), 500.0, "the last one");
    assert_eq!(go(&mut v, false, &mut s), 200.0);
    assert!(v.said.as_deref().is_some_and(|w| w.starts_with("Two")));
    v.position = 240.0;
    assert_eq!(go(&mut v, false, &mut s), 200.0, "its own start first");
    send(&mut v, Msg::Key(Key::Mini), &mut s);
    assert!(v.mini);
}
