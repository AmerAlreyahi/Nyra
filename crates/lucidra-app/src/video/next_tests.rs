// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/next-video.md: the previous / next video, the Up next card and its auto-play, the
//! resume card on going back, the narrow layout. (AC-NV-4's look and AC-NV-6's goldens are in
//! `tests/video.rs`.)
use super::playlist::{Entry, Playlist};
use super::tests::{Fake, playing, send};
use super::*;

fn entry(name: &str) -> Entry {
    Entry {
        path: PathBuf::from(format!("/films/{name}")),
        id: [name.len() as u8; 32],
        length: Some(1000.0),
        height: 1080,
    }
}

/// Three films in a folder, the middle one playing, on a fake engine.
fn trio(settings: &mut Settings) -> (Video, Arc<Fake>) {
    let (mut v, f) = playing("b.mkv", 1000.0, settings);
    v.list = Playlist {
        entries: vec![entry("a.mkv"), entry("b.mkv"), entry("c.mkv")],
        at: Some(1),
    };
    (v, f)
}

fn loads(f: &Fake) -> Vec<String> {
    f.take()
        .into_iter()
        .filter(|c| c.starts_with("load"))
        .collect()
}

fn key_event(c: &str, shift: bool) -> Option<Msg> {
    use iced::keyboard::{self, Key as K};
    let k = K::Character(c.into());
    let modifiers = match shift {
        true => keyboard::Modifiers::SHIFT,
        false => keyboard::Modifiers::empty(),
    };
    on_event(
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key: k.clone(),
            modified_key: k,
            physical_key: keyboard::key::Physical::Unidentified(
                keyboard::key::NativeCode::Unidentified,
            ),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
        iced::event::Status::Ignored,
        window::Id::unique(),
    )
}

/// The film reaches its end.
fn ends(v: &mut Video, s: &mut Settings) {
    send(v, Msg::Engine(VideoEvent::Ended), s);
}

/// AC-NV-1: N is the next video, P the previous, with Shift (as YouTube) or without (as VLC); each
/// opens that film of the folder.
#[test]
fn ac_nv_1_n_and_p_step_through_the_folder() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    assert!(matches!(
        key_event("n", false),
        Some(Msg::Key(Key::Step { forward: true }))
    ));
    assert!(matches!(
        key_event("n", true),
        Some(Msg::Key(Key::Step { forward: true }))
    ));
    assert!(matches!(
        key_event("p", false),
        Some(Msg::Key(Key::Step { forward: false }))
    ));
    send(&mut v, Msg::Key(Key::Step { forward: true }), &mut s);
    assert_eq!(loads(&f), ["load c.mkv 0 false"]);
    assert_eq!(v.title(), "c");
    // (2026-12-24: nothing moved it, so a second N opened the same film again)
    assert_eq!(
        v.list.at,
        Some(2),
        "the list is kept, and its place moves on"
    );
}

/// AC-NV-1: the buttons and keys do nothing at the ends of the folder (no repeat).
#[test]
fn ac_nv_1_nothing_before_the_first_or_after_the_last() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    v.list.at = Some(0);
    send(&mut v, Msg::Step(false), &mut s);
    assert!(loads(&f).is_empty() && v.title() == "b");
    v.list.at = Some(2);
    send(&mut v, Msg::Step(true), &mut s);
    assert!(loads(&f).is_empty() && v.title() == "b");
    // a film alone in its folder
    let (mut v, f) = playing("only.mkv", 100.0, &mut s);
    send(&mut v, Msg::Step(true), &mut s);
    send(&mut v, Msg::Step(false), &mut s);
    assert!(loads(&f).is_empty());
}

/// AC-CV-1: the next film never starts by itself while a part of this one is being chosen.
#[test]
fn ac_cv_1_no_next_film_while_cutting() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    v.frames.as_ref().unwrap().set_video(1920, 1080);
    v.tracks = vec![super::tests::track(TrackKind::Video, 1, true)];
    send(&mut v, Msg::Key(Key::Cut), &mut s);
    assert!(v.cutting());
    ends(&mut v, &mut s);
    assert!(v.next_card.is_none() && v.ended && v.cutting());
    assert!(loads(&f).is_empty());
}

/// AC-NV-2: at the end the card counts 5 s, then the next film starts.
#[test]
fn ac_nv_2_the_next_film_starts_after_the_card() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    assert!(v.next_card.is_none());
    ends(&mut v, &mut s);
    let since = v.next_card.expect("the card is up at the end");
    assert!(v.needs_beat());
    send(&mut v, Msg::Beat(since + Duration::from_secs(4)), &mut s);
    assert!(loads(&f).is_empty() && v.next_card.is_some(), "not yet");
    send(&mut v, Msg::Beat(since + NEXT_AFTER), &mut s);
    assert_eq!(loads(&f), ["load c.mkv 0 false"]);
    assert!(v.next_card.is_none() && v.title() == "c");
}

