// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests for A-B loop and file loop inside `Video` with the fake engine
//! (`docs/specs/ab-loop.md`, AC-AB-1, AC-AB-3, AC-AB-4).

use std::path::PathBuf;

use iced::event::Status;
use iced::keyboard::{self, Key as IKey, Modifiers};
use iced::window;
use lucidra_core::settings::Settings;
use lucidra_player::VideoEvent;

use crate::video::abloop::{AbLoop, Action};
use crate::video::tests::{Fake, playing, send};
use crate::video::{Key, Msg, on_event};

fn calls(f: &Fake) -> Vec<String> {
    f.take()
        .into_iter()
        .filter(|c| !c.starts_with("sub-pos"))
        .collect()
}

fn press(ch: &str, mods: Modifiers) -> Option<Msg> {
    let ev = iced::Event::Keyboard(keyboard::Event::KeyPressed {
        key: IKey::Character(ch.into()),
        modified_key: IKey::Character(ch.into()),
        physical_key: keyboard::key::Physical::Unidentified(
            keyboard::key::NativeCode::Unidentified,
        ),
        location: keyboard::Location::Standard,
        modifiers: mods,
        text: None,
        repeat: false,
    });
    on_event(ev, Status::Ignored, window::Id::unique())
}

#[test]
fn ac_ab_1_and_3_on_event_maps_b_and_shift_l_and_keeps_plain_l_for_jump() {
    assert!(matches!(
        press("b", Modifiers::empty()),
        Some(Msg::Key(Key::AbLoop))
    ));
    assert!(matches!(
        press("L", Modifiers::SHIFT),
        Some(Msg::Key(Key::LoopFile))
    ));
    assert!(matches!(
        press("l", Modifiers::empty()),
        Some(Msg::Key(Key::Jump { forward: true }))
    ));
}

#[test]
fn ac_ab_1_key_b_cycles_ab_and_sends_mpv_properties() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("clip.mkv", 120.0, &mut s);

    // 1st press at 10s sets A (mpv not armed until B is also set)
    v.position = 10.0;
    let fx = send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert!(!fx.save, "A-B loop is per-session only");
    assert_eq!(v.abloop.a, Some(10.0));
    assert_eq!(v.abloop.b, None);
    assert!(calls(&fake).is_empty());

    // Equal position is ignored (no mpv call)
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, Some(10.0));
    assert_eq!(v.abloop.b, None);
    assert!(calls(&fake).is_empty());

    // 2nd press before A swaps A and B
    v.position = 4.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, Some(4.0));
    assert_eq!(v.abloop.b, Some(10.0));
    assert_eq!(calls(&fake), ["ab Some(4.0) Some(10.0)"]);

    // 3rd press clears both
    v.position = 8.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop, AbLoop::default());
    assert_eq!(calls(&fake), ["ab None None"]);

    // Chip click (ClearAb) clears A-only cleanly (mpv was not armed)
    v.position = 20.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    fake.take();
    send(&mut v, Msg::AbLoop(Action::ClearAb), &mut s);
    assert_eq!(v.abloop.a, None);
    assert!(calls(&fake).is_empty());
}

#[test]
fn ac_ab_3_loop_toggle_sends_loop_file_and_suppresses_ended() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("clip.mkv", 120.0, &mut s);

    let fx = send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    assert!(!fx.save, "loop-file is per-session only");
    assert!(v.abloop.loop_file);
    assert_eq!(calls(&fake), ["loop-file true"]);

    // With loop on, Ended never shows the end state / card
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(!v.ended, "end state must not show while loop_file is on");

    // Toggle off -> Ended behaves normally
    send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    assert!(!v.abloop.loop_file);
    assert_eq!(calls(&fake), ["loop-file false"]);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.ended);
}

