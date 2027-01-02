// SPDX-License-Identifier: GPL-3.0-or-later
//! Golden snapshots of the video Player (docs/specs/video-player.md, AC-VIDEO-13): the window's
//! real `view` with the design's mock frame as a still in the surface's place (the CPU renderer
//! cannot run the surface's shader), drawn headlessly at the design renders' sizes
//! (`design/screens/player-*`, same mock frame, title, times and tracks), in Daylight and
//! Sapphire, English (LTR) and Arabic (RTL). Maximised, as the design renders (no window rim).
//! Compared on Linux only; `LUCIDRA_UPDATE_GOLDEN=1` writes them anew. Files:
//! `tests/fixtures/player-<name>-<theme>-<dir>@1x.png`.
use std::path::PathBuf;
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Modal, State};
use lucidra_app::video::{Failure, Menu, Resume};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, handle};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_player::{Track, TrackKind};

mod common;

/// The design's sizes (crates/lucidra-design/src/lib.rs).
const REVIEW: Size = Size::new(1280.0, 800.0);
const WIDE: Size = Size::new(1920.0, 1080.0);
const MIN: Size = Size::new(720.0, 480.0);

/// V2 (crates/lucidra-design/src/mock.rs): 1:48:02 long, at 0:12:41.
const DURATION: f64 = 6482.0;
const POSITION: f64 = 761.0;
const RESUME_AT: f64 = 2467.0;

fn state(theme: ThemeId, dir: Direction, size: Size) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    settings.appearance.language = match dir {
        Direction::Ltr => "en".into(),
        Direction::Rtl => "ar".into(),
    };
    settings.window.maximized = true;
    settings.player.volume = 72;
    let mut s = State::new(settings);
    s.window_size = size;
    let v = &mut s.video;
    v.shown = true;
    v.viewport = size;
    // V1, the film frame: the design's mock photo at 16:9, 2× (crates/lucidra-design, `film`)
    let h = (size.width / (16.0 / 9.0)).min(size.height);
    v.still = Some(handle(
        Scene::Beach,
        (h * 16.0 / 9.0 * 2.0).round() as u32,
        (h * 2.0).round() as u32,
        11,
    ));
    v.path = Some(PathBuf::from(match dir {
        Direction::Ltr => "/films/Episode 3 · The Pass.mkv",
        Direction::Rtl => "/films/الحلقة 3 · الممر.mkv",
    }));
    v.loaded = true;
    v.paused = false;
    v.duration = Some(DURATION);
    v.position = POSITION;
    v.over.clear();
    v.tracks = tracks(dir);
    v.relabel();
    s
}

/// V4: the tracks (subtitles in the design's labels; the first one on).
fn tracks(dir: Direction) -> Vec<Track> {
    let t = |kind, id, title: &str, selected| Track {
        kind,
        id,
        title: Some(title.into()),
        lang: None,
        codec: None,
        channels: None,
        external: false,
        file: None,
        selected,
    };
    let rtl = dir == Direction::Rtl;
    let pick = |en: &'static str, ar: &'static str| if rtl { ar } else { en };
    vec![
        t(TrackKind::Video, 1, "video", true),
        t(
            TrackKind::Audio,
            1,
            pick("English 5.1", "الإنجليزية 5.1"),
            true,
        ),
        t(
            TrackKind::Audio,
            2,
            pick("Commentary 2.0", "تعليق المخرج 2.0"),
            false,
        ),
        t(
            TrackKind::Subtitle,
            1,
            pick("English (SDH)", "الإنجليزية (للصم وضعاف السمع)"),
            true,
        ),
        t(TrackKind::Subtitle, 2, "العربية", false),
        t(TrackKind::Subtitle, 3, "Français", false),
    ]
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

fn subtitles_menu(s: &mut State) {
    s.video.over.set(0, true);
    s.video.menu = Some(Menu::Subtitles);
}

fn speed_menu(s: &mut State) {
    s.video.over.set(0, true);
    s.video.menu = Some(Menu::More);
}

/// The 8 s resume countdown with 3 s gone (the design's moment).
fn resume(s: &mut State) {
    s.video.resume = Some(Resume {
        at: RESUME_AT,
        since: Instant::now().checked_sub(Duration::from_secs(3)),
    });
    s.video.paused = true;
    s.video.position = 0.0;
}

fn error(s: &mut State) {
    s.video.still = None;
    s.video.loaded = false;
    s.video.position = 0.0;
    s.video.path = Some(PathBuf::from("/films/camera_raw_prores_4444xq.mov"));
    s.video.failure = Some(Failure::Unplayable(
        "codec prores_ks (apcn) unsupported".into(),
    ));
    s.video.tracks.clear();
    s.video.relabel();
}

/// Draws `prepare`d states in every (theme, direction) at `size` and compares them.
fn check(name: &str, size: Size, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    let update = std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some();
    let mut failed = Vec::new();
    for (theme, dir) in [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
    ] {
        let mut s = state(theme, dir, size);
        prepare(&mut s, dir);
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), size, 1.0, theme, dir);
        let path = file(&format!("player-{name}-{}-{}@1x", theme.id(), dir.id()));
        if update {
            testing::write_png(&path, w, h, &px).unwrap();
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            failed.push(format!("{}: no golden", path.display()));
            continue;
        };
        let (gw, gh, golden) = testing::decode_png(&bytes).unwrap();
        if (gw, gh) != (w, h) {
            failed.push(format!("{}: {w}x{h}, golden {gw}x{gh}", path.display()));
            continue;
        }
        let off = (px.chunks(4).zip(golden.chunks(4)))
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        if off * 1000 > (w * h) as usize {
            if let Some(out) = std::env::var_os("LUCIDRA_GOLDEN_OUT") {
                let p = PathBuf::from(out).join(path.file_name().unwrap());
                let _ = testing::write_png(&p, w, h, &px);
            }
            failed.push(format!("{}: {off} pixels differ", path.display()));
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// AC-OLED-7 (review B1): the Player in the OLED mode: pure black chrome, white accent, no navy and
/// no sky blue (the Player's chrome theme is the app's, `State::chrome_theme`). Zero channel slack.
/// Files `player-<name>-oled-<dir>@1x.png`.
fn check_oled(name: &str, prepare: impl Fn(&mut State, Direction)) {
    check_oled_at(name, REVIEW, prepare);
}

/// [`check_oled`] at `size`.
fn check_oled_at(name: &str, size: Size, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    for dir in Direction::ALL {
        let mut s = state(ThemeId::Sapphire, dir, size);
        s.settings.appearance.mode = ThemeMode::Oled;
        prepare(&mut s, dir);
        lucidra_kit::media::set_chrome(s.chrome_theme());
        let (w, h, px) = testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            size,
            1.0,
            &lucidra_kit::themes::OLED,
            dir,
        );
        lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
        let path = file(&format!("player-{name}-oled-{}@1x", dir.id()));
        let name = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "player", &name, w, h, &px, 0) {
            panic!("{e}");
        }
    }
}

