// SPDX-License-Identifier: GPL-3.0-or-later
//! The theme crossfade (`docs/specs/theme-crossfade.md`, AC-TCF-1..5 and 7): a new look shows the
//! old frame over the new UI and fades it out. Synthetic `Instant`s, no sleeps; the window's
//! picture is a stand-in the test hands in as the runtime would.
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::{Message, State};
use lucidra_app::look_fade::Shot;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::fade;

mod common;
use common::{catalog, gpu};

const MS: fn(u64) -> Duration = Duration::from_millis;

/// A 2 x 2 stand-in for the old frame.
fn picture() -> Shot {
    Shot::new(2, 2, vec![255u8; 16].into(), 1.0)
}

/// A window with a library, open (it has an id), settled at `t0`.
fn settled() -> (State, Instant) {
    gpu();
    let mut s = State::new(Settings::default());
    s.apply();
    s.window_size = Size::new(1280.0, 800.0);
    s.library.show(catalog(50));
    let _ = s.update(Message::Opened(iced::window::Id::unique()));
    let t0 = Instant::now();
    let _ = s.update(Message::Tick(t0));
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(3)));
    let t0 = s.now;
    assert!(!s.animating() && !s.look_fade.held());
    (s, t0)
}

/// Lights the other mode and returns the ask the change made.
fn change_mode(s: &mut State, at: Instant) -> Option<u64> {
    s.settings.appearance.mode = match s.theme().light {
        true => ThemeMode::Dark,
        false => ThemeMode::Light,
    };
    let _ = s.update(Message::Tick(at));
    s.look_fade.pending()
}

fn deliver(s: &mut State, ticket: u64, at: Instant) {
    let _ = s.update(Message::LookShot(ticket, picture(), at));
}

fn alpha(s: &State, at: Instant) -> f32 {
    s.look_fade.show(at).map_or(0.0, |(_, a)| a)
}

/// AC-TCF-1, AC-TCF-2: a change asks for the old frame once, it starts opaque and fades to
/// nothing, the picture is freed and the clock stops.
#[test]
fn ac_tcf_1_the_old_frame_fades_from_opaque_to_clear_and_is_freed() {
    let (mut s, t0) = settled();
    let t = t0 + MS(10);
    let ticket = change_mode(&mut s, t).expect("AC-TCF-2: asked once per change");
    assert!(!s.look_fade.held(), "nothing to draw until it arrives");
    deliver(&mut s, ticket, t + MS(2));
    assert!(
        s.look_fade.held() && s.animating(),
        "the clock runs while it fades"
    );
    assert!(
        alpha(&s, s.now) > 0.99,
        "starts opaque: {}",
        alpha(&s, s.now)
    );
    let mut last = 1.0;
    for ms in [40, 90, 140, 200] {
        let a = alpha(&s, s.now + MS(ms));
        assert!(a < last && a > 0.0, "{ms} ms: {a} after {last}");
        last = a;
    }
    // (the fade is not a spring: no overshoot, and over in about CROSSFADE_PACE)
    assert!(alpha(&s, s.now + MS(400)) == 0.0, "gone after the pace");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.look_fade.held(), "AC-TCF-2: freed after the fade");
    assert!(!s.animating(), "AC-TCF-7: the clock stops after");
    // no change, no ask: idle frames capture nothing
    for i in 1..5 {
        let _ = s.update(Message::Tick(s.now + MS(16 * i)));
        assert_eq!(
            s.look_fade.pending(),
            None,
            "AC-TCF-2: nothing asked when idle"
        );
    }
}

/// AC-TCF-1: a language change fades too; an unchanged look asks for nothing.
#[test]
fn ac_tcf_1_language_changes_fade_and_no_change_does_not() {
    let (mut s, t0) = settled();
    let _ = s.update(Message::Tick(t0 + MS(5)));
    assert_eq!(s.look_fade.pending(), None);
    s.settings.appearance.language = "ar".into();
    let _ = s.update(Message::Tick(t0 + MS(10)));
    assert!(s.look_fade.pending().is_some());
}

/// AC-TCF-3: a picture that arrives after 50 ms is not shown (no late jump back to the old
/// look); an answer to an older ask is ignored.
#[test]
fn ac_tcf_3_a_late_or_stale_picture_is_not_shown() {
    let (mut s, t0) = settled();
    let t = t0 + MS(10);
    let ticket = change_mode(&mut s, t).unwrap();
    deliver(
        &mut s,
        ticket,
        t + lucidra_kit::motion::CROSSFADE_LATE + MS(1),
    );
    assert!(!s.look_fade.held() && !s.animating(), "late: instant");
    let (mut s, t0) = settled();
    let ticket = change_mode(&mut s, t0 + MS(10)).unwrap();
    deliver(&mut s, ticket + 7, t0 + MS(12));
    assert!(!s.look_fade.held(), "stale: dropped");
    deliver(&mut s, ticket, t0 + MS(14));
    assert!(s.look_fade.held(), "the right ask still lands");
}

/// AC-TCF-3: a second change in the middle of a fade does not flash: what shows meanwhile is the
/// fade going on, and the new picture (which already holds what was shown) starts opaque.
#[test]
fn ac_tcf_3_a_second_change_mid_fade_does_not_flash() {
    let (mut s, t0) = settled();
    let t = t0 + MS(10);
    let ticket = change_mode(&mut s, t).unwrap();
    deliver(&mut s, ticket, t + MS(2));
    let mid = s.now + MS(120);
    let before = alpha(&s, mid);
    assert!(before > 0.0 && before < 0.9, "mid-fade: {before}");
    s.settings.appearance.language = "ar".into();
    let _ = s.update(Message::Tick(mid));
    let second = s.look_fade.pending().expect("asked again");
    assert!(
        alpha(&s, mid) <= before + 0.001,
        "until the picture arrives the old fade goes on: {} after {before}",
        alpha(&s, mid)
    );
    assert!(
        alpha(&s, mid + MS(10)) < before,
        "and it still fades, never jumps up"
    );
    deliver(&mut s, second, mid + MS(8));
    assert!(alpha(&s, s.now) > 0.99, "the new picture is what was shown");
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(2)));
    assert!(!s.look_fade.held() && !s.animating());
}