/// AC-NV-2: Play now starts it at once; Cancel and Esc stop the countdown (the film stays at its
/// end, the card gone, Esc does not also collapse the Player).
#[test]
fn ac_nv_2_play_now_cancel_and_esc() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    ends(&mut v, &mut s);
    send(&mut v, Msg::Step(true), &mut s);
    assert_eq!(loads(&f), ["load c.mkv 0 false"]);
    // Cancel
    let (mut v, f) = trio(&mut s);
    ends(&mut v, &mut s);
    let since = v.next_card.unwrap();
    send(&mut v, Msg::CancelNext, &mut s);
    assert!(v.next_card.is_none() && v.ended);
    send(&mut v, Msg::Beat(since + NEXT_AFTER * 2), &mut s);
    assert!(loads(&f).is_empty(), "cancelled: it never starts");
    // Esc, which counts as something the Player does first (the panel does not close on it)
    let (mut v, f) = trio(&mut s);
    ends(&mut v, &mut s);
    assert!(v.escape_inside());
    let _ = v.escape(&mut s);
    assert!(v.next_card.is_none() && !v.mini && loads(&f).is_empty());
    assert!(!v.escape_inside());
}

/// AC-NV-2: the last film of the folder ends and stops; so does a film on loop; and playing
/// the ended film again puts the card away.
#[test]
fn ac_nv_2_no_card_at_the_last_film_or_on_loop_and_replay_clears_it() {
    let mut s = Settings::default();
    let (mut v, _f) = trio(&mut s);
    v.list.at = Some(2);
    ends(&mut v, &mut s);
    assert!(v.next_card.is_none(), "nothing follows the last");
    let (mut v, _f) = trio(&mut s);
    v.abloop.loop_file = true;
    ends(&mut v, &mut s);
    assert!(v.next_card.is_none() && !v.ended);
    let (mut v, _f) = trio(&mut s);
    ends(&mut v, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Paused(false)), &mut s);
    assert!(v.next_card.is_none());
}

/// AC-NV-2: Settings › Player › "Play the next video automatically" off: the film stops at its
/// end (no card); turning it off while the card is up cancels it; it is remembered.
#[test]
fn ac_nv_2_the_setting_turns_auto_play_off() {
    let mut s = Settings::default();
    assert!(s.player.autoplay_next, "on by default");
    let (mut v, _f) = trio(&mut s);
    let fx = send(&mut v, Msg::AutoNext(false), &mut s);
    assert!(fx.save && !s.player.autoplay_next);
    ends(&mut v, &mut s);
    assert!(v.next_card.is_none() && v.ended);
    let mut s = Settings::default();
    let (mut v, _f) = trio(&mut s);
    ends(&mut v, &mut s);
    send(&mut v, Msg::AutoNext(false), &mut s);
    assert!(v.next_card.is_none());
}

/// AC-NV-3: going back to an earlier film shows the resume card as ever (AC-VIDEO-9).
#[test]
fn ac_nv_3_an_earlier_film_offers_to_resume() {
    let mut s = Settings::default();
    s.video.remember("/films/a.mkv", Some(600.0));
    let (mut v, f) = trio(&mut s);
    send(&mut v, Msg::Step(false), &mut s);
    assert_eq!(
        loads(&f),
        ["load a.mkv 0 true"],
        "paused at its first frame"
    );
    assert_eq!(v.resume.map(|r| r.at), Some(600.0));
    // the film left behind is remembered where it was left
    let (mut v, _f) = trio(&mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(300.0)), &mut s);
    send(&mut v, Msg::Step(true), &mut s);
    assert_eq!(s.video.resume_at("/films/b.mkv"), Some(300.0));
}

/// AC-NV-4: a row of Up next plays that film; the playing one's row does nothing more.
#[test]
fn ac_nv_4_a_click_on_a_row_plays_that_film() {
    let mut s = Settings::default();
    let (mut v, f) = trio(&mut s);
    send(&mut v, Msg::PlayAt(2), &mut s);
    assert_eq!(loads(&f), ["load c.mkv 0 false"]);
    send(&mut v, Msg::PlayAt(9), &mut s);
    assert!(
        loads(&f).is_empty(),
        "a row that is not there changes nothing"
    );
}

/// AC-NV-5: under 800 px the Player is narrow (the list a sheet, the bar folds); 800 is not.
#[test]
fn ac_nv_5_narrow_is_under_800() {
    let mut v = Video::default();
    for (w, narrow) in [
        (480.0, true),
        (799.0, true),
        (800.0, false),
        (1280.0, false),
    ] {
        v.viewport = Size::new(w, 600.0);
        assert_eq!(v.narrow(), narrow, "{w}");
    }
    assert_eq!(PLAYER_MIN, Size::new(480.0, 270.0));
}

/// AC-NV-1: the folder's list stays when the Player is collapsed into the card and back (a step
/// from the card keeps it a card).
#[test]
fn ac_nv_1_a_step_keeps_the_card_a_card() {
    let mut s = Settings::default();
    let (mut v, _f) = trio(&mut s);
    send(&mut v, Msg::Collapse, &mut s);
    send(&mut v, Msg::Step(true), &mut s);
    assert!(v.mini && v.shown && v.title() == "c");
}