#[test]
fn ac_oled_7_the_player() {
    check_oled("controls", |_, _| {});
    check_oled("shortcuts", |s, _| s.modal = Modal::Shortcuts);
    check_oled("subtitles-menu", |s, _| subtitles_menu(s));
    check_oled("speed-menu", |s, _| speed_menu(s));
    check_oled("resume", |s, _| resume(s));
    check_oled("error", |s, _| error(s));
}

/// Review B1: the Player's chrome theme follows the mode: OLED in OLED, else the dark pick (also
/// under a light window), so no mode shows the Player in a stale Sapphire.
#[test]
fn ac_oled_4_the_player_chrome_theme_follows_the_mode() {
    let mut s = State::new(Settings::default());
    s.settings.appearance.mode = ThemeMode::Oled;
    assert_eq!(s.chrome_theme().id, "oled");
    s.settings.appearance.mode = ThemeMode::Light;
    s.settings.appearance.dark_theme = "emerald".into();
    assert_eq!(
        s.chrome_theme().id,
        "emerald",
        "a light window keeps the dark pick"
    );
    s.settings.appearance.mode = ThemeMode::Dark;
    assert_eq!(s.chrome_theme().id, "emerald");
    s.settings.appearance.dark_theme = "nope".into();
    assert_eq!(s.chrome_theme().id, "sapphire");
}

#[test]
fn ac_video_13_controls() {
    check("controls", REVIEW, |_, _| {});
}

#[test]
fn ac_video_13_controls_wide() {
    check("controls-wide", WIDE, |_, _| {});
}

#[test]
fn ac_video_13_narrow() {
    check("narrow", MIN, |s, _| s.video.over.set(0, true));
}

#[test]
fn ac_video_3_hidden() {
    check("hidden", REVIEW, |s, _| s.video.chrome = false);
}

#[test]
fn ac_video_4_scrub_hover() {
    check("scrub-hover", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.hover = Some(RESUME_AT as f32);
    });
}

/// AC-SP-6: the hovered scrubber with a seek-preview picture (the made slot's frame, as the
/// card shows it), Daylight and Sapphire, LTR and RTL; the scrubber is never mirrored.
fn seek_thumb(s: &mut State) {
    s.video.over.set(0, true);
    s.video.hover = Some(RESUME_AT as f32);
    let slot = lucidra_library::seek::slot_at(RESUME_AT, DURATION);
    s.video
        .seek
        .keep(slot, handle(Scene::Beach, 160, 90, 31), 16.0 / 9.0);
}

#[test]
fn ac_sp_6_scrub_hover_with_a_seek_thumb() {
    check("scrub-seek-thumb", REVIEW, |s, _| seek_thumb(s));
}

/// AC-SP-6, OLED (zero slack).
#[test]
fn ac_sp_6_scrub_hover_with_a_seek_thumb_oled() {
    check_oled("scrub-seek-thumb", |s, _| seek_thumb(s));
}

/// AC-SP-3: nothing made for the hovered slot, a neighbour's picture stands in; none made at all,
/// the card is the timecode alone (the existing `scrub-hover` golden).
#[test]
fn ac_sp_3_the_nearest_made_picture_stands_in() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr, REVIEW);
    s.video.duration = Some(DURATION);
    let near = lucidra_library::seek::slot_at(RESUME_AT, DURATION);
    assert!(s.video.seek_thumb(RESUME_AT as f32).is_none());
    s.video
        .seek
        .keep(near + 2, handle(Scene::Beach, 160, 90, 1), 16.0 / 9.0);
    assert!(s.video.seek_thumb(RESUME_AT as f32).is_some());
}

#[test]
fn ac_video_7_subtitles_menu() {
    check("subtitles-menu", REVIEW, |s, _| subtitles_menu(s));
}

/// Breaker 6: forty subtitle tracks at the minimum window size: the menu stops under the top
/// bar and scrolls (its first rows show; nothing runs off the window).
#[test]
fn breaker6_a_long_subtitle_menu_scrolls() {
    check("subtitles-long", MIN, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Subtitles);
        s.video.tracks.retain(|t| t.kind != TrackKind::Subtitle);
        for id in 1..=40 {
            s.video.tracks.push(Track {
                kind: TrackKind::Subtitle,
                id,
                title: Some(format!("Track {id}")),
                lang: None,
                codec: None,
                channels: None,
                external: false,
                file: None,
                selected: id == 1,
            });
        }
        s.video.relabel();
    });
}

#[test]
fn ac_video_7_audio_menu() {
    check("audio-menu", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Audio);
    });
}

/// AC-PF-11: the pages behind the menus' rows (`design/canvas/player-v04`).
#[test]
fn ac_pf_11_the_pages_of_the_picture_and_the_sound() {
    use lucidra_app::video::{Knob, Msg, Tune};
    let tune = |s: &mut State, t: Tune| {
        let _ = s.update(Message::Video(Msg::Tune(t)));
    };
    check("page-picture", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Picture);
        tune(s, Tune::Knob(Knob::Brightness, 30));
        tune(s, Tune::Knob(Knob::Contrast, -40));
        tune(s, Tune::Knob(Knob::Colour, 80));
    });
    check("page-equaliser", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Equaliser);
        tune(s, Tune::Preset(lucidra_core::film::Preset::Night));
    });
    check("page-output", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Output);
        s.video.outputs = ["Speakers (Realtek Audio)", "Headphones (USB)"]
            .map(|w| (w.to_string(), w.to_string()))
            .to_vec();
    });
}