/// AC-TCF-4: the picture takes no click; what is under it works during the fade.
#[test]
fn ac_tcf_4_the_old_frame_is_inert() {
    let (mut s, t0) = settled();
    let size = s.window_size;
    let probe = |s: &State| -> Vec<(i32, i32, String)> {
        let mut hits = Vec::new();
        for y in (20..400).step_by(20) {
            for x in (20..400).step_by(20) {
                let m = lucidra_kit::testing::shot::click(
                    lucidra_app::view::view(s),
                    size,
                    iced::Point::new(x as f32, y as f32),
                );
                if !m.is_empty() {
                    hits.push((x, y, format!("{m:?}")));
                }
            }
        }
        // (the CPU renderer that clicks draw with says "no GPU" on this thread)
        gpu();
        hits
    };
    let rest = probe(&s);
    assert!(!rest.is_empty(), "the window has something to click");
    let ticket = change_mode(&mut s, t0 + MS(10)).unwrap();
    deliver(&mut s, ticket, t0 + MS(12));
    assert!(alpha(&s, s.now) > 0.9);
    let during = probe(&s);
    // (the theme differs, so compare where the clicks land, not their colours)
    let at = |v: &[(i32, i32, String)]| v.iter().map(|h| (h.0, h.1)).collect::<Vec<_>>();
    assert_eq!(
        at(&during),
        at(&rest),
        "clicks reach the UI under the picture"
    );
}

/// AC-TCF-5: reduced motion and the CPU renderer change the look at once, with no capture.
#[test]
fn ac_tcf_5_reduced_motion_and_the_cpu_renderer_are_instant() {
    let (mut s, t0) = settled();
    lucidra_kit::motion::set_reduced(true);
    assert_eq!(
        change_mode(&mut s, t0 + MS(10)),
        None,
        "reduced motion: no capture"
    );
    assert!(!s.look_fade.held() && !s.animating());
    lucidra_kit::motion::set_reduced(false);
    let (mut s, t0) = settled();
    fade::set_cpu(true);
    assert_eq!(
        change_mode(&mut s, t0 + MS(10)),
        None,
        "CPU renderer: no capture"
    );
    assert!(!s.look_fade.held() && !s.animating());
    fade::set_cpu(false);
}

/// AC-TCF-5: motion turned reduced while the picture was on its way: it is dropped.
#[test]
fn ac_tcf_5_reduced_while_waiting_drops_the_picture() {
    let (mut s, t0) = settled();
    let ticket = change_mode(&mut s, t0 + MS(10)).unwrap();
    lucidra_kit::motion::set_reduced(true);
    deliver(&mut s, ticket, t0 + MS(12));
    lucidra_kit::motion::set_reduced(false);
    assert!(!s.look_fade.held() && !s.animating());
}

/// The interface size changes the scale the window draws at, so the old frame cannot be taken
/// true: instant, and a picture on its way for an earlier change is dropped.
#[test]
fn ac_tcf_5_a_new_interface_size_is_instant() {
    use lucidra_core::scale::InterfaceSize;
    let (mut s, t0) = settled();
    let ticket = change_mode(&mut s, t0 + MS(10)).unwrap();
    let _ = s.update(Message::InterfaceSize(InterfaceSize::Percent(125)));
    assert_eq!(s.look_fade.pending(), None);
    let at = s.now + MS(1);
    deliver(&mut s, ticket, at);
    assert!(!s.look_fade.held());
}

/// No window yet: nothing to capture, instant.
#[test]
fn ac_tcf_5_without_a_window_there_is_no_capture() {
    gpu();
    let mut s = State::new(Settings::default());
    let t0 = Instant::now();
    let _ = s.update(Message::Tick(t0));
    assert_eq!(change_mode(&mut s, t0 + MS(10)), None);
}

/// AC-TCF-3: iced draws a picture of 2 MiB or more a frame or two late (a worker uploads it), so a
/// screen's picture is cut into strips below that, which together are the whole frame, without a
/// copy of it.
#[test]
fn ac_tcf_3_the_picture_is_cut_below_the_late_upload_size() {
    for (w, h, scale) in [
        (1280u32, 800u32, 1.0f32),
        (3840, 2160, 1.5),
        (7, 3, 1.0),
        (1, 1, 1.0),
    ] {
        let px: iced_runtime::core::Bytes = vec![9u8; (w * h * 4) as usize].into();
        let shot = Shot::new(w, h, px, scale);
        let strips: Vec<_> = shot.strips().collect();
        assert!(!strips.is_empty());
        let total: f32 = strips.iter().map(|(_, logical)| logical).sum();
        assert!((total - h as f32 / scale).abs() < 0.01, "{w}x{h}: {total}");
        for (_, logical) in &strips {
            assert!(
                (logical * scale * w as f32 * 4.0) < 2.0 * 1024.0 * 1024.0,
                "{w}x{h}: a strip of {logical} px is too big"
            );
        }
        assert_eq!(shot.bytes(), (w * h * 4) as usize);
    }
}
