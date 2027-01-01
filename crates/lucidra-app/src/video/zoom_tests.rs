// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/video-zoom.md: AC-VZ-1 Ctrl + wheel, AC-VZ-2 keys, AC-VZ-4 how it works, AC-VZ-6 sizes.
use super::tests::{Fake, playing, send};
use super::zoom::{self, MAX, Pose};
use super::*;
use iced::mouse::ScrollDelta;

const STAGE: Size = Size::new(1280.0, 800.0);

/// A playing 1600 × 900 film in the 1280 × 800 stage (its picture 1280 × 720), motion reduced
/// (a step lands at once).
fn film() -> (Video, Arc<Fake>, Settings) {
    lucidra_kit::motion::set_reduced(true);
    let mut s = Settings::default();
    let (mut v, f) = playing("a.mkv", 100.0, &mut s);
    v.frames.as_ref().unwrap().set_video(1600, 900);
    send(&mut v, Msg::Viewport(STAGE), &mut s);
    f.take();
    (v, f, s)
}

fn key(v: &mut Video, s: &mut Settings, k: Key) {
    send(v, Msg::Key(k), s);
}

fn wheel(v: &mut Video, s: &mut Settings, y: f32) {
    send(v, Msg::Wheel(ScrollDelta::Lines { x: 0.0, y }), s);
}

fn wheel_px(v: &mut Video, s: &mut Settings, y: f32) {
    send(v, Msg::Wheel(ScrollDelta::Pixels { x: 0.0, y }), s);
}

fn at(v: &mut Video, s: &mut Settings, x: f32, y: f32) {
    send(v, Msg::Moved(Point::new(x, y)), s);
}

fn ctrl(v: &mut Video, s: &mut Settings, on: bool) {
    let m = if on {
        iced::keyboard::Modifiers::CTRL
    } else {
        iced::keyboard::Modifiers::empty()
    };
    send(v, Msg::Modifiers(m), s);
}

/// AC-VZ-1: Ctrl + wheel zooms about the pointer with no mode, and changes neither the volume nor
/// the position; the plain wheel is the volume and never the zoom; Ctrl+Shift+wheel seeks 1 s.
#[test]
fn ac_vz_1_ctrl_wheel_zooms_plain_wheel_is_the_volume() {
    let (mut v, f, mut s) = film();
    s.player.volume = 50;
    v.position = 40.0;
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 55, "plain: the volume");
    assert!(!v.zoomed(), "plain: never the zoom");
    f.take();
    ctrl(&mut v, &mut s, true);
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 55, "Ctrl: the volume is untouched");
    assert!(v.zoomed());
    assert!((v.zoom.target().z - 1.1).abs() < 1e-5, "x1.1 a notch");
    let told = f.take();
    assert!(
        told.iter().any(|c| c.starts_with("view Fit 1.100")),
        "{told:?}"
    );
    assert!(!told.iter().any(|c| c.starts_with("seek")), "{told:?}");
    assert_eq!(v.position, 40.0);
    // a touchpad's pixels are proportional (half a notch: x1.1^0.5)
    wheel_px(&mut v, &mut s, 20.0);
    assert!((v.zoom.target().z - 1.1 * 1.1f32.sqrt()).abs() < 1e-4);
    // Ctrl+Shift: the fine seek, no zoom
    let z = v.zoom.target().z;
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::CTRL | iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    f.take();
    wheel(&mut v, &mut s, 1.0);
    assert!(f.take().contains(&"seek 41 true".to_string()));
    assert_eq!(v.zoom.target().z, z);
    // Shift: 5 s
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    wheel(&mut v, &mut s, 1.0);
    assert!(f.take().contains(&"seek 46 true".to_string()));
    assert_eq!(v.zoom.target().z, z);
    // released: the volume again
    ctrl(&mut v, &mut s, false);
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 60);
    assert_eq!(v.zoom.target().z, z);
}

/// AC-VZ-1: wheel-down from 200 % reaches 100 % (fit, centred) and stops there.
#[test]
fn ac_vz_1_wheel_down_from_200_reaches_fit_and_stops() {
    let (mut v, _f, mut s) = film();
    ctrl(&mut v, &mut s, true);
    at(&mut v, &mut s, 900.0, 300.0);
    for _ in 0..8 {
        wheel(&mut v, &mut s, 1.0);
    }
    let z = v.zoom.target().z;
    assert!(z > 2.0 && z < 2.3, "{z}");
    for _ in 0..30 {
        wheel(&mut v, &mut s, -1.0);
    }
    assert_eq!(v.zoom.target(), Pose::REST, "fit, the pan reset");
    wheel(&mut v, &mut s, -5.0);
    assert_eq!(v.zoom.target(), Pose::REST, "stops at fit");
    wheel(&mut v, &mut s, 500.0);
    assert_eq!(v.zoom.target().z, MAX, "stops at 800 %");
}