#[test]
fn ac_pf_11_the_pages_of_the_subtitles() {
    check("page-second", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Second);
    });
    check("page-sub-style", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::SubStyle);
        s.settings.video.sub_style.colour = lucidra_core::film::SubColour::Yellow;
        s.settings.video.sub_style.boxed = true;
    });
}

/// AC-PF-17, 18, 20: a time typed in the clock with the place it names, the window kept on top, the speakers.
#[test]
fn ac_pf_17_the_clock_as_a_field() {
    use lucidra_app::video::{GoTo, Msg};
    check("go-to", REVIEW, |s, _| {
        s.video.over.set(0, true);
        let _ = s.update(Message::Video(Msg::GoTo(GoTo::Open)));
        let _ = s.update(Message::Video(Msg::GoTo(GoTo::Typed("1:02:00".into()))));
    });
    check("on-top", REVIEW, |s, _| {
        s.video.over.set(0, true);
        let _ = s.update(Message::Video(Msg::OnTop));
        s.video.said = None;
    });
    check("page-speakers", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Speakers);
    });
}

/// AC-CV-1, 2, 4 to 8: the cutting bar, "Save a copy" on each of its pages, the chip and the note.
#[test]
fn ac_cv_the_cutting_bar_and_its_page() {
    use lucidra_app::video::cut::{Cut, End, Tab};
    let cutting = |s: &mut State, page: Option<(Tab, usize)>| {
        s.video.over.set(0, true);
        let frames = std::sync::Arc::new(lucidra_player::video::Frames::default());
        frames.set_video(3840, 2160);
        frames.set_range("pq");
        s.video.frames = Some(frames);
        s.video.test_cut(2467.0, 2551.0, page, 12_000_000_000);
        for (i, at) in s.video.strip().into_iter().enumerate() {
            let slot = lucidra_library::seek::slot_at(f64::from(at), DURATION);
            let scene = [Scene::Beach, Scene::Mountains][i % 2];
            (s.video.seek).keep(slot, handle(scene, 160, 90, 31), 16.0 / 9.0);
        }
    };
    check_all("cut", REVIEW, move |s, _| cutting(s, None));
    check("cut-whole", REVIEW, move |s, _| {
        cutting(s, None);
        let _ = s.update(Message::Video(VMsg::Cut(Cut::Whole(true))));
    });
    check("cut-typing", REVIEW, move |s, _| {
        cutting(s, None);
        let _ = s.update(Message::Video(VMsg::Cut(Cut::Type(End::Stop))));
    });
    check("cut-narrow", Size::new(700.0, 520.0), move |s, _| {
        cutting(s, None)
    });
    check_all("cut-save", REVIEW, move |s, _| {
        cutting(s, Some((Tab::Video, 0)));
    });
    check("cut-save-smaller", REVIEW, move |s, _| {
        cutting(s, Some((Tab::Video, 1)));
        s.video.test_saving(42);
    });
    check("cut-save-sound", REVIEW, move |s, _| {
        cutting(s, Some((Tab::Sound, 0)));
    });
    check("cut-save-gif", REVIEW, move |s, _| {
        cutting(s, Some((Tab::Gif, 0)));
    });
    check_all("saving", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.test_saving(42);
    });
}

/// A live link 41 minutes in, recorded since 12 min 40 s ago when `recording`.
fn live(s: &mut State, recording: bool) {
    s.video.over.set(0, true);
    s.video.path = Some("https://example.com/live/Coast camera.ts".into());
    (s.video.position, s.video.duration) = (2467.0, Some(2470.0));
    (s.video.chapters, s.video.list) = (Vec::new(), Default::default());
    s.video
        .test_live(recording.then_some((2470.0 - 760.0, 310 << 20)));
}

/// AC-RL-1, AC-RL-2, AC-RL-3, AC-RL-4, AC-RL-8: the button, what it says while it records, the pill without the
/// controls, the two notes, the full-width bar and a small window.
#[test]
fn ac_rl_8_recording_a_live_link() {
    let narrow = Size::new(700.0, 520.0);
    check("live", REVIEW, |s, _| live(s, false));
    check_all("recording", REVIEW, |s, _| live(s, true));
    check("recording-wide", REVIEW, |s, _| {
        s.settings.player.bar = lucidra_core::settings_v02::BarStyle::Wide;
        live(s, true);
    });
    check("recording-hidden", REVIEW, |s, _| {
        live(s, true);
        s.video.chrome = false;
    });
    check("recording-narrow", narrow, |s, _| live(s, true));
    check("recording-menu", narrow, |s, _| {
        live(s, false);
        s.video.menu = Some(Menu::More);
    });
    for (name, cut) in [("recording-saved", false), ("recording-cut", true)] {
        check(name, REVIEW, move |s, _| {
            live(s, false);
            let still = s.video.still.clone().unwrap();
            s.video.test_recorded(2460, cut, still);
        });
    }
}

/// The disc "The Coast Road" in place of the film, with its menu when `menu`.
fn disc(s: &mut State, kind: lucidra_player::disc::Kind, menu: bool) {
    use lucidra_player::disc::{Disc, Pick, Title};
    use lucidra_player::video::VideoEvent;
    let title = |number, secs| Title { number, secs };
    let disc = Disc {
        kind,
        name: "The Coast Road".into(),
        titles: vec![title(1, 6482.0), title(2, 760.0), title(3, 130.0)],
        locked: true,
        root: "/media/amer/COAST_ROAD".into(),
    };
    let pick = Pick::Film;
    let _ = s.update(Message::Video(VMsg::Engine(VideoEvent::Disc {
        disc,
        pick,
        menu,
    })));
    s.video.over.set(0, true);
}

