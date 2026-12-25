// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_media::image::Format;
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::testing::solid_jpeg;
use std::time::Duration;

/// Tests that start a pool share the one results slot: one at a time.
pub(super) fn serial() -> std::sync::MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

fn header(w: u32, h: u32) -> Header {
    Header {
        format: Format::Jpeg,
        width: w,
        height: h,
        orientation: Orientation::UPRIGHT,
        file_bytes: 3_100_000,
    }
}

/// A Viewer showing `n` files (`/p/0.jpg` …), the `index`th decoded (40 × 30 of a 4000 × 3000
/// photo) in a 1280 × 800 stage.
fn shown(n: usize, index: usize) -> Viewer {
    let mut v = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    let files = (0..n)
        .map(|i| PathBuf::from(format!("/p/{i}.jpg")))
        .collect();
    v.show_decoded(
        files,
        index,
        header(4000, 3000),
        (40, 30, vec![128; 40 * 30 * 4]),
        None,
    );
    v
}

/// [`shown`] with every file decoded, the `index`th current.
fn decoded_all(n: usize, index: usize) -> Viewer {
    let mut v = shown(n, 0);
    for i in 1..n {
        let files = v.files.clone();
        v.show_decoded(
            files,
            i,
            header(4000, 3000),
            (40, 30, vec![128; 40 * 30 * 4]),
            None,
        );
    }
    v.index = index;
    v
}

fn send(v: &mut Viewer, msg: Msg, rtl: bool) -> Effects {
    let mut s = settings::Viewer::default();
    v.update(msg, &mut s, rtl).1
}

#[test]
fn ac_view_1_images_open_in_the_viewer_music_in_the_player() {
    let _one = serial();
    use crate::app::{Message, State};
    let mut app = State::new(settings::Settings::default());
    let _ = app.open_paths(vec![PathBuf::from("/nowhere/song.mp3")], true, false);
    assert!(!app.viewer.shown, "music is the player's");
    let _ = app.open_paths(vec![PathBuf::from("/nowhere/notes.txt")], true, false);
    assert!(!app.viewer.shown, "a drop of another type is ignored");
    let _ = app.open_paths(vec![PathBuf::from("/nowhere/notes.txt")], true, true);
    assert!(app.viewer.shown, "the command line shows its card");
    let _ = app.viewer.close();
    let _ = app.open_paths(
        vec![
            PathBuf::from("/nowhere/song.mp3"),
            PathBuf::from("/nowhere/صورة.JPG"),
        ],
        true,
        false,
    );
    assert!(app.viewer.shown);
    assert_eq!(
        app.viewer.current(),
        Some(&PathBuf::from("/nowhere/صورة.JPG"))
    );
    // Alt+← (back) and, last of its peel (AC-UXF-3), Esc return to the library
    let _ = app.update(Message::Escape);
    assert!(!app.viewer.shown);
}

#[test]
fn ac_view_2_arrows_home_end_and_no_wrap() {
    let _one = serial();
    let mut v = shown(5, 2);
    send(&mut v, Msg::Key(Key::Right), false);
    assert_eq!(v.index, 3);
    send(&mut v, Msg::Key(Key::End), false);
    assert_eq!(v.index, 4);
    assert_eq!(v.target(Go::Next, false), None, "the last: no wrap");
    let mut s = settings::Viewer {
        loop_ends: false,
        ..Default::default()
    };
    let _ = v.update(Msg::Key(Key::Right), &mut s, false);
    assert_eq!(v.index, 4);
    send(&mut v, Msg::Key(Key::Home), false);
    assert_eq!(v.index, 0);
    assert_eq!(v.target(Go::Previous, false), None);
    // RTL: → is previous, ← is next (as seen)
    send(&mut v, Msg::Key(Key::Left), true);
    assert_eq!(v.index, 1);
    send(&mut v, Msg::Key(Key::Right), true);
    assert_eq!(v.index, 0);
    // a single file: nowhere to go
    let one = shown(1, 0);
    assert_eq!(one.target(Go::Next, true), None);
    assert_eq!(one.target(Go::Last, true), None);
}

#[test]
fn ac_uxf_4_the_ends_wrap_with_a_note_unless_looping_is_off() {
    let _one = serial();
    let mut v = shown(3, 2);
    let mut on = settings::Viewer::default();
    assert!(on.loop_ends, "on by default");
    let _ = v.update(Msg::Go(Go::Next), &mut on, false);
    assert_eq!(v.index, 0, "the last wraps to the first");
    assert!(matches!(v.note, Some((_, Wrap::First))), "and says so");
    let _ = v.update(Msg::Go(Go::Next), &mut on, false);
    assert_eq!(v.index, 1);
    assert!(v.note.is_none(), "a plain step clears the note");
    let _ = v.update(Msg::Go(Go::Previous), &mut on, false);
    let _ = v.update(Msg::Go(Go::Previous), &mut on, false);
    assert_eq!(v.index, 2, "the first wraps back to the last");
    assert!(matches!(v.note, Some((_, Wrap::Last))));
    // the note goes by itself
    let at = v.note.unwrap().0;
    let _ = v.update(Msg::Beat(at + NOTE_FOR), &mut on, false);
    assert!(v.note.is_none());
    // off: the ends stop (AC-VIEW-2)
    let mut off = settings::Viewer {
        loop_ends: false,
        ..Default::default()
    };
    let _ = v.update(Msg::Go(Go::Next), &mut off, false);
    assert_eq!(v.index, 2);
    assert!(v.note.is_none());
}

/// AC-ML-5 SLIDE: a step makes the new photo current at once and keeps the one it left to
/// slide and fade out; a step that finds the slide still going (a held key) skips it; the
/// leaving photo is let go when the slide is over; the frame clock is wanted only meanwhile.
#[test]
fn ac_ml_5_a_step_slides_but_never_waits_and_a_held_key_skips_it() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut v = decoded_all(5, 1);
    let t0 = Instant::now();
    assert!(!v.sliding(t0) && v.ghost.is_none());
    let _ = send(&mut v, Msg::Go(Go::Next), false);
    assert_eq!(v.index, 2, "the new photo is current at once");
    assert!(v.ghost.is_some(), "the old one is kept");
    assert!(v.sliding(Instant::now()), "and slides: the clock is wanted");
    // a held key: the next step finds it moving and shows the photo with no motion
    let _ = send(&mut v, Msg::Go(Go::Next), false);
    assert_eq!(v.index, 3);
    assert!(v.ghost.is_none(), "a step during a slide skips it");
    // once over, the leaving photo is let go
    v.last_step = Instant::now().checked_sub(lucidra_kit::motion::SLIDE * 2);
    let _ = send(&mut v, Msg::Go(Go::Previous), false);
    assert!(v.ghost.is_some());
    let later = Instant::now() + Duration::from_secs(2);
    v.prune_slide(later);
    assert!(v.ghost.is_none() && !v.sliding(later));
}

/// AC-ML-5 SLIDE (breaker B1): a held key slides on the first step only. The old rule
/// ("a step that finds a slide going skips it") reset the slide to idle on the skipped step, so
/// every other repeat slid again; the time since the last step tells a held key now.
#[test]
fn ac_ml_5_a_held_key_slides_once_not_every_other_step() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut v = decoded_all(300, 0);
    let mut slides = 0;
    for i in 0..200 {
        let _ = send(&mut v, Msg::Go(Go::Next), false);
        assert_eq!(v.index, i + 1, "current at once");
        slides += usize::from(v.ghost.is_some());
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(slides, 1, "only the first of 200 held steps slides");
    // a pause longer than the slide: the next step slides again
    v.last_step = Instant::now().checked_sub(lucidra_kit::motion::SLIDE * 2);
    let _ = send(&mut v, Msg::Go(Go::Previous), false);
    assert!(v.ghost.is_some(), "a deliberate step after a pause slides");
}

/// AC-ML-5 GLIDE (breaker B2): presses of rotate do not pile up. However many come (a held
/// key, 50 clicks) the photo is never more than a quarter turn short of its turn.
#[test]
fn ac_ml_5_rotate_presses_never_pile_more_than_a_quarter_turn() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut v = decoded_all(3, 1);
    v.viewport = Size::new(800.0, 600.0);
    for cw in [true, false] {
        let mut worst = 0.0f32;
        for _ in 0..50 {
            let _ = send(&mut v, Msg::Rotate(cw), false);
            worst = worst.max(v.spin_at(Instant::now()).abs());
        }
        assert!(worst <= 1.0 + 1e-3, "{cw}: {worst} quarter turns in flight");
    }
    let later = Instant::now() + Duration::from_secs(3);
    assert!(!v.spinning(later) && v.spin_at(later).abs() < 0.01);
}

