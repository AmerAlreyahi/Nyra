// SPDX-License-Identifier: GPL-3.0-or-later
//! The breaker's repros for AC-ML-5 (docs/reviews/2026-12-13-motion-lively-ac-ml-5.md), through the
//! app's own messages: a held key, rotate spam, reduced motion toggled mid-motion, and a held
//! Delete on a 10,000-song queue. Each failed before its fix.
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::viewer::{Go, Msg as V};
use lucidra_core::settings::Settings;

mod common;
use common::gpu;

/// The motion flags are process-global: these tests take turns.
static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn fresh(lang: &str) -> State {
    gpu();
    lucidra_kit::motion::prefer_reduced(false);
    let mut settings = Settings::default();
    settings.appearance.language = lang.into();
    let mut s = State::new(settings);
    s.apply();
    s.window_size = Size::new(1280.0, 800.0);
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    s
}

fn open_viewer(s: &mut State, n: usize, at: usize) {
    use lucidra_media::image::orient::Orientation;
    use lucidra_media::image::{Format, Header};
    let files: Vec<std::path::PathBuf> = (0..n)
        .map(|i| std::path::PathBuf::from(format!("/photos/{i}.jpg")))
        .collect();
    let header = Header {
        format: Format::Jpeg,
        width: 4000,
        height: 3000,
        orientation: Orientation::UPRIGHT,
        file_bytes: 3_000_000,
    };
    for i in 0..n {
        s.viewer
            .show_decoded(files.clone(), i, header, (4, 3, vec![128; 4 * 3 * 4]), None);
    }
    s.viewer.index = at;
    s.viewer.viewport = s.window_size;
    s.fades = lucidra_app::fades::Fades::new(lucidra_app::fades::Targets::of(s), Instant::now());
    s.notes = lucidra_app::notes::Notes::new(Instant::now());
}

fn frame(s: &State, r: &mut iced::Renderer) -> f64 {
    let t = Instant::now();
    let _ = iced_runtime::user_interface::UserInterface::build(
        lucidra_app::view::view(s),
        s.window_size,
        iced_runtime::user_interface::Cache::default(),
        r,
    );
    t.elapsed().as_secs_f64() * 1e3
}

/// AC-ML-5 SLIDE (B1, B6): a held key (200 steps at a 33 ms repeat) slides on the first step
/// only, the new photo is current at once and fully opaque a frame later; the clock is off after.
#[test]
fn ac_ml_5_review_a_held_key_slides_once_and_the_new_photo_is_never_faint() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    for lang in ["en", "ar"] {
        let mut s = fresh(lang);
        open_viewer(&mut s, 300, 0);
        let (mut slides, mut faint) = (0, 0);
        // synthetic time (no sleeps: a loaded runner cannot change the repeat): a step every 33 ms
        let base = Instant::now();
        for i in 0..200u32 {
            let step = base + Duration::from_millis(33) * i;
            s.viewer.clock = Some(step);
            let before = s.viewer.index;
            let _ = s.update(Message::Viewer(V::Go(Go::Next)));
            assert_eq!(s.viewer.index, before + 1, "step {i}: current at once");
            slides += usize::from(s.viewer.ghost.is_some());
            let now = step + Duration::from_millis(16);
            let _ = s.update(Message::Tick(now));
            if s.viewer.sliding(now) && s.viewer.slide.entering(now).alpha < 1.0 {
                faint += 1;
            }
        }
        s.viewer.clock = None;
        assert!(
            slides <= 1,
            "[{lang}] a held key slid on {slides} of 200 steps"
        );
        assert_eq!(faint, 0, "[{lang}] the new photo was faint {faint} times");
        let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(2)));
        assert!(!s.animating(), "clock off after the key is let go");
    }
}

/// AC-ML-5 GLIDE (B2): 50 quick presses of rotate, and a held R for 2 s, never leave more than a
/// quarter turn in flight; the clock is off after.
#[test]
fn ac_ml_5_review_rotate_spam_never_piles_up_turns() {
    use lucidra_app::viewer::Key;
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = fresh("en");
    open_viewer(&mut s, 3, 1);
    for _ in 0..50 {
        let _ = s.update(Message::Viewer(V::Rotate(true)));
        let spin = s.viewer.spin_at(Instant::now());
        assert!(
            spin.abs() <= 1.0 + 1e-3,
            "50 presses: {spin} quarter turns in flight"
        );
    }
    let mut worst = 0.0f32;
    for _ in 0..60 {
        let _ = s.update(Message::Viewer(V::Key(Key::RotateCw)));
        worst = worst.max(s.viewer.spin_at(Instant::now()).abs());
    }
    assert!(
        worst <= 1.0 + 1e-3,
        "held R: {worst} quarter turns in flight"
    );
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    assert!(!s.animating());
}