/// AC-DI-8, AC-DI-9, AC-DI-13: the button and the name, the row in the menu, the titles, and a locked disc.
#[test]
fn ac_di_8_a_disc_in_the_player() {
    use lucidra_app::video::Failure;
    use lucidra_player::disc::Kind;
    check_all("disc", REVIEW, |s, _| disc(s, Kind::Dvd, true));
    check("disc-menu", REVIEW, |s, _| {
        disc(s, Kind::Dvd, true);
        s.video.menu = Some(Menu::More);
    });
    check("disc-titles", REVIEW, |s, _| {
        disc(s, Kind::Dvd, true);
        s.video.menu = Some(Menu::Disc);
    });
    check("disc-narrow", Size::new(700.0, 520.0), |s, _| {
        disc(s, Kind::BluRay, false);
        s.video.menu = Some(Menu::Disc);
    });
    // (a DVD's card says something else on a Mac, AC-DI-13 in video/disc_tests.rs)
    check("disc-locked", REVIEW, |s, _| {
        disc(s, Kind::BluRay, false);
        s.video.failure = Some(Failure::Locked(Kind::BluRay, "aacs: no key".into()));
    });
}

/// AC-BM-4 to AC-BM-7: the page with its moments, one being named, none yet, the two notes, and the flags with the
/// preview's name.
#[test]
fn ac_bm_5_the_bookmarks_page_and_its_notes() {
    use lucidra_app::video::{Marks, Msg, Noted};
    use lucidra_core::bookmarks::Mark;
    let mark = |at: f64, name: &str| Mark {
        at,
        name: name.to_owned(),
    };
    let some = move |s: &mut State| {
        s.video.over.set(0, true);
        s.video.test_marks(vec![
            mark(754.0, "The harbour at dawn"),
            mark(2467.0, ""),
            mark(
                4105.0,
                "A name so long that it has to be cut before the end of its row",
            ),
        ]);
        for (i, at) in [754.0, 4105.0].into_iter().enumerate() {
            let slot = lucidra_library::seek::slot_at(at, DURATION);
            let scene = [Scene::Beach, Scene::Mountains][i];
            (s.video.seek).keep(slot, handle(scene, 160, 90, 31), 16.0 / 9.0);
        }
    };
    check("page-marks", REVIEW, move |s, _| {
        some(s);
        s.video.menu = Some(Menu::Marks);
        s.video.marks.over = Some(754.0);
    });
    check("page-marks-name", REVIEW, move |s, _| {
        some(s);
        let _ = s.update(Message::Video(Msg::Marks(Marks::Name(2467.0))));
        let typed = "The storm".to_owned();
        let _ = s.update(Message::Video(Msg::Marks(Marks::Typed(typed))));
    });
    check("page-marks-none", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Marks);
    });
    check("mark-added", REVIEW, move |s, _| {
        some(s);
        s.video.marks.note = Some((Noted::Added(2467.0), Instant::now()));
    });
    check("mark-removed", REVIEW, move |s, _| {
        some(s);
        let gone = mark(2467.0, "");
        s.video.marks.note = Some((Noted::Removed(gone), Instant::now()));
    });
    check("mark-hovered", REVIEW, move |s, _| {
        some(s);
        s.video.hover = Some(754.0);
    });
}

/// AC-PF-7, AC-PF-8, AC-PF-9: louder than the film, a picture saved, a link asked for.
#[test]
fn ac_pf_11_the_notes_and_the_link() {
    check("volume-boost", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.settings.player.volume = 130;
        s.video.volume_note = Some(Instant::now());
    });
    check("picture-saved", REVIEW, |s, _| {
        s.video.over.set(0, true);
        let still = s.video.still.clone().unwrap();
        s.video.test_saved(still);
    });
    check("open-link", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.modal = lucidra_app::app::Modal::OpenLink;
        s.link.text = "https://example.com/live/coast.m3u8".into();
    });
}

#[test]
fn design_a_the_settings_menu() {
    check("settings-menu", REVIEW, |s, _| speed_menu(s));
}

#[test]
fn ac_video_9_resume() {
    check("resume", REVIEW, |s, _| resume(s));
}

#[test]
fn ac_video_10_error() {
    check("error", REVIEW, |s, _| error(s));
}

#[test]
fn ac_video_13_shortcuts() {
    check("shortcuts", REVIEW, |s, _| s.modal = Modal::Shortcuts);
}

/// AC-FP-8: the film's expanded view with the floating Up next / Info panel (rev 4 frames 4, 8):
/// the controls card where it always is (centred on the window), the panel stopping above it.
#[test]
fn ac_fp_8_film_view_with_the_panel() {
    check("fp-film-panel", Size::new(1440.0, 900.0), |s, _| {
        s.settings.player.panel = true;
        let _ = s.update(lucidra_app::app::Message::Search(String::new()));
        settle(s);
    });
}

/// Owner, 2026-12-15: at 2000 x 563 the bar stays centred on the window; the panel stops above
/// it where they would overlap.
#[test]
fn player_bar_1_film_view_with_the_panel_wide() {
    check("fp-film-panel-wide", Size::new(2000.0, 563.0), |s, _| {
        s.settings.player.panel = true;
        let _ = s.update(lucidra_app::app::Message::Search(String::new()));
        settle(s);
    });
}

/// The entrances (PANEL, 200 ms) run to their end, as the first frames after them draw.
fn settle(s: &mut State) {
    let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
    let _ = s.update(lucidra_app::app::Message::Current(
        lucidra_app::current::Msg::Frame(later),
    ));
}

// Right-click menus, first PR (docs/specs/context-menus-1.md): the Player's picture.

use iced::Point;
use lucidra_app::app::Message;
use lucidra_app::context::{self as ctx, Action, Place};

fn open_stage_menu(s: &mut State, dir: Direction) {
    let x = match dir {
        Direction::Ltr => 420.0,
        Direction::Rtl => REVIEW.width - 420.0,
    };
    let _ = s.update(Message::Ctx(ctx::Msg::Open(
        Place::VideoStage,
        Point::new(x, 220.0),
        false,
    )));
}

/// AC-CTX-1, AC-CTX-4: the picture's menu (Pause · ─ · Speed ▸ · Audio ▸ · Subtitles ▸ · Full
/// screen · ─ · Open file…) on the Player's dark glass, in both themes.
#[test]
fn ac_ctx_1_video_stage_menu() {
    check("ctx-stage", REVIEW, |s, dir| {
        s.video.over.set(0, true);
        open_stage_menu(s, dir);
    });
}