/// The root cause of the owner's report (2026-12-15): holding Z sent key repeats, each of which
/// toggled the old zoom mode, so it was on or off by luck and the wheel fell through to the
/// volume. There is no Z mode now; a held Z does nothing in the Player.
#[test]
fn ac_vz_1_a_held_z_does_nothing_and_the_wheel_stays_the_volume() {
    let (mut v, _f, mut s) = film();
    s.player.volume = 50;
    let press = |repeat| {
        iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
            key: iced::keyboard::Key::Character("z".into()),
            modified_key: iced::keyboard::Key::Character("z".into()),
            physical_key: iced::keyboard::key::Physical::Unidentified(
                iced::keyboard::key::NativeCode::Unidentified,
            ),
            location: iced::keyboard::Location::Standard,
            modifiers: iced::keyboard::Modifiers::empty(),
            text: None,
            repeat,
        })
    };
    for i in 0..6 {
        let m = on_event(
            press(i > 0),
            iced::event::Status::Ignored,
            window::Id::unique(),
        );
        assert!(m.is_none(), "Z is not a Player key");
    }
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 55);
    assert!(!v.zoomed());
}

/// AC-VZ-3: one toast at a time: a volume note replaces the zoom pill, and zooming replaces the
/// volume note.
#[test]
fn ac_vz_3_toasts_never_stack() {
    let (mut v, _f, mut s) = film();
    let shown = |v: &Video| (v.volume_note.is_some(), v.zoom_pill_shown());
    ctrl(&mut v, &mut s, true);
    wheel(&mut v, &mut s, 3.0);
    assert_eq!(shown(&v), (false, true), "the zoom pill");
    ctrl(&mut v, &mut s, false);
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(shown(&v), (true, false), "the volume note replaced it");
    ctrl(&mut v, &mut s, true);
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(shown(&v), (false, true), "and back");
}

