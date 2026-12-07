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
    v.over = false;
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
    check("narrow", MIN, |s, _| s.video.over = true);
}

#[test]
fn ac_video_3_hidden() {
    check("hidden", REVIEW, |s, _| s.video.chrome = false);
}

#[test]
fn ac_video_4_scrub_hover() {
    check("scrub-hover", REVIEW, |s, _| {
        s.video.over = true;
        s.video.hover = Some(RESUME_AT as f32);
    });
}

#[test]
fn ac_video_7_subtitles_menu() {
    check("subtitles-menu", REVIEW, |s, _| {
        s.video.over = true;
        s.video.menu = Some(Menu::Subtitles);
    });
}

/// Breaker 6: forty subtitle tracks at the minimum window size: the menu stops under the top
/// bar and scrolls (its first rows show; nothing runs off the window).
#[test]
fn breaker6_a_long_subtitle_menu_scrolls() {
    check("subtitles-long", MIN, |s, _| {
        s.video.over = true;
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
                selected: id == 1,
            });
        }
        s.video.relabel();
    });
}

#[test]
fn ac_video_7_audio_menu() {
    check("audio-menu", REVIEW, |s, _| {
        s.video.over = true;
        s.video.menu = Some(Menu::Audio);
    });
}

#[test]
fn ac_video_6_speed_menu() {
    check("speed-menu", REVIEW, |s, _| {
        s.video.over = true;
        s.video.menu = Some(Menu::Speed);
    });
}

#[test]
fn ac_video_9_resume() {
    check("resume", REVIEW, |s, _| {
        // the 8 s countdown with 3 s gone (the design's moment)
        s.video.resume = Some(Resume {
            at: RESUME_AT,
            since: Instant::now().checked_sub(Duration::from_secs(3)),
        });
        s.video.paused = true;
        s.video.position = 0.0;
    });
}

#[test]
fn ac_video_10_error() {
    check("error", REVIEW, |s, _| {
        s.video.still = None;
        s.video.loaded = false;
        s.video.position = 0.0;
        s.video.path = Some(PathBuf::from("/films/camera_raw_prores_4444xq.mov"));
        s.video.failure = Some(Failure::Unplayable(
            "codec prores_ks (apcn) unsupported".into(),
        ));
        s.video.tracks.clear();
        s.video.relabel();
    });
}

#[test]
fn ac_video_13_shortcuts() {
    check("shortcuts", REVIEW, |s, _| s.modal = Modal::Shortcuts);
}

/// AC-FP-8: the film's expanded view with the floating Up next / Info panel (rev 4 frames 4, 8):
/// the controls card's end 16 px before the panel, Up next · ⌄ · × in the card.
#[test]
fn ac_fp_8_film_view_with_the_panel() {
    check("fp-film-panel", Size::new(1440.0, 900.0), |s, _| {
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