/// AC-TR-6: Del in the Player asks first, over the film.
#[test]
fn ac_tr_6_the_trash_question_over_the_film() {
    check("trash-ask", REVIEW, |s, _| {
        let _ = s.update(Message::Video(lucidra_app::video::Msg::Key(
            lucidra_app::video::Key::Trash,
        )));
        assert!(s.prefs.trash.is_some(), "it asks");
        let later = std::time::Instant::now() + std::time::Duration::from_secs(1);
        let _ = s.update(Message::Tick(later));
    });
}

/// AC-CTX-1, AC-CTX-5: the Speed submenu beside its row (the Player's own speed rows, the
/// current one marked), opened from the pointer.
#[test]
fn ac_ctx_1_video_stage_speed_submenu() {
    check("ctx-stage-speed", REVIEW, |s, dir| {
        s.video.over.set(0, true);
        open_stage_menu(s, dir);
        let _ = s.update(Message::Ctx(ctx::Msg::Hover(1)));
    });
}

/// AC-CTX-1: the picture's rows today, in the group order; Audio only with audio tracks.
#[test]
fn ac_ctx_1_video_stage_rows() {
    use Action::*;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr, REVIEW);
    open_stage_menu(&mut s, Direction::Ltr);
    let rows: Vec<Action> = s
        .ctx
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.action)
        .collect();
    assert_eq!(
        rows,
        [
            Pause,
            Speed,
            Audio,
            Subtitles,
            VideoSize,
            FullScreen,
            HideControls,
            ShowInFolder,
            OpenFile,
            OpenLink,
            MoveToTrash
        ]
    );
    assert_eq!(
        s.ctx.as_ref().unwrap().breaks(),
        [
            false, true, false, false, false, false, false, true, false, false, true
        ]
    );
    s.video.paused = true;
    s.video.tracks.retain(|t| t.kind != TrackKind::Audio);
    open_stage_menu(&mut s, Direction::Ltr);
    let rows: Vec<Action> = s
        .ctx
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .map(|r| r.action)
        .collect();
    assert_eq!(
        rows,
        [
            Play,
            Speed,
            Subtitles,
            VideoSize,
            FullScreen,
            HideControls,
            ShowInFolder,
            OpenFile,
            OpenLink,
            MoveToTrash
        ]
    );
}

/// AC-CTX-3, AC-CTX-5: the menu changes nothing by opening (the film keeps playing, the
/// chrome's own menus stay shut); Esc closes the submenu, then the menu, and only then would
/// the Player act on Esc; the menu key with nothing focused opens the picture's menu at the
/// window's middle with its first row focused; → opens a submenu, Enter picks.
#[test]
fn ac_ctx_5_video_stage_keys() {
    use lucidra_kit::context_menu::Key;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr, REVIEW);
    let _ = s.update(Message::Ctx(ctx::Msg::KeyOpen));
    let m = s
        .ctx
        .as_ref()
        .expect("the menu key opens the picture's menu");
    assert_eq!(m.place, Place::VideoStage);
    assert_eq!(m.at, Point::new(REVIEW.width / 2.0, REVIEW.height / 2.0));
    assert_eq!(m.focus, Some(0));
    assert!(!s.video.paused && s.video.menu.is_none());
    let key = |s: &mut State, k| {
        let _ = s.update(Message::Ctx(ctx::Msg::Key(k)));
    };
    key(&mut s, Key::Down);
    key(&mut s, Key::Into);
    let sub = s.ctx.as_ref().unwrap().sub.expect("→ opens Speed");
    assert_eq!((sub.parent, sub.focus), (1, Some(0)));
    let _ = s.update(Message::Escape);
    assert!(
        s.ctx.as_ref().is_some_and(|m| m.sub.is_none()),
        "Esc: the submenu first"
    );
    let _ = s.update(Message::Escape);
    assert!(
        s.ctx.is_none() && s.video.covers(),
        "then the menu; the Player stays"
    );
    // Enter on Full screen
    let _ = s.update(Message::Ctx(ctx::Msg::KeyOpen));
    let at = (s.ctx.as_ref().unwrap().rows.iter())
        .position(|r| r.action == Action::FullScreen)
        .unwrap();
    for _ in 0..at {
        key(&mut s, Key::Down);
    }
    key(&mut s, Key::Activate);
    assert!(s.ctx.is_none() && s.video.fullscreen);
}

/// Review (rows went stale): the film ends (or pauses) under an open menu: its first row turns
/// from Pause to Play.
#[test]
fn review_ctx_video_rows_follow_playback() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr, REVIEW);
    open_stage_menu(&mut s, Direction::Ltr);
    assert_eq!(s.ctx.as_ref().unwrap().rows[0].action, Action::Pause);
    s.video.paused = true;
    let _ = s.update(Message::Video(lucidra_app::video::Msg::Hover(None)));
    let m = s.ctx.as_ref().expect("the menu stays");
    assert_eq!(m.rows[0].action, Action::Play);
}

/// AC-UXF-5 (review): the volume indicator the wheel shows over the stage (the controls stay
/// up while it shows).
#[test]
fn ac_uxf_5_volume_indicator() {
    check("volume-indicator", REVIEW, |s, _| {
        s.video.volume_note = Some(std::time::Instant::now());
    });
}

/// AC-UXF-1 (break B2): Tab puts focus on a control of the film's chrome without any message; the
/// next idle Beat must see it and keep the chrome up.
#[test]
fn ac_uxf_1_a_tab_keeps_the_film_chrome_up_through_the_next_beat() {
    use iced::keyboard::key::Named;
    let mut s = state(ThemeId::Sapphire, Direction::Ltr, REVIEW);
    s.video.chrome = true;
    let tab = lucidra_kit::testing::shot::named(Named::Tab, false)[1].clone();
    let _ = lucidra_kit::testing::shot::focus_walk(|| lucidra_app::view::view(&s), REVIEW, &[tab]);
    assert!(lucidra_kit::focus::holding(), "Tab focused a control");
    let later = Instant::now() + Duration::from_secs(5);
    let _ = s.update(lucidra_app::app::Message::Video(
        lucidra_app::video::Msg::Beat(later),
    ));
    assert!(s.video.chrome, "a focused control holds the chrome");
}