/// AC-VZ-1: a double click on a zoomed picture goes back to fit (not full screen); unzoomed it
/// is still full screen.
#[test]
fn ac_vz_1_double_click_resets_a_zoomed_picture() {
    let (mut v, _f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    for _ in 0..2 {
        send(&mut v, Msg::StagePress, &mut s);
        send(&mut v, Msg::StageRelease, &mut s);
    }
    assert_eq!(v.zoom.target(), Pose::REST);
    assert!(!v.fullscreen);
    for _ in 0..2 {
        send(&mut v, Msg::StagePress, &mut s);
        send(&mut v, Msg::StageRelease, &mut s);
    }
    assert!(v.fullscreen, "not zoomed: full screen as before");
}

/// AC-VZ-1: the zoom keeps the point under the pointer still, 100 %–800 %, no gap at the edges.
#[test]
fn ac_vz_1_zoom_about_the_pointer_in_range_without_a_gap() {
    let (mut v, _f, mut s) = film();
    ctrl(&mut v, &mut s, true);
    // the pointer at the picture's top-left quarter
    at(&mut v, &mut s, 320.0, 300.0);
    wheel(&mut v, &mut s, 2.0);
    let p = v.zoom.target();
    assert!((p.z - 1.21).abs() < 1e-4);
    // the picture point under the pointer is where it was (inside the clamp here)
    let (px, py) = (320.0 - 640.0, 300.0 - 400.0);
    let (ux, uy) = ((px - 0.0) / 1.0, (py - 0.0) / 1.0);
    assert!((px - p.x - ux * p.z).abs() < 1e-2 && (py - p.y - uy * p.z).abs() < 1e-2);
    // far past the end: held at 800 %, never below 100 %
    wheel(&mut v, &mut s, 100.0);
    assert_eq!(v.zoom.target().z, MAX);
    wheel(&mut v, &mut s, -100.0);
    assert_eq!(v.zoom.target().z, 1.0);
    assert_eq!(v.zoom.target(), Pose::REST, "back at 100 %: centred");
}

/// AC-VZ-1: the steps are the ladder, up and down, and never leave 100 %–800 %.
#[test]
fn ac_vz_1_the_steps_are_a_ladder() {
    assert_eq!(zoom::step(1.0, 1), 1.25);
    assert_eq!(zoom::step(1.0, 3), 2.0);
    assert_eq!(zoom::step(2.0, -1), 1.5);
    assert_eq!(zoom::step(1.7, 1), 2.0, "from between rungs");
    assert_eq!(zoom::step(1.7, -1), 1.5);
    assert_eq!(zoom::step(8.0, 5), 8.0);
    assert_eq!(zoom::step(1.0, -5), 1.0);
    assert_eq!(zoom::step(1.0, i32::MIN), 1.0, "a hostile count");
}

/// AC-VZ-1: a drag pans, clamped so the picture never leaves an empty gap; a press without a
/// drag is a click (half of a double click), and a press that dragged is not.
#[test]
fn ac_vz_1_drag_pans_clamped_and_is_no_click() {
    let (mut v, f, mut s) = film();
    for _ in 0..3 {
        key(&mut v, &mut s, Key::Zoom(ZoomKey::In)); // 2.0
    }
    let z = v.zoom.target().z;
    at(&mut v, &mut s, 600.0, 400.0);
    f.take();
    send(&mut v, Msg::StagePress, &mut s);
    assert!(
        f.take().is_empty(),
        "zoomed: the press waits for its release"
    );
    at(&mut v, &mut s, 700.0, 420.0);
    let p = v.zoom.target();
    assert!(
        (p.x - 100.0).abs() < 1e-3 && (p.y - 20.0).abs() < 1e-3,
        "{p:?}"
    );
    send(&mut v, Msg::StageRelease, &mut s);
    assert!(v.last_press.is_none(), "a drag is no click");
    // far to the right and down: held at the clamp (picture 1280 × 720 at z)
    send(&mut v, Msg::StagePress, &mut s);
    at(&mut v, &mut s, 5000.0, 5000.0);
    let p = v.zoom.target();
    let (rx, ry) = ((1280.0 * z - 1280.0) / 2.0, (720.0 * z - 800.0) / 2.0);
    assert!(
        (p.x - rx).abs() < 1e-2 && (p.y - ry).abs() < 1e-2,
        "{p:?} {rx} {ry}"
    );
    at(&mut v, &mut s, -9000.0, -9000.0);
    let p = v.zoom.target();
    assert!((p.x + rx).abs() < 1e-2 && (p.y + ry).abs() < 1e-2);
    send(&mut v, Msg::StageRelease, &mut s);
    // a press and release in place is a click: it plays on, and a second one is back to fit
    f.take();
    send(&mut v, Msg::StagePress, &mut s);
    send(&mut v, Msg::StageRelease, &mut s);
    assert!(v.last_press.is_some() && v.zoomed());
    assert!(!f.take().iter().any(|c| c.starts_with("pause")));
}

/// AC-VZ-1: Esc leaves a zoom first (before a menu, fullscreen), back to 100 %.
#[test]
fn ac_vz_1_esc_leaves_a_zoom_first_and_returns_to_100() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    v.fullscreen = true;
    v.menu = Some(Menu::Audio);
    assert!(v.escape_inside());
    f.take();
    let _ = v.escape(&mut s);
    assert!(!v.zoomed());
    assert!(
        v.menu.is_some() && v.fullscreen,
        "the menu and fullscreen wait"
    );
    let _ = v.update(Msg::Key(Key::Zoom(ZoomKey::In)), &mut s); // (sync pushes the view)
    let _ = v.escape(&mut s);
    assert!(!v.zoomed());
    let _ = v.escape(&mut s);
    assert!(v.menu.is_none() && v.fullscreen, "then the menu, as before");
}

/// AC-VZ-2: Alt+= / Alt+− step, Alt+0 resets the free zoom only, Alt+arrows pan; all without
/// a mode, and the keys map from the events.
#[test]
fn ac_vz_2_alt_keys_zoom_reset_and_pan_with_no_mode() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    assert!(v.zoomed());
    assert!((v.zoom.target().z - 1.5).abs() < 1e-5);
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Pan(-1, 0)));
    assert!(
        (v.zoom.target().x + 128.0).abs() < 1e-3,
        "a tenth of the stage"
    );
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Out));
    assert!((v.zoom.target().z - 1.25).abs() < 1e-5);
    // Alt+0: the zoom only; the size stays
    send(&mut v, Msg::Size(VideoSize::Fill), &mut s);
    f.take();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Reset));
    assert_eq!(v.zoom.target(), Pose::REST);
    assert_eq!(v.size, VideoSize::Fill, "Alt+0 resets the free zoom only");
    // never below 100 %
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Out));
    assert_eq!(v.zoom.target().z, 1.0);
    // not zoomed: a pan does nothing
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Pan(1, 1)));
    assert_eq!(v.zoom.target(), Pose::REST);
}

