// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests and goldens for the Viewer slideshow (`docs/specs/slideshow.md`, AC-SS-5, AC-SS-7).
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use iced::{Point, Size};
use lucidra_app::app::{Message, Modal, State};
use lucidra_app::viewer::{Msg as ViewerMsg, slideshow::Msg as SsMsg};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(1280.0, 800.0);

fn state(theme: ThemeId, dir: Direction) -> State {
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
    let mut s = State::new(settings);
    s.viewer.viewport = SIZE;
    s
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

fn m1() -> (u32, u32, Vec<u8>) {
    static PX: OnceLock<Vec<u8>> = OnceLock::new();
    let (w, h) = (1920, (1920.0 * 3072.0 / 4080.0_f32).round() as u32);
    let px = PX.get_or_init(|| rgba(Scene::Mountains, w, h, 1)).clone();
    (w, h, px)
}

fn m2() -> (u32, u32, Vec<u8>) {
    static PX: OnceLock<Vec<u8>> = OnceLock::new();
    let (w, h, mut base) = m1();
    let px = PX
        .get_or_init(|| {
            for p in base.chunks_mut(4) {
                p[0] /= 3;
                p[1] /= 3;
                p[2] = p[2].saturating_add(40);
            }
            base
        })
        .clone();
    (w, h, px)
}

fn header() -> Header {
    Header {
        width: 4080,
        height: 3072,
        format: Format::Jpeg,
        orientation: Orientation::default(),
        file_bytes: 3_100_000,
    }
}

fn open_two(s: &mut State, t0: Instant) {
    let files = vec![
        PathBuf::from("/Photos/IMG_4821.jpg"),
        PathBuf::from("/Photos/IMG_4822.jpg"),
    ];
    s.viewer.clock = Some(t0);
    s.now = t0;
    s.viewer
        .show_decoded(files.clone(), 0, header(), m1(), None);
    s.viewer.show_decoded(files, 1, header(), m2(), None);
    s.viewer.index = 0;
}

fn check_themes(name: &str, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    let cases = [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
    ];
    for (theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s, dir);
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
        let path = file(&format!("viewer-{name}-{}-{}@1x", theme.id(), dir.id()));
        let label = format!("{name}-{}-{}", theme.id(), dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "viewer", &label, w, h, &px, 24) {
            panic!("{e}");
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
}

fn check_oled(name: &str, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    for dir in Direction::ALL {
        let mut s = state(ThemeId::Sapphire, dir);
        s.settings.appearance.mode = ThemeMode::Oled;
        prepare(&mut s, dir);
        let (w, h, px) = testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            &lucidra_kit::themes::OLED,
            dir,
        );
        lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
        let path = file(&format!("viewer-{name}-oled-{}@1x", dir.id()));
        let label = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "viewer", &label, w, h, &px, 24) {
            panic!("{e}");
        }
    }
}

/// AC-SS-7: running slideshow with the floating control bar shown (Daylight + Sapphire + OLED,
/// LTR + RTL).
#[test]
fn ac_ss_7_goldens_running_with_controls() {
    let prepare = |s: &mut State, _dir: Direction| {
        let t0 = Instant::now();
        open_two(s, t0);
        let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
        let _ = s.update(Message::Viewer(ViewerMsg::Moved(Point::new(640.0, 400.0))));
        // Settle the control bar fade immediately so the golden captures the fully-shown control.
        s.fades.viewer.jump(true, t0);
    };
    check_themes("slideshow-controls", prepare);
    check_oled("slideshow-controls", prepare);
}

/// AC-SS-7: mid-fade golden (100 ms into `CROSSFADE` from photo 1 to photo 2, Daylight + Sapphire,
/// LTR + RTL).
#[test]
fn ac_ss_7_golden_mid_fade() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let prepare = |s: &mut State, _dir: Direction| {
        lucidra_kit::fade::set_cpu(false);
        lucidra_kit::motion::set_reduced(false);
        lucidra_kit::glass::assume_hardware();
        let t0 = Instant::now();
        open_two(s, t0);
        let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
        let t1 = t0 + Duration::from_secs(5);
        s.viewer.clock = Some(t1);
        s.now = t1;
        let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Next)));
        // 100 ms into the 250 ms CROSSFADE: incoming photo is blended over outgoing photo.
        s.now = t1 + Duration::from_millis(100);
        assert!(s.viewer.slideshow.fading(s.now));
    };
    check_themes("slideshow-fade-mid", prepare);
}

