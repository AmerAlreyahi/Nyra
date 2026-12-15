// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/video-zoom.md: AC-VZ-1 zoom mode, AC-VZ-2 keys, AC-VZ-4 how it works, AC-VZ-6 sizes.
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

fn at(v: &mut Video, s: &mut Settings, x: f32, y: f32) {
    send(v, Msg::Moved(Point::new(x, y)), s);
}

/// AC-VZ-1: Z toggles zoom mode; the wheel zooms only in it and is the volume otherwise (Shift
/// still seeks); Z again leaves and returns to 100 %.
#[test]
fn ac_vz_1_z_toggles_and_the_wheel_zooms_only_in_zoom_mode() {
    let (mut v, f, mut s) = film();
    s.player.volume = 50;
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 55, "off: the wheel is the volume");
    assert!(!v.zoomed());
    f.take();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    assert!(v.zoom_mode() && !v.zoomed(), "on, still 100 %");
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(
        s.player.volume, 55,
        "on: the wheel does not change the volume"
    );
    assert!(v.zoomed());
    assert!((v.zoom.target().z - 1.25).abs() < 1e-5);
    assert!(f.take().iter().any(|c| c.starts_with("view Fit 1.250")));
    // Shift+wheel still seeks
    v.position = 40.0;
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::SHIFT),
        &mut s,
    );
    wheel(&mut v, &mut s, 1.0);
    assert!(f.take().contains(&"seek 45 true".to_string()));
    send(
        &mut v,
        Msg::Modifiers(iced::keyboard::Modifiers::empty()),
        &mut s,
    );
    // Z again: off, 100 %, and the engine is told
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    assert!(!v.zoom_mode() && !v.zoomed());
    assert!(
        f.take()
            .iter()
            .any(|c| c.starts_with("view Fit 1.000 0.000 0.000"))
    );
    wheel(&mut v, &mut s, 1.0);
    assert_eq!(s.player.volume, 60, "off again: the volume");
}

/// AC-VZ-1: the zoom keeps the point under the pointer still, 100 %–800 %, no gap at the edges.
#[test]
fn ac_vz_1_zoom_about_the_pointer_in_range_without_a_gap() {
    let (mut v, _f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    // the pointer at the picture's top-left quarter
    at(&mut v, &mut s, 320.0, 200.0);
    wheel(&mut v, &mut s, 2.0);
    let p = v.zoom.target();
    assert!((p.z - 1.5).abs() < 1e-4);
    // the picture point under the pointer is where it was (inside the clamp here)
    let (px, py) = (320.0 - 640.0, 200.0 - 400.0);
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
/// drag is still the click (pause), and a press that dragged is not.
#[test]
fn ac_vz_1_drag_pans_clamped_and_a_click_still_pauses() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    wheel(&mut v, &mut s, 3.0); // 2.0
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
    assert!(
        !f.take().iter().any(|c| c.starts_with("pause")),
        "a drag is no click"
    );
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
    // a press and release in place is the click
    f.take();
    send(&mut v, Msg::StagePress, &mut s);
    send(&mut v, Msg::StageRelease, &mut s);
    assert!(
        f.take().iter().any(|c| c.starts_with("pause")),
        "a click toggles"
    );
}

/// AC-VZ-1: Esc leaves zoom mode first (before a menu, fullscreen), back to 100 %.
#[test]
fn ac_vz_1_esc_leaves_zoom_mode_first_and_returns_to_100() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    wheel(&mut v, &mut s, 2.0);
    v.fullscreen = true;
    v.menu = Some(Menu::Audio);
    assert!(v.escape_inside());
    f.take();
    let _ = v.escape(&mut s);
    assert!(!v.zoom_mode() && !v.zoomed());
    assert!(
        v.menu.is_some() && v.fullscreen,
        "the menu and fullscreen wait"
    );
    let _ = v.update(Msg::Key(Key::Zoom(ZoomKey::Mode)), &mut s); // (sync pushes the view)
    let _ = v.escape(&mut s);
    assert!(!v.zoom_mode());
    let _ = v.escape(&mut s);
    assert!(v.menu.is_none() && v.fullscreen, "then the menu, as before");
}

/// AC-VZ-2: Alt+= / Alt+− step, Alt+0 resets the free zoom only, Alt+arrows pan; all without
/// zoom mode, and the keys map from the events.
#[test]
fn ac_vz_2_alt_keys_zoom_reset_and_pan_without_zoom_mode() {
    let (mut v, f, mut s) = film();
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    key(&mut v, &mut s, Key::Zoom(ZoomKey::In));
    assert!(!v.zoom_mode() && v.zoomed());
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
        z(ZoomKey::Mode)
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
    // the size keys follow the Viewer: 0 Fit, Shift+0 Fill, 1 100 %
    let size = |k| Some(Key::Size(k));
    assert_eq!(
        map(ev(K::Character("0".into()), none, plain)),
        size(VideoSize::Fit)
    );
    assert_eq!(
        map(ev(
            K::Character(")".into()),
            none,
            keyboard::Modifiers::SHIFT
        )),
        size(VideoSize::Fill)
    );
    assert_eq!(
        map(ev(K::Character("1".into()), none, plain)),
        size(VideoSize::Actual)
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
    // a new film: 100 %, zoom mode off, the size stays
    key(&mut v, &mut s, Key::Zoom(ZoomKey::Mode));
    let _ = v.open(PathBuf::from("/films/b.mkv"), &mut s);
    assert!(!v.zoom_mode() && !v.zoomed());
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

/// AC-VZ-6: each size preset is told to the engine, renders at the stage (Fit and 100 % zoom as
/// before), and is kept across films.
#[test]
fn ac_vz_6_each_size_reaches_the_engine_and_stays() {
    let (mut v, f, mut s) = film();
    for (key, size, name) in [
        (Key::Size(VideoSize::Fill), VideoSize::Fill, "Fill"),
        (Key::Size(VideoSize::Stretch), VideoSize::Stretch, "Stretch"),
        (Key::Size(VideoSize::Actual), VideoSize::Actual, "Actual"),
        (Key::Size(VideoSize::Fit), VideoSize::Fit, "Fit"),
    ] {
        send(&mut v, Msg::Key(key), &mut s);
        assert_eq!(v.size, size);
        assert!(
            f.take()
                .iter()
                .any(|c| c.starts_with(&format!("view {name} 1.000"))),
            "{name}"
        );
    }
    // a menu choice closes its menu
    v.menu = Some(Menu::VideoSize);
    send(&mut v, Msg::Size(VideoSize::Stretch), &mut s);
    assert!(v.menu.is_none() && v.size == VideoSize::Stretch);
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
        zoom::view(VideoSize::Fit, Pose::REST, Size::ZERO).pan,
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