#[test]
fn ac_vz_2_the_events_map_to_the_zoom_keys() {
    use iced::keyboard::{
        self, Key as K,
        key::{Code, Named, Physical},
    };
    let ev = |k: K, physical: Physical, m| {
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: physical,
            location: keyboard::Location::Standard,
            modifiers: m,
            text: None,
            repeat: false,
        })
    };
    let none = Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
    let map = |e| match on_event(e, iced::event::Status::Ignored, window::Id::unique()) {
        Some(Msg::Key(k)) => Some(k),
        _ => None,
    };
    let alt = keyboard::Modifiers::ALT;
    let plain = keyboard::Modifiers::empty();
    let z = |k| Some(Key::Zoom(k));
    assert_eq!(
        map(ev(K::Character("z".into()), none, plain)),
        None,
        "no Z mode"
    );
    assert_eq!(map(ev(K::Character("=".into()), none, alt)), z(ZoomKey::In));
    assert_eq!(
        map(ev(K::Character("-".into()), none, alt)),
        z(ZoomKey::Out)
    );
    assert_eq!(
        map(ev(K::Character("0".into()), none, alt)),
        z(ZoomKey::Reset)
    );
    // (a Mac's Option changes the character: the key's place says it)
    let odd = K::Character("≠".into());
    assert_eq!(
        map(ev(odd, Physical::Code(Code::Equal), alt)),
        z(ZoomKey::In)
    );
    assert_eq!(
        map(ev(K::Named(Named::ArrowLeft), none, alt)),
        z(ZoomKey::Pan(1, 0))
    );
    assert_eq!(
        map(ev(K::Named(Named::ArrowDown), none, alt)),
        z(ZoomKey::Pan(0, -1))
    );
    // plain ← still seeks; Alt+Shift does nothing
    assert!(matches!(
        map(ev(K::Named(Named::ArrowLeft), none, plain)),
        Some(Key::Seek { .. })
    ));
    assert_eq!(
        map(ev(
            K::Character("=".into()),
            none,
            alt | keyboard::Modifiers::SHIFT
        )),
        None
    );
    // bare, 0 is a place in the film (as YouTube has it), not a size
    assert_eq!(
        map(ev(K::Character("0".into()), none, plain)),
        Some(Key::Tenth(0))
    );
}

/// AC-VZ-4: the engine is told only when the view changes; a new film resets the zoom (and
/// tells the engine) but keeps the size preset; the floating card shows the plain picture.
#[test]
fn ac_vz_4_new_film_resets_zoom_and_the_card_is_plain() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    send(&mut v, Msg::Size(VideoSize::Fill), &mut s);
    let told = f.take();
    assert!(
        told.iter().any(|c| c.starts_with("view Fill 1.250")),
        "{told:?}"
    );
    // nothing changed: nothing is sent (idle costs the engine nothing)
    send(&mut v, Msg::Beat(Instant::now()), &mut s);
    send(&mut v, Msg::Viewport(STAGE), &mut s);
    assert!(!f.take().iter().any(|c| c.starts_with("view")));
    // the floating player's card: the plain picture, the choice kept for the expanded one
    send(&mut v, Msg::Collapse, &mut s);
    assert!(f.take().iter().any(|c| c.starts_with("view Fit 1.000")));
    send(&mut v, Msg::Expand, &mut s);
    assert!(f.take().iter().any(|c| c.starts_with("view Fill 1.250")));
    // a new film: 100 %, the size stays
    let _ = v.open(PathBuf::from("/films/b.mkv"), &mut s);
    assert!(!v.zoomed());
    assert_eq!(v.size, VideoSize::Fill);
    assert!(
        f.take()
            .iter()
            .any(|c| c.starts_with("view Fill 1.000 0.000 0.000"))
    );
}