/// AC-ML-5 GLIDE: a quarter turn glides (the photo turns by the shortest way, its size and
/// place glide with it), the frame clock is wanted only meanwhile, a step to another photo
/// carries no turn, and with reduced motion the turn is instant.
#[test]
fn ac_ml_5_a_quarter_turn_glides_and_the_clock_stops() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut v = decoded_all(5, 1);
    v.viewport = Size::new(800.0, 600.0);
    let t0 = Instant::now();
    assert!(!v.spinning(t0) && v.spin_at(t0) == 0.0);
    let _ = send(&mut v, Msg::Rotate(true), false);
    assert_eq!(v.turn().quarters, 1, "the turn is given at once");
    assert!(v.spinning(Instant::now()) && v.gliding(), "it glides");
    let mid = v.spin_at(Instant::now() + Duration::from_millis(80));
    assert!(
        mid < 0.0 && mid > -1.0,
        "a clockwise turn is short of it: {mid}"
    );
    let drawn = v.spin_at(Instant::now());
    let _ = send(&mut v, Msg::Rotate(false), false);
    let back = v.spin_at(Instant::now());
    assert!(
        (back - (drawn + 1.0)).abs() < 0.05,
        "turning back starts from where it is drawn: {drawn} {back}"
    );
    let later = Instant::now() + Duration::from_secs(3);
    assert!(
        !v.spinning(later) && v.spin_at(later).abs() < 0.01,
        "at rest"
    );
    // a step shows the next photo with no turn
    let _ = send(&mut v, Msg::Rotate(true), false);
    let _ = send(&mut v, Msg::Go(Go::Next), false);
    assert!(v.spin_at(Instant::now() + Duration::from_millis(40)) == 0.0);
    // reduced motion: instant
    lucidra_kit::motion::set_reduced(true);
    let _ = send(&mut v, Msg::Rotate(true), false);
    lucidra_kit::motion::set_reduced(false);
    assert!(!v.spinning(Instant::now()) && !v.gliding(), "instant");
}

/// AC-ML-8 (breaker B3): reduced motion switched on mid-slide and mid-turn stops them for
/// good; switching it off again does not bring them back.
#[test]
fn ac_ml_8_reduce_on_then_off_does_not_revive_a_slide_or_a_turn() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut v = decoded_all(5, 1);
    v.viewport = Size::new(800.0, 600.0);
    let _ = send(&mut v, Msg::Go(Go::Next), false);
    let _ = send(&mut v, Msg::Rotate(true), false);
    assert!(v.sliding(Instant::now()) && v.spinning(Instant::now()));
    lucidra_kit::motion::set_reduced(true);
    assert!(!v.sliding(Instant::now()) && !v.spinning(Instant::now()));
    lucidra_kit::motion::set_reduced(false);
    let now = Instant::now();
    assert!(!v.sliding(now) && !v.spinning(now), "no revival");
}

/// AC-ML-8: with reduced motion a step keeps nothing and moves nothing.
#[test]
fn ac_ml_8_a_step_is_instant_with_reduced_motion() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(true);
    let mut v = decoded_all(5, 1);
    let _ = send(&mut v, Msg::Go(Go::Next), false);
    lucidra_kit::motion::set_reduced(false);
    assert_eq!(v.index, 2);
    assert!(v.ghost.is_none() && !v.sliding(Instant::now()));
}

#[test]
fn ac_uxf_4_the_zoom_resets_on_a_step_unless_it_is_locked() {
    let _one = serial();
    let mut v = shown(3, 0);
    let mut s = settings::Viewer::default();
    send(&mut v, Msg::Key(Key::Actual), false);
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert_eq!(v.view.mode, zoom::Mode::Fit, "reset to Fit");
    let fx = v.update(Msg::LockZoom, &mut s, false).1;
    assert!(
        s.lock_zoom && fx.save,
        "the menu item flips and saves the setting"
    );
    // (a fresh viewer: the stepped-to photo has no decode here, so no zoom can be set on it)
    let mut v = shown(3, 0);
    send(&mut v, Msg::Key(Key::Actual), false);
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert_eq!(v.view.mode, zoom::Mode::Scale(1.0), "locked: kept");
}

/// AC-UXF-1 (break B11): Zen, then Info: the panel shows, so zen is over; the two are never
/// both on.
#[test]
fn ac_uxf_1_info_in_zen_leaves_zen() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Zen, &mut s, false);
    assert!(v.zen && !v.chrome);
    let _ = v.update(Msg::Info, &mut s, false);
    assert!(
        s.info && v.chrome && !v.zen,
        "the panel is shown, zen is off"
    );
}

/// AC-UXF-4 (break B7): a turn keeps a locked zoom, as a step does.
#[test]
fn ac_uxf_4_a_turn_keeps_a_locked_zoom() {
    let _one = serial();
    let mut s = settings::Viewer::default();
    let mut v = shown(3, 0);
    send(&mut v, Msg::Key(Key::Actual), false);
    let _ = v.update(Msg::Rotate(true), &mut s, false);
    assert_eq!(v.view.mode, zoom::Mode::Fit, "unlocked: a turn fits");
    s.lock_zoom = true;
    let mut v = shown(3, 0);
    send(&mut v, Msg::Key(Key::Actual), false);
    let _ = v.update(Msg::Rotate(true), &mut s, false);
    assert_eq!(v.view.mode, zoom::Mode::Scale(1.0), "locked: kept");
}

#[test]
fn ac_view_5_keys_zoom_and_a_set_zoom_resets_on_the_next_image() {
    let _one = serial();
    let mut v = shown(3, 0);
    assert_eq!(zoom::percent(v.zoom().unwrap()), "27%");
    send(&mut v, Msg::Key(Key::Actual), false);
    assert_eq!(v.zoom(), Some(1.0));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.zoom(), Some(1.25));
    send(&mut v, Msg::Key(Key::Fit), false);
    assert_eq!(v.view.mode, zoom::Mode::Fit);
    send(&mut v, Msg::Zoom(zoom::Mode::Fill), false);
    send(&mut v, Msg::Go(Go::Next), false);
    assert_eq!(v.view.mode, zoom::Mode::Fill, "fit / fill are kept");
    send(&mut v, Msg::Go(Go::Previous), false);
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(2.0)), false);
    assert_eq!(v.zoom(), Some(2.0));
    send(&mut v, Msg::Go(Go::Next), false);
    assert_eq!(v.view.mode, zoom::Mode::Fit, "a set zoom resets");
    send(&mut v, Msg::Go(Go::Previous), false);
    // the menu opens only when there is a zoom to choose
    send(&mut v, Msg::Menu, false);
    let mut s = settings::Viewer::default();
    let _ = v.escape(&mut s);
    assert!(!v.menu && v.shown, "Esc closes the menu first");
}

/// A Viewer on the GPU path with motion on (a glide runs), the 4000 x 3000 photo at 100 %.
fn gliding_viewer() -> Viewer {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let mut v = shown(3, 0);
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(1.0)), false);
    assert!(!v.gliding(), "a menu / key choice of a mode is direct");
    v
}

/// AC-MR-4: a wheel notch, + / - and a double-click glide the image over `ZOOM` (160 ms,
/// `Soft`) anchored on the pointer (wheel, double-click) or the centre (keys); the target is
/// the view at once (the readout, the next ladder step); the clock is wanted only while it
/// glides; a new input mid-glide turns it from where it is (no jump).
#[test]
fn ac_mr_4_zoom_steps_glide_anchored_and_retarget() {
    let _one = serial();
    let mut v = gliding_viewer();
    let at = Point::new(900.0, 300.0);
    let (image, stage) = (v.turned().unwrap(), v.viewport);
    let under = |view: zoom::View, p: Point| {
        // the image point under `p` (0..1 of its width and height) as `view` draws it
        let r = view.rect(image, stage, 1.0);
        ((p.x - r.x) / r.width, (p.y - r.y) / r.height)
    };
    let anchor = under(v.view, at);
    let t0 = Instant::now();
    send(&mut v, Msg::Wheel { notches: 1.0, at }, false);
    assert!(v.gliding(), "the frame clock is wanted");
    assert_eq!(v.zoom(), Some(1.25), "the target is the view at once");
    let start = v.shown_view().zoom(image, stage, 1.0);
    assert!(
        (start - 1.0).abs() < 1e-3,
        "it starts where it was: {start}"
    );
    // mid-glide: between the two, the pointer's image point still under it
    send(&mut v, Msg::Frame(t0 + Duration::from_millis(60)), false);
    let mid = v.shown_view();
    let z = mid.zoom(image, stage, 1.0);
    assert!(z > 1.0 && z < 1.25, "{z}");
    let (ax, ay) = (under(mid, at), anchor);
    assert!(
        (ax.0 - ay.0).abs() < 2e-3 && (ax.1 - ay.1).abs() < 2e-3,
        "{ax:?} {ay:?}"
    );
    // a second notch mid-glide turns it from where it is, to the next step of the target
    send(&mut v, Msg::Wheel { notches: 1.0, at }, false);
    assert_eq!(v.zoom(), Some(1.5));
    let turned = v.shown_view().zoom(image, stage, 1.0);
    assert!((turned - z).abs() < 0.05, "no jump: {z} -> {turned}");
    // it ends on the target and stops the clock
    send(
        &mut v,
        Msg::Frame(Instant::now() + Duration::from_millis(400)),
        false,
    );
    assert!(!v.gliding() && v.drawn.is_none());
    assert_eq!(v.shown_view(), v.view);
    // keys glide about the centre; a double-click glides back
    send(&mut v, Msg::Key(Key::ZoomOut), false);
    assert!(v.gliding());
    send(&mut v, Msg::Toggle(at), false);
    assert!(v.gliding() && v.view.mode == zoom::Mode::Fit);
    send(
        &mut v,
        Msg::Frame(Instant::now() + Duration::from_millis(400)),
        false,
    );
    assert!(!v.gliding());
}