/// AC-ML-8 (B3): reduced motion switched on mid-slide and mid-turn, then off again: nothing the
/// reduction had stopped comes back.
#[test]
fn ac_ml_8_review_reduce_on_then_off_revives_nothing() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = fresh("en");
    open_viewer(&mut s, 3, 0);
    let _ = s.update(Message::Viewer(V::Go(Go::Next)));
    let _ = s.update(Message::Viewer(V::Rotate(true)));
    assert!(s.animating());
    let _ = s.update(Message::ReduceMotion(true));
    let _ = lucidra_app::view::view(&s); // the app applies the switch in `view`
    let _ = s.update(Message::Tick(Instant::now()));
    assert!(!s.animating(), "reduce on mid-motion stops it");
    let _ = s.update(Message::ReduceMotion(false));
    let _ = lucidra_app::view::view(&s);
    let now = Instant::now();
    assert!(
        !s.animating() && !s.viewer.sliding(now) && !s.viewer.spinning(now),
        "turning reduce off again revived a motion"
    );
    lucidra_kit::motion::prefer_reduced(false);
}

/// AC-ML-5 LIST (B4): a held Delete on a 10,000-song queue keeps every leaving copy in the
/// bounded list and the clock is off once let go (the frame budget is the ignored release test
/// `ac_ml_5_held_delete_on_a_10k_queue_frame_cost`: wall-clock asserts do not belong in the gate).
#[test]
fn ac_ml_5_review_held_delete_on_a_10k_queue() {
    use lucidra_app::player::{Key, Msg as P, Track};
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = fresh("en");
    s.settings.player.panel = true;
    s.player
        .queue
        .add((0..10_000).map(|i| Track::new(format!("/m/t{i}.flac").into())));
    s.player.queue.set_current(9_000);
    s.current.expanded = true;
    let _ = s.update(Message::Tick(Instant::now()));
    s.player.focus = Some(10);
    let mut most = 0;
    for _ in 0..100 {
        let _ = s.update(Message::Player(P::Key(Key::Remove)));
        most = most.max(s.player.list.steps().len());
        let _ = s.update(Message::Tick(Instant::now()));
    }
    assert!(most > 3 && most <= 8, "changes kept in flight: {most}");
    assert_eq!(s.player.queue.len(), 9_900);
    let _ = s.update(Message::Tick(Instant::now() + Duration::from_secs(3)));
    assert!(!s.animating());
    assert!(s.player.list.steps().is_empty());
}

/// AC-ML-5 perf (release only): the held Delete above, every frame inside 16 ms.
/// `cargo test --release -p lucidra-app --test motion_lively_review -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn ac_ml_5_held_delete_on_a_10k_queue_frame_cost() {
    use lucidra_app::player::{Key, Msg as P, Track};
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = fresh("en");
    s.settings.player.panel = true;
    s.player
        .queue
        .add((0..10_000).map(|i| Track::new(format!("/m/t{i}.flac").into())));
    s.player.queue.set_current(9_000);
    s.current.expanded = true;
    let _ = s.update(Message::Tick(Instant::now()));
    s.player.focus = Some(10);
    let mut r = lucidra_kit::testing::shot::renderer();
    let mut worst = 0.0f64;
    for _ in 0..100 {
        let _ = s.update(Message::Player(P::Key(Key::Remove)));
        std::thread::sleep(Duration::from_millis(16));
        let _ = s.update(Message::Tick(Instant::now()));
        worst = worst.max(frame(&s, &mut r));
        std::thread::sleep(Duration::from_millis(17));
    }
    println!("PERF held Delete on 10k: worst frame {worst:.2} ms");
    assert!(worst < 16.0, "worst frame {worst:.2} ms");
}

/// Hostile time (B5): ticks going backwards and a huge jump forward never panic and settle.
/// (A backwards tick cannot happen with the OS's monotonic clock; it is noted, not clamped.)
#[test]
fn ac_ml_5_review_hostile_time_settles() {
    let _t = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = fresh("en");
    open_viewer(&mut s, 3, 0);
    let t0 = Instant::now();
    let _ = s.update(Message::Viewer(V::Go(Go::Next)));
    let _ = s.update(Message::Viewer(V::Rotate(true)));
    let back = t0.checked_sub(Duration::from_secs(3600)).unwrap_or(t0);
    let _ = s.update(Message::Tick(back));
    let mut r = lucidra_kit::testing::shot::renderer();
    let _ = frame(&s, &mut r);
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(86_400 * 365 * 50)));
    let _ = frame(&s, &mut r);
    assert!(!s.animating(), "a huge jump settles");
}