/// AC-VZ-4: a zoom glide runs only while it moves, on the frame clock, and ends at its target.
#[test]
fn ac_vz_4_the_glide_asks_for_frames_only_while_it_moves() {
    lucidra_kit::motion::set_reduced(false);
    lucidra_kit::fade::set_cpu(false);
    let (mut v, _f, mut s) = film();
    lucidra_kit::motion::set_reduced(false);
    assert!(!v.zoom_gliding(), "idle: no clock");
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    assert!(v.zoom_gliding());
    let start = Instant::now();
    let mid = v.zoom.at(start + lucidra_kit::motion::ZOOM / 2);
    assert!(mid.z > 1.0 && mid.z < 1.25, "{mid:?}");
    // a plain ease: never past its end
    for ms in (0..=240).step_by(10) {
        let p = v.zoom.at(start + Duration::from_millis(ms));
        assert!(p.z >= 1.0 - 1e-4 && p.z <= 1.25 + 1e-4, "{ms}: {p:?}");
    }
    send(
        &mut v,
        Msg::Frame(start + Duration::from_millis(400)),
        &mut s,
    );
    assert!(!v.zoom_gliding(), "done: the clock is let go");
    assert!((v.zoom.at(start).z - 1.25).abs() < 1e-5);
}

/// The size of the picture that `view` draws, in the stage's px.
fn drawn(v: &Video, view: View) -> Size {
    let k = view.scale;
    let pic = v.picture_as(view.size);
    Size::new(pic.width * k.0 as f32, pic.height * k.1 as f32)
}

/// AC-VZ-7 (owner 2027-01-01): every change of size grows or shrinks from the picture as it is to the
/// new one, never past it, also when it turns half-way; then it rests on the preset itself, and the
/// clock is let go.
#[test]
fn ac_vz_7_a_new_size_glides_from_the_picture_as_it_is() {
    use VideoSize::*;
    lucidra_kit::fade::set_cpu(false);
    for turned in [0, 90] {
        for (from, to) in [
            (Fit, Fill),
            (Fill, Fit),
            (Fit, Stretch),
            (Stretch, Fill),
            (Fill, Actual),
            (Actual, Stretch),
            (Stretch, Fit),
        ] {
            let (mut v, f, mut s) = film();
            v.frames.as_ref().unwrap().set_rotate(turned);
            send(&mut v, Msg::Size(from), &mut s);
            lucidra_kit::motion::set_reduced(false);
            let (a, b) = (v.picture_as(from), v.picture_as(to));
            let start = Instant::now();
            send(&mut v, Msg::Size(to), &mut s);
            assert!(v.zoom_gliding(), "{from:?} {to:?}");
            let side = |v: &Video, now| {
                let view = v.view_at(now);
                // (mpv's axes are the stored film's)
                let (w, h) = match turned {
                    90 => (view.scale.1, view.scale.0),
                    _ => view.scale,
                };
                drawn(
                    v,
                    View {
                        scale: (w, h),
                        ..view
                    },
                )
            };
            let mut last = 0.0;
            for ms in (0..=320).step_by(16) {
                let now = start + Duration::from_millis(ms);
                let p = side(&v, now);
                let along = |x: f32, a: f32, b: f32| match (b - a).abs() > 1.0 {
                    true => Some((x - a) / (b - a)),
                    false => None,
                };
                let ks = [
                    along(p.width, a.width, b.width),
                    along(p.height, a.height, b.height),
                ];
                for k in ks.into_iter().flatten() {
                    assert!((-0.01..=1.01).contains(&k), "{from:?} {to:?} {ms}: {k}");
                    assert!(k >= last - 0.02, "{from:?} {to:?} {ms}: back to {k}");
                    assert!(k <= last + 0.2, "{from:?} {to:?} {ms}: {last} to {k}");
                    last = f32::max(last, k);
                }
            }
            assert!(last > 0.99, "{from:?} {to:?}: {last}");
            f.take();
            send(&mut v, Msg::Frame(start + Duration::from_secs(1)), &mut s);
            assert!(!v.zoom_gliding(), "there: the clock is let go");
            let told = f.take();
            assert!(
                told.iter()
                    .any(|c| c.replace("-0.000", "0.000")
                        == format!("view {to:?} 1.000 0.000 0.000")),
                "{told:?}"
            );
        }
    }
    // turned back half-way: from where it is
    let (mut v, _f, mut s) = film();
    lucidra_kit::motion::set_reduced(false);
    send(&mut v, Msg::Size(Fill), &mut s);
    std::thread::sleep(Duration::from_millis(120));
    let here = v.picture_at(Instant::now());
    send(&mut v, Msg::Size(Fit), &mut s);
    let then = v.picture_at(Instant::now());
    let (fit, fill) = (v.picture_as(Fit), v.picture_as(Fill));
    assert!(
        here.width > fit.width && here.width < fill.width,
        "{here:?}"
    );
    assert!((here.width - then.width).abs() < 12.0, "{here:?} {then:?}");
    // the window resized on the way: at once the new stage's
    send(&mut v, Msg::Viewport(Size::new(900.0, 500.0)), &mut s);
    assert!(!v.zoom_gliding());
    lucidra_kit::motion::set_reduced(true);
}