/// AC-MR-4: a trackpad's continuous zoom, a drag-pan, next / previous and a resize stay
/// direct (no glide), and a drag mid-glide takes the drawn view over without a jump.
#[test]
fn ac_mr_4_pinch_drag_and_next_stay_direct() {
    let _one = serial();
    let mut v = gliding_viewer();
    let at = Point::new(640.0, 400.0);
    send(&mut v, Msg::Wheel { notches: 0.3, at }, false);
    assert!(!v.gliding(), "a continuous zoom is direct");
    send(&mut v, Msg::Wheel { notches: 1.0, at }, false);
    send(
        &mut v,
        Msg::Frame(Instant::now() + Duration::from_millis(60)),
        false,
    );
    let drawn = v.shown_view();
    send(&mut v, Msg::Pan(Vector::new(5.0, 0.0)), false);
    assert!(!v.gliding());
    assert!(
        (v.view.zoom(v.turned().unwrap(), v.viewport, 1.0)
            - drawn.zoom(v.turned().unwrap(), v.viewport, 1.0))
        .abs()
            < 1e-4,
        "a drag starts from what is drawn"
    );
    send(&mut v, Msg::Wheel { notches: 1.0, at }, false);
    assert!(v.gliding());
    send(&mut v, Msg::Go(Go::Next), false);
    assert!(
        !v.gliding() && v.drawn.is_none(),
        "next / previous is instant"
    );
}

/// Break B6: a resize mid-glide leaves a set zoom where it is drawn (no jump to the target)
/// and re-fits Fit; B7: a NaN or infinite wheel delta is ignored.
#[test]
fn break_b6_b7_a_resize_does_not_jump_a_glide_and_a_nan_wheel_is_ignored() {
    let _one = serial();
    let mut v = gliding_viewer();
    let at = Point::new(640.0, 400.0);
    send(&mut v, Msg::Wheel { notches: 1.0, at }, false);
    send(
        &mut v,
        Msg::Frame(Instant::now() + Duration::from_millis(60)),
        false,
    );
    let image = v.turned().unwrap();
    let drawn = v.shown_view().zoom(image, v.viewport, 1.0);
    assert!(drawn > 1.0 && drawn < 1.25);
    send(&mut v, Msg::Viewport(Size::new(1000.0, 700.0)), false);
    assert!(!v.gliding());
    let z = v.view.zoom(image, v.viewport, 1.0);
    assert!(
        (z - drawn).abs() < 1e-3,
        "ended where it was drawn: {drawn} -> {z}"
    );
    // toward Fit: the new stage's fit
    send(&mut v, Msg::Toggle(at), false);
    assert!(v.gliding());
    send(&mut v, Msg::Viewport(Size::new(900.0, 600.0)), false);
    assert!(!v.gliding() && v.view.mode == zoom::Mode::Fit);
    // a NaN / infinite wheel
    let before = v.view;
    for notches in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        send(&mut v, Msg::Wheel { notches, at }, false);
    }
    send(
        &mut v,
        Msg::Wheel {
            notches: 1.0,
            at: Point::new(f32::NAN, 1.0),
        },
        false,
    );
    assert_eq!(v.view, before);
    assert!(!v.gliding());
}

/// AC-MR-7: reduced motion and the CPU renderer make a zoom step instant (no glide at all).
#[test]
fn ac_mr_7_reduced_motion_and_the_cpu_zoom_instantly() {
    let _one = serial();
    let mut v = gliding_viewer();
    lucidra_kit::motion::set_reduced(true);
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert!(!v.gliding() && v.drawn.is_none());
    lucidra_kit::motion::set_reduced(false);
    lucidra_kit::fade::set_cpu(true);
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert!(!v.gliding(), "the CPU renderer has no frame to spare");
}

#[test]
fn ac_view_6_rotate_and_flip_are_per_image_and_view_only() {
    let _one = serial();
    let mut v = shown(2, 0);
    send(&mut v, Msg::Key(Key::RotateCw), false);
    assert_eq!(v.turn().quarters, 1);
    assert_eq!(v.turned(), Some(Size::new(3000.0, 4000.0)));
    send(&mut v, Msg::Key(Key::RotateCcw), false);
    send(&mut v, Msg::Key(Key::RotateCcw), false);
    assert_eq!(v.turn().quarters, 3);
    send(&mut v, Msg::Flip, false);
    assert!(v.turn().flip);
    send(&mut v, Msg::Go(Go::Next), false);
    assert_eq!(v.turn(), Turn::default(), "the next image is not turned");
    // a mirrored level reads its pixels back from the handle
    let level = v
        .images
        .peek(&PathBuf::from("/p/0.jpg"))
        .unwrap()
        .level
        .clone()
        .unwrap();
    let m = mirrored(&level).unwrap();
    assert!(m.flipped && (m.width, m.height) == (40, 30));
}

#[test]
fn ac_view_4_a_level_replaces_the_shown_one_only_when_better() {
    let _one = serial();
    let mut v = shown(1, 0);
    let path = PathBuf::from("/p/0.jpg");
    let generation = v.images.peek(&path).unwrap().generation;
    let preview = Level {
        stage: Stage::Preview,
        handle: lucidra_kit::upload::handle(1, 1, vec![0; 4]),
        width: 1,
        height: 1,
        flipped: false,
        alloc: None,
        backdrop: None,
    };
    v.allocated(&path, generation, preview.clone());
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Screen
    );
    let full = Level {
        stage: Stage::Full,
        width: 4000,
        height: 3000,
        ..preview
    };
    // a result of another generation (a cancelled job) is dropped
    v.allocated(&path, generation + 100, full.clone());
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Screen
    );
    v.allocated(&path, generation, full);
    assert_eq!(v.slot().unwrap().level.as_ref().unwrap().stage, Stage::Full);
}

#[test]
fn ac_view_4_a_preview_alone_is_followed_by_the_screen_level() {
    let _one = serial();
    let mut v = shown(1, 0);
    let path = PathBuf::from("/p/0.jpg");
    // its job was cancelled after the preview (it left the window and came back)
    if let Some(s) = v.images.get_mut(&path) {
        if let Some(l) = &mut s.level {
            l.stage = Stage::Preview;
        }
        s.asked = (4000, 4000);
    }
    let _ = v.want();
    assert!(v.slot().unwrap().ticket.is_some(), "asked again");
    // a screen level decoded for this stage is never asked again
    let mut w = shown(1, 0);
    if let Some(s) = w.images.get_mut(&path) {
        s.asked = (1280, 800);
    }
    let _ = w.want();
    assert!(w.slot().unwrap().ticket.is_none());
}

/// The window grew before its photo was sharp enough (it opens small, then fills the screen): the
/// larger screen level is asked for, never all the photo's pixels beside it (76 MB, 2026-12-24).
#[test]
fn a_window_that_grew_asks_for_a_larger_screen_level_not_for_everything() {
    let _one = serial();
    let mut v = Viewer {
        viewport: Size::new(900.0, 600.0),
        ..Viewer::default()
    };
    v.show_decoded(
        vec![PathBuf::from("/p/0.jpg")],
        0,
        header(4000, 5000),
        (500, 625, vec![0; 500 * 625 * 4]),
        None,
    );
    let _ = v.update(
        Msg::Viewport(Size::new(5120.0, 1440.0)),
        &mut settings::Viewer::default(),
        false,
    );
    let slot = v.slot().unwrap();
    assert!(slot.ticket.is_some(), "a larger screen level");
    assert!(!slot.full_asked, "and nothing else");
}