/// AC-AB-5: controls with A only (Daylight + Sapphire + OLED, LTR + RTL).
#[test]
fn ac_ab_5_controls_a_only() {
    let prep = |s: &mut State, _: Direction| {
        s.video.abloop.a = Some(1500.0);
        s.video.abloop.b = None;
    };
    check("ab-a", REVIEW, prep);
    check_oled("ab-a", prep);
}

/// AC-AB-5: controls with A-B span (Daylight + Sapphire + OLED, LTR + RTL).
#[test]
fn ac_ab_5_controls_ab() {
    let prep = |s: &mut State, _: Direction| {
        s.video.abloop.a = Some(1500.0);
        s.video.abloop.b = Some(3200.0);
    };
    check("ab-span", REVIEW, prep);
    check_oled("ab-span", prep);
}

/// AC-AB-5: controls with loop-file on (Daylight + Sapphire + OLED, LTR + RTL).
#[test]
fn ac_ab_5_controls_loop() {
    let prep = |s: &mut State, _: Direction| {
        s.video.abloop.loop_file = true;
    };
    check("loop-on", REVIEW, prep);
    check_oled("loop-on", prep);
}

// Next video (docs/specs/next-video.md AC-NV-1..6): the folder's list in Up next, ⏮ ⏭, the Up
// next card, the small windows. Daylight, Sapphire and OLED, LTR and RTL.

use lucidra_app::video::Msg as VideoMsg;
use lucidra_app::video::playlist::{Entry, Playlist};

/// Five films in the folder, the third playing (the state's own); frames in the library's
/// thumbnail store; the first part-way watched, the fourth begun.
fn folder(s: &mut State, dir: Direction) {
    let rtl = dir == Direction::Rtl;
    let name = |n: u32, title: &str| match rtl {
        true => format!("/films/الحلقة {n} · {title}.mkv"),
        false => format!("/films/Episode {n} · {title}.mkv"),
    };
    let pick = |en: &'static str, ar: &'static str| if rtl { ar } else { en };
    let films = [
        (1, pick("The Arrival", "الوصول"), 7468.0, 1080),
        (2, pick("Low Tide", "الجزر"), 5921.0, 1080),
        (3, pick("The Pass", "الممر"), 6482.0, 2160),
        (4, pick("Night Crossing", "العبور ليلاً"), 3305.0, 720),
        (5, pick("Glass Harbour", "ميناء الزجاج"), 5400.0, 1080),
    ];
    let mut entries = Vec::new();
    for (n, title, secs, height) in films {
        let path = PathBuf::from(name(n, title));
        let id = [n as u8; 32];
        s.library.thumbs.insert(
            id,
            common::goldens::thumb(u64::from(n) * 7 + 5, 16.0 / 9.0),
            1000,
        );
        entries.push(Entry {
            path,
            id,
            length: Some(secs),
            height,
        });
    }
    s.settings
        .video
        .remember(entries[0].path.to_str().unwrap(), Some(4100.0));
    s.settings
        .video
        .remember(entries[3].path.to_str().unwrap(), Some(400.0));
    s.video.list = Playlist {
        entries,
        at: Some(2),
    };
}

/// The panel open on the list, the entrances run to their end.
fn list_open(s: &mut State, dir: Direction) {
    folder(s, dir);
    s.settings.player.panel = true;
    let _ = s.update(lucidra_app::app::Message::Search(String::new()));
    settle(s);
}

/// All three themes of `prepare` at `size`.
fn check_all(name: &str, size: Size, prepare: impl Fn(&mut State, Direction) + Copy) {
    check(name, size, prepare);
    check_oled_at(name, size, prepare);
}

/// AC-NV-4, AC-NV-6: Up next as option A on a wide window (docked beside the picture): frames,
/// one-line titles, `length · quality`, the playing film highlighted with its progress, ⏮ ⏭.
#[test]
fn ac_nv_4_up_next_wide() {
    check_all("nv-list-wide", Size::new(1440.0, 900.0), list_open);
}

/// Owner 2026-12-23 ("motions arent smooth"): the panel 80 ms into its entrance: the pictures are
/// as faint as the words and the card, all of it the same way from its place.
#[test]
fn owner_2026_12_23_up_next_coming_in() {
    use lucidra_app::app::Message;
    check("nv-list-coming", Size::new(1440.0, 900.0), |s, dir| {
        folder(s, dir);
        settle(s);
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        let _ = s.update(Message::Current(lucidra_app::current::Msg::Panel));
        let _ = s.update(Message::Tick(s.now + std::time::Duration::from_millis(80)));
        assert!((0.2..0.9).contains(&s.fades.panel.alpha()));
    });
}

/// AC-NV-6: a medium window (1000 px): the panel floats over the picture's end, above the bar.
#[test]
fn ac_nv_6_up_next_1000() {
    check_all("nv-list-1000", Size::new(1000.0, 640.0), list_open);
}

/// AC-NV-5, AC-NV-6: under 800 px the list is a sheet above the bar; the bar keeps ⏮ ⏭, play,
/// seek and time and holds volume, speed and subtitles in `⋯`.
#[test]
fn ac_nv_5_up_next_700_is_a_sheet() {
    check_all("nv-list-700", Size::new(700.0, 480.0), list_open);
}

/// AC-NV-5: `⋯` open on a narrow window shows the volume it took over, with subtitles and speed.
#[test]
fn ac_nv_5_more_menu_holds_volume() {
    check_all("nv-more-700", Size::new(700.0, 480.0), |s, dir| {
        folder(s, dir);
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::More);
    });
}

/// AC-NV-5: the Player's smallest window, 480 x 270: the bar fits, ⏮ ⏭ in it.
#[test]
fn ac_nv_5_the_smallest_window() {
    check_all("nv-min", Size::new(480.0, 270.0), |s, dir| {
        folder(s, dir);
        s.video.over.set(0, true);
    });
}

/// AC-NV-1: the first film of the folder dims ⏮ and the last dims ⏭ (no repeat).
#[test]
fn ac_nv_1_the_ends_dim() {
    check("nv-first", REVIEW, |s, dir| {
        folder(s, dir);
        s.video.list.at = Some(0);
    });
    check("nv-last", REVIEW, |s, dir| {
        folder(s, dir);
        s.video.list.at = Some(4);
    });
}