/// AC-VZ-7: the pan is held inside the picture all the way (no gap opens at the stage's edge), and
/// reduced motion, the CPU renderer and the floating card change size at once.
#[test]
fn ac_vz_7_no_gap_opens_on_the_way_and_reduced_motion_is_instant() {
    lucidra_kit::fade::set_cpu(false);
    let (mut v, _f, mut s) = film();
    send(&mut v, Msg::Size(VideoSize::Fill), &mut s);
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    for _ in 0..20 {
        key(&mut v, &mut s, Key::Zoom(ZoomKey::Pan(1, 1)));
    }
    lucidra_kit::motion::set_reduced(false);
    let start = Instant::now();
    send(&mut v, Msg::Size(VideoSize::Fit), &mut s);
    for ms in (0..=340).step_by(10) {
        let view = v.view_at(start + Duration::from_millis(ms));
        let pic = drawn(&v, view);
        for (side, pan, stage) in [
            (pic.width, view.pan.0, STAGE.width),
            (pic.height, view.pan.1, STAGE.height),
        ] {
            let whole = side * view.zoom as f32;
            let gap = (pan as f32 * whole).abs() - (whole - stage).max(0.0) / 2.0;
            assert!(gap < 0.5, "{ms}: {gap}");
        }
    }
    for cpu in [true, false] {
        let (mut v, _f, mut s) = film();
        lucidra_kit::motion::set_reduced(!cpu);
        lucidra_kit::fade::set_cpu(cpu);
        send(&mut v, Msg::Size(VideoSize::Fill), &mut s);
        assert!(!v.zoom_gliding());
        assert_eq!(v.view_at(Instant::now()).size, VideoSize::Fill);
    }
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(true);
}

/// AC-VZ-6: each size preset is told to the engine, renders at the stage (Fit and 100 % zoom as
/// before), and is kept across films.
#[test]
fn ac_vz_6_each_size_reaches_the_engine_and_stays() {
    let (mut v, f, mut s) = film();
    for (size, name) in [
        (VideoSize::Fill, "Fill"),
        (VideoSize::Stretch, "Stretch"),
        (VideoSize::Actual, "Actual"),
        (VideoSize::Fit, "Fit"),
    ] {
        send(&mut v, Msg::Size(size), &mut s);
        assert_eq!(v.size, size);
        assert!(
            f.take()
                .iter()
                .any(|c| c.starts_with(&format!("view {name} 1.000"))),
            "{name}"
        );
    }
    // the menu stays: the picture shows each choice behind it (docs/specs/player-features.md)
    v.menu = Some(Menu::VideoSize);
    send(&mut v, Msg::Size(VideoSize::Stretch), &mut s);
    assert!(v.menu == Some(Menu::VideoSize) && v.size == VideoSize::Stretch);
}