#[test]
fn ac_view_4_the_full_level_waits_for_the_screen_level_and_the_zoom() {
    let _one = serial();
    let path = PathBuf::from("/p/0.jpg");
    // a 1600 × 1200 screen level of a 4000 × 3000 photo: fit (27 %) needs no more pixels
    let mut v = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    v.show_decoded(
        vec![path.clone()],
        0,
        header(4000, 3000),
        (1600, 1200, vec![0; 1600 * 1200 * 4]),
        None,
    );
    assert!(!v.needs_full(), "fit is covered by the screen level");
    let _ = v.update(
        Msg::Key(Key::Actual),
        &mut settings::Viewer::default(),
        false,
    );
    assert!(v.needs_full(), "100 % shows more pixels than it has");
    assert!(v.slot().unwrap().full_ticket.is_some(), "asked for");
    // a preview alone never asks for the full level (the screen level comes first)
    if let Some(s) = v.images.get_mut(&path)
        && let Some(l) = &mut s.level
    {
        l.stage = Stage::Preview;
    }
    assert!(!v.needs_full());
}

/// A Viewer with `n` photos whose chrome is up and whose idle clock started just now.
fn live(n: usize) -> (Viewer, settings::Viewer) {
    let mut v = shown(n, 0);
    v.chrome = true;
    v.last_move = Instant::now();
    (v, settings::Viewer::default())
}

fn beat(v: &mut Viewer, s: &mut settings::Viewer, after: Duration) {
    let _ = v.update(Msg::Beat(Instant::now() + after), s, false);
}

#[test]
fn ac_uxf_1_repeated_next_clicks_without_moving_keep_the_chrome() {
    let _one = serial();
    let (mut v, mut s) = live(5);
    // (the pointer rests on the next arrow, which is not reported hovered; the clock had
    // run out when each click came)
    for _ in 0..4 {
        v.last_move = Instant::now() - IDLE;
        let _ = v.update(Msg::Go(Go::Next), &mut s, false);
        beat(&mut v, &mut s, Duration::from_millis(50));
        assert!(v.chrome, "a click restarts the idle clock");
    }
    // idle over the photo still hides
    beat(&mut v, &mut s, IDLE + Duration::from_millis(100));
    assert!(!v.chrome, "idle over the photo hides after IDLE");
}

#[test]
fn ac_uxf_1_every_action_restarts_the_idle_clock() {
    let _one = serial();
    for msg in [
        Msg::ZoomIn,
        Msg::Wheel {
            notches: 1.0,
            at: Point::new(10.0, 10.0),
        },
        Msg::Key(Key::Right),
        Msg::Rotate(true),
        Msg::Flip,
        Msg::Press(false),
        Msg::Pan(Vector::new(1.0, 1.0)),
        Msg::Info,
    ] {
        let (mut v, mut s) = live(3);
        v.last_move = Instant::now() - IDLE;
        let _ = v.update(msg.clone(), &mut s, false);
        beat(&mut v, &mut s, Duration::from_millis(50));
        assert!(v.chrome, "{msg:?} is activity");
    }
}

#[test]
fn ac_uxf_1_each_region_holds_the_chrome_on_its_own() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Over(region::TOP, true), &mut s, false);
    let _ = v.update(Msg::Over(region::SIDES, true), &mut s, false);
    // the pointer slides from the top bar onto an arrow: the top bar's exit must not release
    let _ = v.update(Msg::Over(region::TOP, false), &mut s, false);
    assert!(!v.may_hide(false), "still over the arrow");
    let _ = v.update(Msg::Over(region::SIDES, false), &mut s, false);
    assert!(v.may_hide(false));
}

#[test]
fn ac_uxf_1_a_menu_dialog_focus_or_pan_holds_the_chrome() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    // (the app passes `held`: info panel, context menu, dialog, keyboard focus)
    assert!(!v.may_hide(true));
    v.held = true;
    v.last_move = Instant::now() - IDLE;
    beat(&mut v, &mut s, Duration::ZERO);
    assert!(v.chrome, "a Beat while held never hides");
    v.held = false;
    // a pan in progress, until the button goes up
    let _ = v.update(Msg::Pan(Vector::new(1.0, 0.0)), &mut s, false);
    assert!(!v.may_hide(false));
    let _ = v.update(Msg::Press(true), &mut s, false);
    assert!(v.may_hide(false));
}

#[test]
fn ac_uxf_1_a_region_gone_under_the_pointer_does_not_stick() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Over(region::MINIMAP, true), &mut s, false);
    // (no zoomed image: the minimap is not drawn, so it can never say the pointer left)
    let _ = v.update(Msg::Over(region::SIDES, false), &mut s, false);
    assert!(v.may_hide(false));
    // zen (the sides unmount) forgets the hover too
    let _ = v.update(Msg::Over(region::SIDES, true), &mut s, false);
    let _ = v.update(Msg::Zen, &mut s, false);
    let _ = v.update(Msg::Zen, &mut s, false);
    assert!(v.may_hide(false));
}

/// AC-UXF-2 (review): the click that closes the zoom menu does only that; the next one hides.
#[test]
fn ac_uxf_2_the_click_that_closes_the_zoom_menu_keeps_the_controls() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    v.menu = true;
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(!v.menu && v.chrome && !v.zen, "only the menu closed");
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(v.zen && !v.chrome, "the next click hides");
}

/// AC-UXF-1 (break B1): a pan the Viewer closed in the middle of does not pin the next open.
#[test]
fn ac_uxf_1_a_pan_cut_short_by_closing_does_not_pin_the_next_open() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Pan(Vector::new(1.0, 1.0)), &mut s, false);
    assert!(!v.may_hide(false));
    let _ = v.close();
    let _ = v.open_folder(std::path::PathBuf::from("."), Size::new(800.0, 600.0));
    v.files = vec!["a.jpg".into()];
    assert!(v.may_hide(false), "no pan is going on the new open");
}

/// AC-UXF-1 (review): Back clicked from the top bar closes the Viewer with the pointer still
/// "over" it; the next open starts clean and hides after idle.
#[test]
fn ac_uxf_1_back_from_the_top_bar_does_not_pin_the_next_open() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Over(region::TOP, true), &mut s, false);
    let _ = v.close();
    assert!(!v.over.any(), "closing forgets the hover");
    let _ = v.update(Msg::Over(region::TOP, true), &mut s, false);
    let _ = v.open_folder(std::path::PathBuf::from("."), Size::new(800.0, 600.0));
    assert!(!v.over.any(), "a new open starts with no region held");
}

#[test]
fn ac_view_7_the_chrome_hides_after_idle_but_not_while_held() {
    let _one = serial();
    let mut v = shown(3, 1);
    let mut s = settings::Viewer::default();
    let later = Instant::now() + IDLE + Duration::from_millis(10);
    // over a card: stays
    let _ = v.update(Msg::Over(region::TOP, true), &mut s, false);
    let _ = v.update(Msg::Beat(later), &mut s, false);
    assert!(v.chrome);
    let _ = v.update(Msg::Over(region::TOP, false), &mut s, false);
    // the info panel open: stays
    s.info = true;
    assert!(!v.may_hide(s.info));
    s.info = false;
    // the menu open: stays
    v.menu = true;
    assert!(!v.may_hide(false));
    v.menu = false;
    // idle 2 s: hides; then the clock stops (nothing may hide any more)
    let later = Instant::now() + IDLE + Duration::from_millis(10);
    let _ = v.update(Msg::Beat(later), &mut s, false);
    assert!(!v.chrome);
    assert!(!v.may_hide(false), "no beat while hidden: idle CPU 0");
    // a small jitter does not wake it, a move does
    let _ = v.update(Msg::Moved(Point::new(100.0, 100.0)), &mut s, false);
    assert!(v.chrome);
    v.chrome = false;
    let _ = v.update(Msg::Moved(Point::new(101.0, 101.0)), &mut s, false);
    assert!(!v.chrome);
}

#[test]
fn ac_view_7_zen_and_the_order_of_esc() {
    let _one = serial();
    let mut v = shown(3, 1);
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Key(Key::Zen), &mut s, false);
    assert!(v.zen && !v.chrome);
    // a real move ends zen (`crate::hide`)
    let _ = v.update(Msg::Moved(Point::new(600.0, 300.0)), &mut s, false);
    let _ = v.update(Msg::Moved(Point::new(660.0, 300.0)), &mut s, false);
    assert!(!v.zen && v.chrome);
    v.zen = true;
    v.chrome = false;
    // Esc (AC-UXF-3): the menu, the panel, full screen with the hidden controls (one Esc, owner
    // 2026-12-23), then the Viewer closes
    s.info = true;
    v.zen = true;
    v.fullscreen = true;
    v.menu = true;
    let _ = v.escape(&mut s);
    assert!(!v.menu && s.info);
    let _ = v.escape(&mut s);
    assert!(!s.info && v.zen);
    let _ = v.escape(&mut s);
    assert!(!v.zen && !v.fullscreen && v.chrome && v.shown);
    let _ = v.escape(&mut s);
    assert!(!v.shown, "the last Esc returns to the library");
}