/// AC-NV-2, AC-NV-6: the film is over; the Up next card, bottom end above the bar, 3.5 s into its
/// 5 (Play now, Cancel).
#[test]
fn ac_nv_2_the_up_next_card() {
    check_all("nv-card", REVIEW, |s, dir| {
        folder(s, dir);
        s.video.ended = true;
        s.video.paused = true;
        s.video.position = DURATION;
        let since = Instant::now();
        s.video.next_card = Some(since);
        s.now = since + Duration::from_millis(1500);
        let _ = s.update(lucidra_app::app::Message::Video(VideoMsg::Viewport(REVIEW)));
        s.now = since + Duration::from_millis(1500);
    });
}

// Video zoom and size (docs/specs/video-zoom.md): the view layer. The still stands where mpv's
// frame is; mpv's own geometry is proven on the real engine (`lucidra-player` tests/video.rs).

use lucidra_app::video::{Key as VKey, Msg as VMsg, ZoomKey};
use lucidra_player::VideoSize;

/// Zoomed in `steps` rungs (the pill shows; the still is not zoomed: the CPU renderer has no mpv).
fn zoomed(s: &mut State, steps: usize) {
    for _ in 0..steps {
        let _ = s
            .video
            .update(VMsg::Key(VKey::Zoom(ZoomKey::In)), &mut s.settings);
    }
    s.video.over.set(0, true);
}

/// AC-VZ-3, AC-VZ-5: "Zoom 150 % · Z to exit", top centre under the top bar, in every theme and
/// both directions.
#[test]
fn ac_vz_5_the_zoom_pill() {
    check_all("zoom-pill", REVIEW, |s, _| zoomed(s, 2));
}

/// AC-VZ-3: the pill goes with the chrome (hidden: nothing of it).
#[test]
fn ac_vz_3_the_pill_is_hidden_with_the_chrome() {
    check("zoom-pill-hidden", REVIEW, |s, _| {
        zoomed(s, 2);
        s.video.chrome = false;
    });
}

/// AC-VZ-6: the picture as each size preset lays it out (Sapphire, LTR): Fit keeps its bars, Fill
/// and Stretch cover the stage (the engine renders at the stage's size then), 100 % is the film's
/// own pixels.
#[test]
fn ac_vz_6_each_size_sapphire_ltr() {
    if !testing::goldens_comparable() {
        return;
    }
    for (name, size) in [
        ("size-fit", VideoSize::Fit),
        ("size-fill", VideoSize::Fill),
        ("size-stretch", VideoSize::Stretch),
        ("size-actual", VideoSize::Actual),
    ] {
        let theme = ThemeId::Sapphire;
        let dir = Direction::Ltr;
        let mut s = state(theme, dir, REVIEW);
        s.video.size = size;
        s.video.over.set(0, true);
        if size != VideoSize::Fit {
            // (the engine renders at the stage's size: the still too)
            s.video.still = Some(handle(Scene::Beach, 2560, 1600, 11));
        }
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), REVIEW, 1.0, theme, dir);
        let path = file(&format!("player-{name}-sapphire-ltr@1x"));
        if std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some() {
            testing::write_png(&path, w, h, &px).unwrap();
            continue;
        }
        let (gw, gh, golden) = testing::decode_png(&std::fs::read(&path).expect("golden")).unwrap();
        assert_eq!((w, h), (gw, gh), "{name}");
        let off = (px.chunks(4).zip(golden.chunks(4)))
            .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 24))
            .count();
        assert!(
            off * 1000 <= (w * h) as usize,
            "{name}: {off} pixels differ"
        );
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
}

/// AC-VZ-6: the narrow `⋯` menu with its Video size row, and the Video size menu itself.
#[test]
fn ac_vz_6_video_size_menu_in_more() {
    check_all("size-more-700", Size::new(700.0, 480.0), |s, dir| {
        folder(s, dir);
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::More);
    });
    check_all("size-menu-700", Size::new(700.0, 480.0), |s, dir| {
        folder(s, dir);
        s.video.over.set(0, true);
        s.video.size = VideoSize::Fill;
        s.video.menu = Some(Menu::VideoSize);
    });
}

/// The bar's playback settings button: a click somewhere on the bar's end sends `Menu::More`, and
/// the menu it opens lists Video size and speed.
fn more_clicks(s: &State, size: Size) -> usize {
    use lucidra_app::app::Message;
    use lucidra_app::video::Msg;
    // (the card is centred, 24 px off each side, at most 1040 or 62 % of a wide window: its end
    // edge; the settings are the third button from it)
    let card = (size.width - 48.0).min((size.width * 0.62).clamp(1040.0, 1600.0));
    let end = (size.width + card) / 2.0;
    let points: Vec<iced::Point> = (0..9)
        .flat_map(|r| (0..14).map(move |c| (r, c)))
        .map(|(r, c)| {
            iced::Point::new(
                end - 130.0 + 8.0 * c as f32,
                size.height - 100.0 + 10.0 * r as f32,
            )
        })
        .collect();
    let sent = lucidra_kit::testing::shot::clicks(|| lucidra_app::view::view(s), size, &points);
    (sent.iter())
        .filter(|m| matches!(m, Message::Video(Msg::Menu(Menu::More))))
        .count()
}

/// AC-MORE-1: the bar has the playback settings at its end (1280 and 1920 wide), and the menu is the narrow
/// bar's own: Video size and speed rows.
#[test]
fn ac_more_1_the_wide_bar_has_more() {
    for size in [REVIEW, WIDE] {
        let mut s = state(ThemeId::Sapphire, Direction::Ltr, size);
        s.video.over.set(0, true);
        assert!(!s.video.narrow());
        assert!(
            more_clicks(&s, size) > 0,
            "{size:?}: no settings on the bar"
        );
        s.video.menu = Some(Menu::More);
        let words = lucidra_kit::testing::shot::texts(lucidra_app::view::view(&s));
        let t = lucidra_app::i18n::s();
        for w in [t.p_video_size, t.p_speed, t.p_ab_loop] {
            assert!(
                // (speed is a heading there, in capitals)
                words.iter().any(|x| x.to_lowercase() == w.to_lowercase()),
                "{size:?}: {w} not in {words:?}"
            );
        }
    }
}