/// The picture of each preset in the stage (AC-VZ-6) and the zoom's clamp over it (AC-VZ-1).
#[test]
fn ac_vz_6_the_picture_of_each_size() {
    let video = (1600, 900);
    let near = |a: Size, w: f32, h: f32| (a.width - w).abs() < 0.5 && (a.height - h).abs() < 0.5;
    assert!(near(
        zoom::picture(VideoSize::Fit, video, STAGE, 1.0),
        1280.0,
        720.0
    ));
    // Fill covers the stage: the height 800 sets the scale, the width runs over
    assert!(near(
        zoom::picture(VideoSize::Fill, video, STAGE, 1.0),
        1422.2,
        800.0
    ));
    assert!(near(
        zoom::picture(VideoSize::Stretch, video, STAGE, 1.0),
        1280.0,
        800.0
    ));
    // 100 %: one video pixel per device pixel (at 2×, half the logical size)
    assert!(near(
        zoom::picture(VideoSize::Actual, video, STAGE, 1.0),
        1600.0,
        900.0
    ));
    assert!(near(
        zoom::picture(VideoSize::Actual, video, STAGE, 2.0),
        800.0,
        450.0
    ));
    // a picture smaller than the stage stays centred; the zoom's room is what it covers
    let small = Size::new(800.0, 450.0);
    let p = zoom::clamp(
        Pose {
            z: 1.0,
            x: 50.0,
            y: 50.0,
        },
        small,
        STAGE,
    );
    assert_eq!((p.x, p.y), (0.0, 0.0));
    let p = zoom::clamp(
        Pose {
            z: 2.0,
            x: 900.0,
            y: 0.0,
        },
        small,
        STAGE,
    );
    assert_eq!(p.x, 160.0, "(800 × 2 − 1280) / 2");
    // hostile numbers
    let p = zoom::clamp(
        Pose {
            z: f32::NAN,
            x: f32::INFINITY,
            y: f32::NAN,
        },
        small,
        STAGE,
    );
    assert_eq!(p, Pose::REST);
    assert_eq!(
        zoom::view(VideoSize::Fit, Pose::REST, Size::ZERO, 0).pan,
        (0.0, 0.0)
    );
}

/// AC-VZ-6: a zoom stays on top of the chosen size, and a new size re-clamps it.
#[test]
fn ac_vz_6_free_zoom_applies_on_top_of_the_size() {
    let (mut v, f, mut s) = film();
    send(&mut v, Msg::Size(VideoSize::Actual), &mut s);
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    let told = f.take();
    assert!(
        told.iter().any(|c| c.starts_with("view Actual 1.250")),
        "{told:?}"
    );
    // pan far: held inside the room of the 100 % picture (1600 × 900) at 1.25
    for _ in 0..30 {
        key(&mut v, &mut s, Key::Zoom(ZoomKey::Pan(-1, -1)));
    }
    let p = v.zoom.target();
    assert!((p.x + (1600.0 * 1.25 - 1280.0) / 2.0).abs() < 1e-2, "{p:?}");
    // back to Fit: the pan fits the smaller picture again
    send(&mut v, Msg::Size(VideoSize::Fit), &mut s);
    let p = v.zoom.target();
    assert!((p.x + (1280.0 * 1.25 - 1280.0) / 2.0).abs() < 1e-2, "{p:?}");
}

/// AC-VZ-4 (the merge's known gap): a film flagged as turned (an iPhone's portrait one, stored
/// sideways, shown a quarter turn clockwise) fits as shown, and a drag to the screen's right
/// pushes mpv's stored frame down, not right.
#[test]
fn ac_vz_4_zoom_pan_follows_a_turned_film() {
    let (mut v, f, mut s) = film();
    // stored 1600 x 900, flagged 90: shown 900 x 1600 (portrait) in the 1280 x 800 stage
    v.frames.as_ref().unwrap().set_rotate(90);
    assert!((v.picture().width - 450.0).abs() < 0.5 && (v.picture().height - 800.0).abs() < 0.5);
    for _ in 0..4 {
        key(&mut v, &mut s, Key::Zoom(ZoomKey::In)); // 2.0
    }
    f.take();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Pan(-1, 0))); // the picture 128 px to the left
    let told = f.take();
    let line = told.iter().find(|c| c.starts_with("view")).unwrap();
    let p: Vec<f64> = line
        .split(' ')
        .skip(3)
        .map(|n| n.parse().unwrap())
        .collect();
    assert_eq!(p[0], 0.0, "{line}: nothing along the stored width");
    assert!(
        p[1] > 0.0,
        "{line}: left on the screen is down in the stored frame"
    );
    // the pure turn for each quarter: right on the screen
    let at = Pose {
        z: 2.0,
        x: 10.0,
        y: 0.0,
    };
    let pic = Size::new(100.0, 200.0);
    let pan = |t| zoom::view(VideoSize::Fit, at, pic, t).pan;
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6;
    assert!(near(pan(0), (0.05, 0.0)));
    assert!(near(pan(1), (0.0, -0.05)), "(stored height 100)");
    assert!(near(pan(2), (-0.05, 0.0)));
    assert!(near(pan(3), (0.0, 0.05)));
}