/// AC-UXF-3: leaving the Viewer any way leaves full screen; Space / Shift+Space / F11.
#[test]
fn ac_uxf_3_leaving_ends_fullscreen_and_the_new_keys() {
    use iced::keyboard::{self, Key as K, key::Named};
    let _one = serial();
    let mut v = shown(3, 1);
    v.fullscreen = true;
    let _ = v.close();
    assert!(!v.fullscreen && !v.shown);
    let mut v = shown(3, 1);
    v.fullscreen = true;
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Library, &mut s, false);
    assert!(!v.fullscreen, "the Back button too");
    let none = keyboard::Modifiers::empty();
    let space = || K::Named(Named::Space);
    assert_eq!(key_msg(space(), none).as_deref(), Some("Key(NextPhoto)"));
    assert_eq!(
        key_msg(space(), keyboard::Modifiers::SHIFT).as_deref(),
        Some("Key(PreviousPhoto)")
    );
    assert_eq!(
        key_msg(K::Named(Named::F11), none).as_deref(),
        Some("Key(Fullscreen)")
    );
    // Space steps on in RTL too (it is not an arrow)
    let mut v = shown(3, 1);
    let _ = v.update(Msg::Key(Key::NextPhoto), &mut s, true);
    assert_eq!(v.index, 2);
    let _ = v.update(Msg::Key(Key::PreviousPhoto), &mut s, true);
    assert_eq!(v.index, 1);
}

#[test]
fn ac_view_8_info_is_remembered() {
    let _one = serial();
    let mut v = shown(1, 0);
    let mut s = settings::Viewer::default();
    let (_, fx) = v.update(Msg::Key(Key::Info), &mut s, false);
    assert!(s.info && fx.save);
    let (_, fx) = v.update(Msg::CloseInfo, &mut s, false);
    assert!(!s.info && fx.save);
}

/// The Viewer's reading of a key press (`on_event`), as its debug text.
fn key_msg(k: iced::keyboard::Key, m: iced::keyboard::Modifiers) -> Option<String> {
    use iced::keyboard;
    on_event(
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
        }),
        iced::event::Status::Ignored,
        window::Id::unique(),
    )
    .map(|m| format!("{m:?}"))
}

/// AC-UXF-2: H and Z hide / show the controls on purpose; a click on the photo does too (and
/// brings them back when an idle spell hid them); a double-click puts the first click right.
#[test]
fn ac_uxf_2_hide_on_purpose() {
    use iced::keyboard::{self, Key as K};
    let c = |s: &str| K::Character(s.into());
    let none = keyboard::Modifiers::empty();
    assert_eq!(key_msg(c("h"), none).as_deref(), Some("Key(Zen)"));
    assert_eq!(key_msg(c("z"), none).as_deref(), Some("Key(Zen)"));
    let _one = serial();
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(v.zen && !v.chrome, "a click hides the controls on purpose");
    beat(&mut v, &mut s, IDLE * 5);
    assert!(!v.chrome);
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(!v.zen && v.chrome, "the next click brings them back");
    // hidden by the idle spell: a click shows them (not zen)
    v.chrome = false;
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(!v.zen && v.chrome);
    // the pair of a double-click: Click, Click (undo), then the zoom
    let (mut v, mut s) = live(3);
    let _ = v.update(Msg::Click, &mut s, false);
    let _ = v.update(Msg::Click, &mut s, false);
    assert!(
        v.chrome && !v.zen,
        "a double-click leaves the controls as they were"
    );
}

#[test]
fn ac_view_11_viewer_keys() {
    use iced::keyboard::{self, Key as K, key::Named};
    let press = key_msg;
    let none = keyboard::Modifiers::empty();
    let shift = keyboard::Modifiers::SHIFT;
    let c = |s: &str| K::Character(s.into());
    assert_eq!(
        press(K::Named(Named::ArrowRight), none).as_deref(),
        Some("Key(Right)")
    );
    assert_eq!(
        press(K::Named(Named::Home), none).as_deref(),
        Some("Key(Home)")
    );
    assert_eq!(press(c("+"), shift).as_deref(), Some("Key(ZoomIn)"));
    assert_eq!(press(c("0"), none).as_deref(), Some("Key(Fit)"));
    assert_eq!(press(c("1"), none).as_deref(), Some("Key(Actual)"));
    assert_eq!(press(c("R"), shift).as_deref(), Some("Key(RotateCcw)"));
    // (Shift+I docked the panel: the docked mode is gone, owner 2026-12-07)
    assert_eq!(press(c("I"), shift), None);
    assert_eq!(press(c("z"), none).as_deref(), Some("Key(Zen)"));
    assert_eq!(press(c("f"), none).as_deref(), Some("Key(Fullscreen)"));
    // Alt+← is the shell's back, Ctrl+O the dialog
    assert_eq!(
        press(K::Named(Named::ArrowLeft), keyboard::Modifiers::ALT),
        None
    );
    assert_eq!(press(c("o"), keyboard::Modifiers::COMMAND), None);
}

/// Feeds a pool result as the app would, the upload done at once.
fn feed(v: &mut Viewer, d: Done) {
    if let Done::Level {
        path,
        generation,
        level,
        ..
    } = &d
    {
        let (p, g, l) = (path.clone(), *generation, level.clone());
        let _ = v.done(d);
        v.allocated(&p, g, l);
    } else {
        let _ = v.done(d);
    }
}