/// AC-MORE-2: the wide bar with the `⋯` menu open (1280 x 800), and with Video size open from it.
#[test]
fn ac_more_2_wide_bar_with_the_menu_open() {
    check("more-wide", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::More);
    });
    check("size-wide", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::VideoSize);
    });
    check_oled("more-wide", |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::More);
    });
}

/// AC-VZ-6: the right-click menu's Video size submenu (the current one marked).
#[test]
fn ac_vz_6_video_size_submenu_of_the_picture_menu() {
    let prepare = |s: &mut State, dir: Direction| {
        s.video.over.set(0, true);
        s.video.size = VideoSize::Stretch;
        open_stage_menu(s, dir);
        let _ = s.update(Message::Ctx(ctx::Msg::Hover(4)));
    };
    check("ctx-stage-size", REVIEW, prepare);
    check_oled("ctx-stage-size", prepare);
}

/// Player review 7: a dialog over the film has one set of window buttons (its own, over the
/// dim), not a second one under them. Seen as the glyphs in the top corner, over the film's
/// black letterbox: one glyph's height, not two sets' offset ones.
#[test]
fn review_one_set_of_window_buttons_under_a_dialog() {
    if cfg!(target_os = "macos") {
        return;
    }
    let settings = Modal::Settings(lucidra_app::app::SettingsPage::Player);
    for (modal, theme) in [
        (Modal::Shortcuts, ThemeId::Sapphire),
        (settings, ThemeId::Sapphire),
        // (a light app theme too: the glyphs stay light over the film)
        (Modal::Shortcuts, ThemeId::Daylight),
        (settings, ThemeId::Daylight),
    ] {
        let mut s = state(theme, Direction::Ltr, REVIEW);
        s.modal = modal;
        let (w, _, px) = testing::render_rgba(
            || lucidra_app::view::view(&s),
            REVIEW,
            1.0,
            theme,
            Direction::Ltr,
        );
        let rows: Vec<u32> = (4..40)
            .filter(|y| {
                (w - 116..w - 6).any(|x| {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 3].iter().any(|c| *c > 60)
                })
            })
            .collect();
        let tall = rows.last().zip(rows.first()).map_or(0, |(l, f)| l - f + 1);
        assert!(
            (1..=14).contains(&tall),
            "{modal:?} {}: {rows:?}",
            theme.id()
        );
    }
}

/// Six chapters, the last start past the played part (the seek bar's segments).
fn chapters(s: &mut State) {
    let share = |f: f32| (DURATION as f32 * f, None);
    s.video.chapters = [0.0, 0.17, 0.31, 0.52, 0.74, 0.9].map(share).to_vec();
}

/// Idea B of the approved design (Settings › Player › Player controls › Full width).
#[test]
fn design_b_the_full_width_bar() {
    let wide = |s: &mut State, _| {
        s.settings.player.bar = lucidra_core::settings_v02::BarStyle::Wide;
        chapters(s);
    };
    check("bar-wide", REVIEW, wide);
    check("bar-wide-narrow", MIN, wide);
}

/// Idea A with chapters, and on a very wide screen (the owner's 32:9): a longer seek bar.
#[test]
fn design_a_the_card_with_chapters() {
    check("bar-chapters", REVIEW, |s, _| chapters(s));
    check("bar-ultrawide", Size::new(2560.0, 720.0), |s, _| {
        chapters(s)
    });
}

/// With the controls away: a key's words and the loading sign still show.
#[test]
fn design_a_words_and_the_loading_sign_without_the_controls() {
    check("words-and-loading", REVIEW, |s, _| {
        s.video.chrome = false;
        s.video.test_wait();
        s.settings.appearance.reduce_motion = true; // (the arc at its place)
        s.video.said = Some("\u{2066}+5 s · 0:12:46\u{2069}".into());
        s.video.volume_note = Some(Instant::now());
        s.now = Instant::now();
    });
}

/// The film on the living room's TV, with a picture of it behind.
fn casting(s: &mut State) {
    s.video.over.set(0, true);
    s.video
        .test_casting("Living room TV", &handle(Scene::Beach, 160, 90, 31));
}

/// AC-CAST-1, 2, 3, 6, 8, 11: the stage and the lit button, the row in the menu, the page with and without TVs, the
/// notes, a small window.
#[test]
fn ac_cast_11_a_film_on_a_tv() {
    use lucidra_app::cast::Over;
    use lucidra_app::video::cast::Note;
    let narrow = Size::new(700.0, 520.0);
    let found = [
        ("Living room TV", "Chromecast with Google TV"),
        ("Bedroom", "Chromecast"),
        ("Kitchen display", "Nest Hub"),
    ];
    check_all("cast", REVIEW, |s, _| casting(s));
    check("cast-wide", REVIEW, |s, _| {
        s.settings.player.bar = lucidra_core::settings_v02::BarStyle::Wide;
        casting(s);
    });
    check("cast-narrow", narrow, |s, _| casting(s));
    check("cast-menu", REVIEW, |s, _| {
        casting(s);
        s.video.menu = Some(Menu::More);
    });
    check("cast-note", REVIEW, |s, _| {
        casting(s);
        s.video.cast.note = Some(Note::Converting);
    });
    check("cast-gone", REVIEW, |s, _| {
        s.video.over.set(0, true);
        s.video.cast.note = Some(Note::Over(Over::Gone, 2467.0));
    });
    check("cast-gone-narrow", narrow, |s, _| {
        s.video.chrome = false;
        s.video.cast.note = Some(Note::Over(Over::Unreachable, 2467.0));
    });
    check("cast-small", REVIEW, |s, _| {
        casting(s);
        s.video.mini = true;
    });
    check("cast-page", REVIEW, move |s, _| {
        s.video.over.set(0, true);
        s.video.menu = Some(Menu::Cast);
        s.video.test_found(&found);
    });
    for (name, tvs) in [("cast-looking", None), ("cast-none", Some(&[][..]))] {
        check(name, REVIEW, move |s, _| {
            s.video.over.set(0, true);
            s.video.menu = Some(Menu::Cast);
            if let Some(tvs) = tvs {
                s.video.test_found(tvs);
            }
        });
    }
}