#[test]
fn ac_ab_4_clean_state_on_open_close_error_and_resume_unaffected() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("a.mkv", 200.0, &mut s);

    // Set A, B, and loop-file, then advance past RESUME_FROM (30s)
    v.position = 10.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    v.position = 50.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    fake.take();

    // Opening another file clears A, B, loop on state & engine, while saving resume for a.mkv
    let (_, fx) = v.open(PathBuf::from("/films/b.mkv"), &mut s);
    assert!(fx.save, "resume position for a.mkv was saved");
    assert_eq!(v.abloop, AbLoop::default());
    assert_eq!(
        s.video.resume_at("/films/a.mkv"),
        Some(50.0),
        "resume is unaffected by A-B / loop"
    );
    let c = calls(&fake);
    assert!(c.contains(&"ab None None".to_string()), "{c:?}");
    assert!(c.contains(&"loop-file false".to_string()), "{c:?}");

    // On error: clears A, B, loop
    let (mut v, fake) = playing("c.mkv", 100.0, &mut s);
    v.position = 12.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    fake.take();
    send(
        &mut v,
        Msg::Engine(VideoEvent::Failed {
            path: PathBuf::from("/films/c.mkv"),
            message: "corrupt".into(),
        }),
        &mut s,
    );
    assert_eq!(v.abloop, AbLoop::default());
    let c = calls(&fake);
    assert!(c.contains(&"ab None None".to_string()), "{c:?}");
    assert!(c.contains(&"loop-file false".to_string()), "{c:?}");

    // On close: clears A, B, loop
    let (mut v, fake) = playing("d.mkv", 100.0, &mut s);
    v.position = 15.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    fake.take();
    let _ = v.close(&mut s);
    assert_eq!(v.abloop, AbLoop::default());
    let c = calls(&fake);
    assert!(c.contains(&"ab None None".to_string()), "{c:?}");
    assert!(c.contains(&"loop-file false".to_string()), "{c:?}");
}

#[test]
fn review_ab_3_a_only_does_not_arm_mpv_and_refuses_a_near_eof() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("clip.mkv", 100.0, &mut s);

    // Pressing B within the last 0.1 s (including on the end card where position == duration)
    // refuses to set A.
    v.position = 100.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, None, "must refuse A at duration");
    v.position = 99.95;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, None, "must refuse A within last 0.1 s");
    assert!(calls(&fake).is_empty());

    // Setting A only must NOT arm mpv's ab-loop-a yet (mpv would loop EOF back to A).
    v.position = 10.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, Some(10.0));
    assert_eq!(v.abloop.b, None);
    assert!(
        calls(&fake).is_empty(),
        "A-only must not arm mpv until B is also set"
    );

    // Setting B arms mpv with both A and B.
    v.position = 20.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(calls(&fake), ["ab Some(10.0) Some(20.0)"]);
}

#[test]
fn review_ab2_1_toggle_loop_while_ended_clears_ended_and_replays_from_zero() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("clip.mkv", 100.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.ended);
    fake.take();

    send(&mut v, Msg::Key(Key::LoopFile), &mut s);
    assert!(v.abloop.loop_file);
    assert!(!v.ended, "turning loop on while ended must clear ended");
    assert_eq!(v.position, 0.0);
    assert_eq!(
        calls(&fake),
        ["loop-file true", "seek 0 true", "pause false"]
    );
}

#[test]
fn review_ab2_2_arming_ab_while_ended_clears_ended_and_replays_from_a() {
    let mut s = Settings::default();
    let (mut v, fake) = playing("clip.mkv", 100.0, &mut s);
    // Set A at 40 s, then let the clip reach the end card (position = 100 s).
    v.position = 40.0;
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.ended && v.position == 100.0);
    fake.take();

    // Pressing B on the end card arms A..duration (40..100), clears ended, and replays from A.
    send(&mut v, Msg::Key(Key::AbLoop), &mut s);
    assert_eq!(v.abloop.a, Some(40.0));
    assert_eq!(v.abloop.b, Some(100.0));
    assert!(!v.ended, "arming A-B while ended must clear ended");
    assert_eq!(v.position, 40.0);
    assert_eq!(
        calls(&fake),
        ["ab Some(40.0) Some(100.0)", "seek 40 true", "pause false"]
    );
}