/// Pumps results into `v` until `until` holds (10 s at most).
fn pump(v: &mut Viewer, rx: &mut mpsc::UnboundedReceiver<Done>, until: impl Fn(&Viewer) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !until(v) {
        assert!(Instant::now() < end, "the pool did not finish in time");
        match rx.try_recv() {
            Ok(d) => feed(v, d),
            _ => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}

fn decoded(v: &Viewer, p: &Path) -> bool {
    v.images
        .peek(&p.to_path_buf())
        .is_some_and(|s| s.level.as_ref().is_some_and(|l| l.stage >= Stage::Screen))
}

#[test]
fn ac_view_3_the_window_is_preloaded_and_what_leaves_it_is_cancelled() {
    let _one = serial();
    let dir = std::env::temp_dir().join(format!("lucidra-viewer-window-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let files: Vec<PathBuf> = (0..7)
        .map(|i| {
            let p = dir.join(format!("p{i}.jpg"));
            std::fs::write(&p, solid_jpeg(64, 48, [i * 30, 100, 200])).unwrap();
            p
        })
        .collect();
    let mut v = Viewer {
        viewport: Size::new(320.0, 200.0),
        ..Viewer::default()
    };
    let _ = v.open(files[3].clone(), Size::new(320.0, 200.0));
    let mut rx = DONE
        .lock()
        .unwrap()
        .take()
        .filter(|(c, _)| *c == v.channel)
        .map(|(_, rx)| rx)
        .expect("the pool's channel");
    // the folder arrives (the app runs this listing on a thread)
    let listed = folder::siblings(&files[3]).map_err(|e| e.to_string());
    let opened = v.opened;
    let _ = v.update(
        Msg::Listed(opened, listed),
        &mut settings::Viewer::default(),
        false,
    );
    assert_eq!((v.index, v.files.len()), (3, 7));
    pump(&mut v, &mut rx, |v| (1..=5).all(|i| decoded(v, &files[i])));
    assert!(
        !v.images.contains(&files[0]) && !v.images.contains(&files[6]),
        "±2 only"
    );
    let header = v.slot().unwrap().header.unwrap();
    assert_eq!((header.width, header.height), (64, 48));
    // two steps on: 6 comes in, 1 and 2 leave the window (kept in the LRU, no job)
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert_eq!(v.index, 5);
    pump(&mut v, &mut rx, |v| decoded(v, &files[6]));
    let left = v.images.peek(&files[1]).unwrap();
    assert!(
        left.ticket.is_none() && left.stale,
        "cancelled when it left"
    );
    // the next step shows a preloaded image: its level is there before any decode
    let _ = v.update(Msg::Go(Go::Previous), &mut s, false);
    assert!(decoded(&v, &files[4]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ac_view_10_a_bad_file_shows_its_error_and_the_others_still_open() {
    let _one = serial();
    let dir = std::env::temp_dir().join(format!("lucidra-viewer-bad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bad = dir.join("a.jpg");
    let good = dir.join("b.jpg");
    std::fs::write(&bad, b"").unwrap();
    std::fs::write(&good, solid_jpeg(16, 16, [9, 9, 9])).unwrap();
    let mut v = Viewer::default();
    let _ = v.open(bad.clone(), Size::new(320.0, 200.0));
    let mut rx = DONE
        .lock()
        .unwrap()
        .take()
        .filter(|(c, _)| *c == v.channel)
        .map(|(_, rx)| rx)
        .expect("the pool's channel");
    let listed = folder::siblings(&bad).map_err(|e| e.to_string());
    let opened = v.opened;
    let _ = v.update(
        Msg::Listed(opened, listed),
        &mut settings::Viewer::default(),
        false,
    );
    pump(&mut v, &mut rx, |v| {
        v.slot().is_some_and(|s| s.error.is_some())
    });
    assert_eq!(v.slot().unwrap().error, Some(Error::Empty));
    assert!(!v.may_hide(false), "the chrome stays over an error");
    let _ = v.update(Msg::Go(Go::Next), &mut settings::Viewer::default(), false);
    pump(&mut v, &mut rx, |v| decoded(v, &good));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- review and breaker findings (docs/reviews/2026-12-06-image-viewer.md) ----

/// A `stage` level of `w × h` (no pixels uploaded: a test).
fn lvl(stage: Stage, w: u32, h: u32) -> Level {
    Level {
        stage,
        handle: lucidra_kit::upload::handle(1, 1, vec![0; 4]),
        width: w,
        height: h,
        flipped: false,
        alloc: None,
        backdrop: None,
    }
}

/// `n` files that are never read (`/p/0.jpg` …) shown at `index`, with no slot yet.
fn listed(n: usize, index: usize) -> Viewer {
    let mut v = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    v.shown = true;
    v.files = (0..n)
        .map(|i| PathBuf::from(format!("/p/{i}.jpg")))
        .collect();
    v.index = index;
    v
}

fn generation(v: &Viewer, p: &Path) -> u64 {
    v.images.peek(&p.to_path_buf()).unwrap().generation
}

#[test]
fn s4_a_failed_open_after_the_preview_shows_the_card_and_is_not_retried() {
    let _one = serial();
    let mut v = listed(1, 0);
    let p = PathBuf::from("/p/0.jpg");
    let _ = v.want();
    let g = generation(&v, &p);
    feed(&mut v, Done::Header(p.clone(), g, header(4000, 3000)));
    v.allocated(&p, g, lvl(Stage::Preview, 160, 120));
    assert!(v.zoom().is_some());
    feed(
        &mut v,
        Done::Failed(p.clone(), g, Error::Damaged("x".into()), Stage::Screen),
    );
    assert_eq!(v.slot().unwrap().error, Some(Error::Damaged("x".into())));
    assert_eq!(v.zoom(), None, "the zoom is dimmed over the card");
    // the next resize, zoom or step asks for nothing again
    let _ = v.update(
        Msg::Viewport(Size::new(1000.0, 700.0)),
        &mut settings::Viewer::default(),
        false,
    );
    assert!(v.slot().unwrap().ticket.is_none(), "not retried");
    // a preview that lands after the failure does not hide the card either
    v.allocated(&p, g, lvl(Stage::Preview, 160, 120));
    assert!(v.slot().unwrap().error.is_some() && v.zoom().is_none());
}

#[test]
fn s4_a_failed_full_level_keeps_the_screen_level() {
    let _one = serial();
    let mut v = shown(1, 0);
    let p = PathBuf::from("/p/0.jpg");
    let g = generation(&v, &p);
    feed(
        &mut v,
        Done::Failed(p.clone(), g, Error::TooLarge, Stage::Full),
    );
    assert!(v.slot().unwrap().error.is_none());
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Screen
    );
}

#[test]
fn s7_entries_with_no_pixels_leave_with_the_window() {
    let _one = serial();
    let mut v = listed(200, 0);
    let mut s = settings::Viewer::default();
    let _ = v.want();
    for _ in 0..199 {
        let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    }
    // the window (199, 198, 197) and nothing else: no level arrived for any of them
    assert!(
        v.images.len() <= 2 * NEIGHBOURS + 1,
        "{} entries",
        v.images.len()
    );
}

#[test]
fn breaker8_an_error_is_tried_again_on_a_later_visit() {
    let _one = serial();
    let mut v = listed(10, 0);
    let p = PathBuf::from("/p/0.jpg");
    let _ = v.want();
    let g = generation(&v, &p);
    feed(
        &mut v,
        Done::Failed(p.clone(), g, Error::Empty, Stage::Screen),
    );
    assert_eq!(v.slot().unwrap().error, Some(Error::Empty));
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Go(Go::Last), &mut s, false);
    let _ = v.update(Msg::Go(Go::First), &mut s, false);
    let slot = v.slot().unwrap();
    assert!(slot.error.is_none(), "the card is not permanent");
    assert!(slot.ticket.is_some(), "read again");
}

#[test]
fn breaker9_a_result_in_flight_at_the_cancel_is_dropped() {
    let _one = serial();
    let mut v = shown(10, 0);
    let p = PathBuf::from("/p/0.jpg");
    let g = generation(&v, &p);
    // it leaves the window while its full level is decoding
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Go(Go::Last), &mut s, false);
    feed(
        &mut v,
        Done::Level {
            path: p.clone(),
            generation: g,
            level: lvl(Stage::Full, 4000, 3000),
            alpha: None,
            histogram: None,
        },
    );
    let kept = v.images.peek(&p).expect("kept for going back");
    assert_eq!(kept.level.as_ref().unwrap().stage, Stage::Screen, "dropped");
}

#[test]
fn s6_the_full_level_gives_way_to_the_screen_level_when_not_current() {
    let _one = serial();
    let mut v = shown(3, 0);
    let p = PathBuf::from("/p/0.jpg");
    let g = generation(&v, &p);
    v.allocated(&p, g, lvl(Stage::Full, 4000, 3000));
    assert_eq!(v.slot().unwrap().level.as_ref().unwrap().stage, Stage::Full);
    let _ = v.update(Msg::Go(Go::Next), &mut settings::Viewer::default(), false);
    let back = v.images.peek(&p).unwrap();
    assert_eq!(back.level.as_ref().unwrap().stage, Stage::Screen);
    assert_eq!(
        back.bytes(),
        40 * 30 * 4,
        "the full level's pixels are let go"
    );
}

#[test]
fn breaker4_no_full_decode_that_gives_the_screen_level_again() {
    let _one = serial();
    // a 20000 × 10000 PNG: the full level is 8192 wide; a screen level that wide is all
    let mut v = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    v.show_decoded(
        vec![PathBuf::from("/p/0.png")],
        0,
        Header {
            format: Format::Png,
            ..header(20_000, 10_000)
        },
        (8192, 4096, vec![0; 4]),
        None,
    );
    let _ = v.update(
        Msg::Key(Key::Actual),
        &mut settings::Viewer::default(),
        false,
    );
    assert!(!v.needs_full());
}

#[test]
fn ac_raw_2_zoom_past_preview_triggers_full_develop_and_cancel_on_navigate() {
    let _one = serial();
    let p0 = PathBuf::from("/p/DSC_0192.NEF");
    let p1 = PathBuf::from("/p/DSC_0193.NEF");
    let mut v = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    // Full 6000 × 4000 RAW, showing its 1600 × 1067 embedded JPEG preview (Stage::Screen)
    v.show_decoded(
        vec![p0.clone(), p1.clone()],
        0,
        Header {
            format: Format::Raw,
            ..header(6000, 4000)
        },
        (1600, 1067, vec![0; 1600 * 1067 * 4]),
        None,
    );
    // At fit (~20%): preview covers the stage, no full develop yet
    assert!(!v.needs_full());
    // Zoom to 100% (past the 1600/6000 = 26.7% preview resolution): triggers full develop on
    // the worker pool while the preview stays on screen
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Key(Key::Actual), &mut s, false);
    assert!(v.needs_full());
    let slot = v.slot().unwrap();
    assert!(slot.full_asked);
    let full_ticket = slot.full_ticket.clone().expect("full develop submitted");
    assert!(!full_ticket.cancelled());
    assert_eq!(
        slot.level.as_ref().unwrap().stage,
        Stage::Screen,
        "preview stays on screen while full develop runs"
    );
    // Navigating away cancels the in-flight full develop
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert!(
        full_ticket.cancelled(),
        "navigating away cancels full develop"
    );
    // Even when a RAW's embedded preview matches sensor dimensions (1000 × 1000), zooming past
    // 100% (to 200%) still triggers full RAW develop (Stage::Screen is JPEG preview, not Full).
    let mut v2 = Viewer {
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    v2.show_decoded(
        vec![p0],
        0,
        Header {
            format: Format::Raw,
            ..header(1000, 1000)
        },
        (1000, 1000, vec![0; 4]),
        None,
    );
    assert!(!v2.needs_full());
    let _ = v2.update(Msg::Key(Key::Double), &mut s, false);
    assert!(v2.needs_full());
}

#[test]
fn ac_raw_5_neighbour_without_preview_defers_until_current() {
    let _one = serial();
    let p0 = PathBuf::from("/p/0.jpg");
    let p1 = PathBuf::from("/p/1.dng");
    let mut v = Viewer {
        shown: true,
        files: vec![p0.clone(), p1.clone()],
        index: 0,
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    let _ = v.want();
    let g1 = generation(&v, &p1);
    // Neighbour open finishes with no preview -> Deferred
    feed(&mut v, Done::Deferred(p1.clone(), g1));
    let slot1 = v.images.peek(&p1).unwrap();
    assert!(slot1.ticket.is_none());
    assert!(slot1.preview_missing);
    // A viewport resize while p1 is still a neighbour does NOT re-submit p1
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Viewport(Size::new(1400.0, 900.0)), &mut s, false);
    assert!(
        v.images.peek(&p1).unwrap().ticket.is_none(),
        "neighbour without preview is not retried"
    );
    // Stepping to p1 makes it current (priority 0) -> now submitted for direct full develop
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert!(
        v.images.peek(&p1).unwrap().ticket.is_some(),
        "current preview-less RAW is submitted"
    );
}

#[test]
fn review_4_navigating_away_cancels_in_flight_previewless_raw_develop() {
    let _one = serial();
    let p0 = PathBuf::from("/p/0.dng");
    let p1 = PathBuf::from("/p/1.jpg");
    let mut v = Viewer {
        shown: true,
        files: vec![p0.clone(), p1.clone()],
        index: 0,
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    let _ = v.want();
    let g0 = generation(&v, &p0);
    // Header arrived for p0 (Format::Raw); direct full develop is now running on slot.ticket.
    feed(
        &mut v,
        Done::Header(
            p0.clone(),
            g0,
            Header {
                format: Format::Raw,
                ..header(6000, 4000)
            },
        ),
    );
    let develop_ticket = v
        .images
        .peek(&p0)
        .unwrap()
        .ticket
        .clone()
        .expect("in-flight open ticket");
    assert!(!develop_ticket.cancelled());
    // Navigate to p1: p0 becomes a -1 neighbour (still inside the ±2 window). Its in-flight
    // direct RAW develop ticket MUST be cancelled and any late Stage::Full result dropped.
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert!(
        develop_ticket.cancelled(),
        "navigating away must cancel in-flight preview-less RAW develop"
    );
    feed(
        &mut v,
        Done::Level {
            path: p0.clone(),
            generation: g0,
            level: lvl(Stage::Full, 6000, 4000),
            alpha: Some(false),
            histogram: None,
        },
    );
    assert!(
        v.images.peek(&p0).unwrap().level.is_none(),
        "late Stage::Full from cancelled develop must be dropped"
    );
}

#[test]
fn rereview_low_leave_full_does_not_cancel_non_raw_without_header() {
    let _one = serial();
    let p0 = PathBuf::from("/p/0.jpg");
    let p1 = PathBuf::from("/p/1.jpg");
    let mut v = Viewer {
        shown: true,
        files: vec![p0.clone(), p1.clone()],
        index: 0,
        viewport: Size::new(1280.0, 800.0),
        ..Viewer::default()
    };
    let _ = v.want();
    let jpg_ticket = v
        .images
        .peek(&p0)
        .unwrap()
        .ticket
        .clone()
        .expect("in-flight JPEG open");
    // Navigate to p1 BEFORE p0's header has arrived: p0 is a JPEG (not RAW) and is still in
    // the ±2 window, so its ticket must NOT be cancelled.
    let mut s = settings::Viewer::default();
    let _ = v.update(Msg::Go(Go::Next), &mut s, false);
    assert!(
        !jpg_ticket.cancelled(),
        "non-RAW open without header must keep running as a neighbour"
    );
}

// ---- first open (docs/specs/first-open.md) ----

fn cover(w: u32, h: u32) -> Cover {
    Cover {
        handle: lucidra_kit::upload::handle(w, h, vec![200; (w * h * 4) as usize]),
        w,
        h,
    }
}

/// `open_list` of `/no/such/0.jpg` … with `cover` (the files are never decoded: the pool's
/// jobs fail at once and their results are not read).
fn opened(cover: Option<Cover>) -> Viewer {
    let mut v = Viewer::default();
    let files = (0..3)
        .map(|i| PathBuf::from(format!("/no/such/{i}.jpg")))
        .collect();
    let _ = v.open_list(files, 1, Size::new(1280.0, 800.0), cover);
    v
}

/// AC-FO-1: the photo asked for is drawn from the first frame, as its grid thumbnail, before
/// any decode result; the neighbours have no cover.
#[test]
fn ac_fo_1_the_photo_opens_as_its_grid_thumbnail() {
    let _one = serial();
    let v = opened(Some(cover(320, 213)));
    let level = v.slot().and_then(|s| s.level.as_ref()).expect("a level");
    assert_eq!(
        (level.stage, level.width, level.height),
        (Stage::Thumb, 320, 213)
    );
    assert!(
        v.slot().unwrap().backdrop().is_some(),
        "the glass frosts it too"
    );
    let next = PathBuf::from("/no/such/2.jpg");
    assert!(v.images.peek(&next).is_some_and(|s| s.level.is_none()));
    // the photo's own levels replace it as they arrive, never the other way round
    let mut v = v;
    let p = v.current().cloned().unwrap();
    let g = generation(&v, &p);
    // (never by one with fewer pixels, AC-OL-5: the 160 px embedded preview waits for the screen
    // level)
    v.allocated(&p, g, lvl(Stage::Preview, 160, 120));
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Thumb
    );
    v.allocated(&p, g, lvl(Stage::Preview, 640, 427));
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Preview
    );
    // (a stale cover is not asked for again: it is not put over a level)
    v.put_cover(cover(8, 8));
    assert_eq!(
        v.slot().unwrap().level.as_ref().unwrap().stage,
        Stage::Preview
    );
}

/// AC-FO-1: without a thumbnail (not made yet) nothing is drawn but the stage, as before; a
/// failed decode over the cover shows the error card, not the thumbnail; Copy image never
/// copies the thumbnail.
#[test]
fn ac_fo_1_a_cover_is_never_taken_for_the_photo() {
    let _one = serial();
    assert!(opened(None).slot().unwrap().level.is_none());
    let mut v = opened(Some(cover(320, 213)));
    assert!(picture(&v).is_none(), "the thumbnail is not the picture");
    let p = v.current().cloned().unwrap();
    let g = generation(&v, &p);
    feed(
        &mut v,
        Done::Failed(p, g, Error::Damaged("x".into()), Stage::Screen),
    );
    assert_eq!(v.slot().unwrap().error, Some(Error::Damaged("x".into())));
}

/// AC-FO-1: a photo the view flipped is not covered by an unflipped thumbnail.
#[test]
fn ac_fo_1_a_flipped_photo_gets_no_cover() {
    let _one = serial();
    let mut v = Viewer::default();
    let p = PathBuf::from("/no/such/0.jpg");
    v.turns.insert(
        p.clone(),
        Turn {
            flip: true,
            ..Turn::default()
        },
    );
    let _ = v.open_list(vec![p], 0, Size::new(1280.0, 800.0), Some(cover(32, 32)));
    assert!(v.slot().unwrap().level.is_none());
}

#[test]
fn ac_hc_5_only_the_first_missing_decoder_card_carries_the_full_text_and_link() {
    use lucidra_media::image::heic::Missing;
    let _one = serial();
    let mut v = listed(3, 0);
    let (a, b, c) = (
        PathBuf::from("/p/0.jpg"),
        PathBuf::from("/p/1.jpg"),
        PathBuf::from("/p/2.jpg"),
    );
    let _ = v.want();
    // a prefetched neighbour fails first: it must not take the hint from the photo on screen
    let gb = generation(&v, &b);
    feed(
        &mut v,
        Done::Failed(
            b.clone(),
            gb,
            Error::NoDecoder(Missing::Codec),
            Stage::Screen,
        ),
    );
    assert!(
        v.decoder_hint.is_empty(),
        "the neighbour's failure claims nothing"
    );
    assert_eq!(v.current(), Some(&a));
    let g = generation(&v, &a);
    feed(
        &mut v,
        Done::Failed(
            a.clone(),
            g,
            Error::NoDecoder(Missing::Codec),
            Stage::Screen,
        ),
    );
    assert!(
        v.hint_here(Missing::Codec),
        "the card on screen says it all"
    );
    // the neighbour, once shown, is the short line
    let _ = v.update(Msg::Go(Go::Next), &mut settings::Viewer::default(), false);
    assert_eq!(v.current(), Some(&b));
    assert!(!v.hint_here(Missing::Codec));
    // another kind of failure is its own first card, with its own extension
    let gc = generation(&v, &c);
    let _ = v.update(Msg::Go(Go::Next), &mut settings::Viewer::default(), false);
    feed(
        &mut v,
        Done::Failed(
            c.clone(),
            gc,
            Error::NoDecoder(Missing::Hevc),
            Stage::Screen,
        ),
    );
    assert!(v.hint_here(Missing::Hevc));
    assert!(!v.hint_here(Missing::Codec));
}

#[test]
fn ac_uxf_1_pointer_activity_shows_the_pointer_and_the_controls_and_idle_hides_them() {
    let _one = serial();
    let mut s = settings::Viewer::default();
    for how in ["idle", "click", "zen key", "fullscreen idle", "slideshow"] {
        let mut v = shown(3, 1);
        let hide = |v: &mut Viewer, s: &mut settings::Viewer| {
            let later = Instant::now() + IDLE + Duration::from_millis(10);
            let _ = v.update(Msg::Beat(later), s, false);
        };
        match how {
            "idle" => hide(&mut v, &mut s),
            "click" => {
                let _ = v.update(Msg::Click, &mut s, false);
            }
            "zen key" => {
                let _ = v.update(Msg::Key(Key::Zen), &mut s, false);
            }
            "fullscreen idle" => {
                v.fullscreen = true;
                hide(&mut v, &mut s);
            }
            _ => {
                v.slideshow.active = true;
                v.slideshow.controls = true;
                hide(&mut v, &mut s);
            }
        }
        assert!(v.pointer_hidden(), "{how}: hidden with the controls");
        // (from where the mouse was: the click's own shake does not count, a real move does)
        let _ = v.update(Msg::Moved(Point::new(300.0, 200.0)), &mut s, false);
        let _ = v.update(Msg::Moved(Point::new(360.0, 200.0)), &mut s, false);
        assert!(!v.pointer_hidden(), "{how}: a move shows the pointer");
        if v.slideshow.active {
            assert!(v.slideshow.controls, "{how}: and the controls");
        } else {
            assert!(v.chrome && !v.zen, "{how}: and the controls");
        }
        hide(&mut v, &mut s);
        assert!(v.pointer_hidden(), "{how}: idle hides both again");
    }
}

#[test]
fn ac_zs_3_wheel_pinch_and_keys_all_snap_and_never_block() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(false);
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let at = Point::new(640.0, 400.0);

    // 1. Keys (+ / -): 20% -> + steps to 25% (6.25% from Fit, outside ±4%), next + snaps to Fit (26.7%),
    // dwell holds, after 120 ms -> Fill (32%).
    let mut v = shown(3, 0);
    v.clock = Some(t0);
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(0.20)), false);
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Scale(0.25));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Fit);
    v.clock = Some(ms(60));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Fit, "dwell holds under 120 ms");
    v.clock = Some(ms(120));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    v.clock = Some(ms(240));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Scale(0.33));

    // 2. Wheel notch out: 67% -> -1 -> 50% -> -1 (33% is within ±4% of Fill 32%) -> Fill, dwell, then Fit.
    v.clock = Some(ms(300));
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(0.67)), false);
    send(&mut v, Msg::Wheel { notches: -1.0, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Scale(0.50));
    send(&mut v, Msg::Wheel { notches: -1.0, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    v.clock = Some(ms(360));
    send(&mut v, Msg::Wheel { notches: -1.0, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    v.clock = Some(ms(420));
    send(&mut v, Msg::Wheel { notches: -1.0, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Fit);

    // 3. Continuous trackpad / pinch: snaps to Fill, direct (no glide), passes after 120 ms.
    v.clock = Some(ms(500));
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(0.34)), false);
    send(&mut v, Msg::Wheel { notches: -0.15, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    assert!(!v.gliding(), "continuous wheel/pinch stays direct");
    v.clock = Some(ms(550));
    send(&mut v, Msg::Wheel { notches: -0.15, at }, false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    v.clock = Some(ms(620));
    send(&mut v, Msg::Wheel { notches: -0.15, at }, false);
    assert!(matches!(v.view.mode, zoom::Mode::Scale(z) if z < 0.32));
}

#[test]
fn ac_zs_4_rtl_agnostic_and_zero_timers_when_idle() {
    let _one = serial();
    use crate::app::{Message, State};
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);
    let at = Point::new(400.0, 300.0);

    let run = |rtl: bool| {
        let mut v = shown(2, 0);
        v.clock = Some(t0);
        send(&mut v, Msg::Zoom(zoom::Mode::Scale(0.20)), rtl);
        send(&mut v, Msg::Wheel { notches: 0.9, at }, rtl);
        let first = v.view;
        v.clock = Some(ms(60));
        send(&mut v, Msg::Wheel { notches: 0.3, at }, rtl);
        let held = v.view;
        v.clock = Some(ms(120));
        send(&mut v, Msg::Wheel { notches: 0.3, at }, rtl);
        (first, held, v.view)
    };
    assert_eq!(run(false), run(true), "zoom snap is RTL-agnostic");

    // Idle after continuous snap: no frame clock / animating() is false.
    let mut app = State::new(settings::Settings::default());
    app.viewer.clock = Some(t0);
    app.viewer.viewport = Size::new(1280.0, 800.0);
    app.viewer.show_decoded(
        vec![PathBuf::from("/p/0.jpg")],
        0,
        header(4000, 3000),
        (40, 30, vec![128; 40 * 30 * 4]),
        None,
    );
    let _ = app.update(Message::Viewer(Msg::Zoom(zoom::Mode::Scale(0.34))));
    let _ = app.update(Message::Viewer(Msg::Wheel { notches: -0.15, at }));
    assert_eq!(app.viewer.view.mode, zoom::Mode::Fill);
    assert!(!app.viewer.gliding());
    assert!(!app.animating(), "no timers when idle during snap dwell");
}

#[test]
fn ac_zs_5_reduced_motion_snaps_instantly_with_no_glide() {
    let _one = serial();
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::glass::assume_hardware();
    lucidra_kit::motion::set_reduced(true);
    let t0 = Instant::now();
    let ms = |n: u64| t0 + Duration::from_millis(n);

    let mut v = shown(2, 0);
    v.clock = Some(t0);
    send(&mut v, Msg::Zoom(zoom::Mode::Scale(0.25)), false);
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Fit);
    assert!(!v.gliding() && v.drawn.is_none(), "reduced motion: instant");

    v.clock = Some(ms(60));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(
        v.view.mode,
        zoom::Mode::Fit,
        "dwell still holds under 120 ms"
    );

    v.clock = Some(ms(120));
    send(&mut v, Msg::Key(Key::ZoomIn), false);
    assert_eq!(v.view.mode, zoom::Mode::Fill);
    assert!(!v.gliding() && v.drawn.is_none(), "reduced motion: instant");

    lucidra_kit::motion::set_reduced(false);
}

/// Owner 2026-12-23 (as the Windows Photos app): over a zoomed photo the arrows move the photo; at
/// its edge, and over a fitted one, ← and → go to the next photo. One Esc leaves full screen even
/// with the controls hidden.
#[test]
fn owner_2026_12_23_arrows_move_a_zoomed_photo() {
    let _one = serial();
    let (mut v, mut s) = live(3);
    s.loop_ends = false;
    v.viewport = Size::new(400.0, 300.0);
    let at = v.index;
    let _ = v.update(Msg::Key(Key::Down), &mut s, false);
    assert_eq!(v.index, at, "fitted: ↓ does nothing");
    let image = v.turned().expect("a photo");
    let over = (400.0 / image.width).max(300.0 / image.height) * 2.0;
    v.view.mode = zoom::Mode::Scale(over);
    let _ = v.update(Msg::Key(Key::Right), &mut s, false);
    assert!(v.view.pan.x < 0.0 && v.index == at, "zoomed: → moves it");
    let _ = v.update(Msg::Key(Key::Down), &mut s, false);
    assert!(v.view.pan.y < 0.0);
    for _ in 0..40 {
        if v.index != at {
            break;
        }
        let _ = v.update(Msg::Key(Key::Right), &mut s, false);
    }
    assert_eq!(v.index, at + 1, "at the edge it goes on");
    // Esc
    v.fullscreen = true;
    let _ = v.update(Msg::Key(Key::Zen), &mut s, false);
    let _ = v.escape(&mut s);
    assert!(!v.fullscreen && v.chrome && !v.zen);
}