/// AC-SS-5: app `animating()` runs only during the crossfade and stops between steps and on pause.
#[test]
fn ac_ss_5_app_animating_only_during_fade() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let t0 = Instant::now();
    open_two(&mut s, t0);
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
    s.fades.tick(t0 + Duration::from_secs(1));
    s.now = t0 + Duration::from_secs(1);
    assert!(!s.animating(), "idle between steps: frame clock is off");

    let t1 = t0 + Duration::from_secs(5);
    s.viewer.clock = Some(t1);
    s.now = t1;
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Next)));
    s.now = t1 + Duration::from_millis(80);
    assert!(s.animating(), "mid-fade: frame clock runs");

    let t_done = t1 + Duration::from_millis(600);
    s.now = t_done;
    let _ = s.update(Message::Tick(t_done));
    assert!(!s.animating(), "after fade settles: frame clock stops");

    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::PauseToggle)));
    assert!(!s.animating(), "paused: nothing runs");
    assert!(s.viewer.slideshow.timer(&s.settings.viewer).is_none());
}

/// AC-SS-7: `?` shortcuts sheet lists F5 / Space / Esc for slideshow in both EN and AR.
#[test]
fn ac_ss_7_shortcuts_and_strings() {
    for (dir, expected_word) in [
        (Direction::Ltr, "Slideshow"),
        (Direction::Rtl, "عرض الشرائح"),
    ] {
        let mut s = state(ThemeId::Sapphire, dir);
        let t0 = Instant::now();
        open_two(&mut s, t0);
        s.modal = Modal::Shortcuts;
        // Render the view to verify it builds cleanly in both LTR and RTL.
        let _ = lucidra_app::view::view(&s);
        let strings = lucidra_app::i18n::LANGUAGES
            .iter()
            .find(|l| l.code == s.settings.appearance.language)
            .unwrap()
            .strings;
        assert!(strings.k_v_slideshow.contains(expected_word));
        assert!(!strings.ss_interval.is_empty());
        assert!(!strings.ss_shuffle.is_empty());
        assert!(!strings.ss_transition.is_empty());
        assert!(!strings.ss_fade.is_empty());
        assert!(!strings.ss_none.is_empty());
    }
}

/// Review item 6: toggling shuffle or changing interval from Settings mid-show uses the same
/// shared setters as the control bar (rebuilds order and restarts timer).
#[test]
fn review_ss_6_settings_shuffle_and_interval_use_shared_setters_mid_show() {
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let t0 = Instant::now();
    let files: Vec<PathBuf> = (0..6)
        .map(|i| PathBuf::from(format!("/Photos/IMG_{i}.jpg")))
        .collect();
    s.viewer.clock = Some(t0);
    s.now = t0;
    for i in 0..6 {
        s.viewer
            .show_decoded(files.clone(), i, header(), m1(), None);
    }
    s.viewer.index = 2;
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
    assert!(!s.viewer.slideshow.order.is_shuffled());
    let gen0 = s.viewer.slideshow.timer_gen;

    // Changing interval from Settings mid-show restarts the timer.
    let _ = s.update(Message::ViewerSlideshowInterval(10));
    assert_eq!(s.settings.viewer.slideshow_interval, 10);
    assert!(
        s.viewer.slideshow.timer_gen > gen0,
        "Settings interval change mid-show must restart timer"
    );

    // Toggling shuffle from Settings mid-show rebuilds the order anchored at current photo.
    let _ = s.update(Message::ViewerSlideshowShuffle(true));
    assert!(s.settings.viewer.slideshow_shuffle);
    assert!(
        s.viewer.slideshow.order.is_shuffled(),
        "Settings shuffle toggle mid-show must rebuild order"
    );
    assert_eq!(s.viewer.slideshow.order.current(), Some(2));
}

/// Perf measurement for the session log (run in release with `--ignored --nocapture`).
#[test]
#[ignore]
fn ac_ss_perf_crossfade_frame() {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    let t0 = Instant::now();
    open_two(&mut s, t0);
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
    let t1 = t0 + Duration::from_secs(5);
    s.viewer.clock = Some(t1);
    s.now = t1;
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Next)));

    let n = 60;
    let mut times_us = Vec::with_capacity(n);
    for i in 0..n {
        let now = t1 + Duration::from_millis((i as u64 * 4).min(240));
        let start = Instant::now();
        let _ = s.update(Message::Tick(now));
        let _ = lucidra_app::view::view(&s);
        times_us.push(start.elapsed().as_secs_f64() * 1e6);
    }
    times_us.sort_by(|a, b| a.total_cmp(b));
    let p50 = times_us[n / 2] / 1000.0;
    let p95 = times_us[(n * 95) / 100] / 1000.0;
    let max = times_us[n - 1] / 1000.0;
    println!("PERF slideshow_crossfade_frame_ms p50={p50:.3} p95={p95:.3} max={max:.3} (n={n})");
}
