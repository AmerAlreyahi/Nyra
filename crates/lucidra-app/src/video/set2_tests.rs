// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/settings-v02.md AC-SET2-6: Resume playback, Keep the screen awake and the preferred
//! subtitle and audio languages do what their rows say.
use super::tests::{Fake, send};
use super::*;
use lucidra_core::settings_v02::ResumeMode;

/// A film left at 600 s, opened with `mode`: the engine's calls and the Player.
fn opened(mode: ResumeMode) -> (Video, Vec<String>) {
    let mut s = Settings::default();
    s.video.resume_mode = mode;
    s.video.remember("/films/f.mkv", Some(600.0));
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open(PathBuf::from("/films/f.mkv"), &mut s);
    v.engine_ready(fake.clone(), &s);
    (v, fake.take())
}

#[test]
fn ac_set2_6_resume_ask_shows_the_card_paused() {
    let (v, calls) = opened(ResumeMode::Ask);
    assert!(v.resume.is_some());
    assert_eq!(calls[0], "load f.mkv 0 true");
}

#[test]
fn ac_set2_6_resume_always_starts_at_the_remembered_place_with_no_card() {
    let (v, calls) = opened(ResumeMode::Always);
    assert!(v.resume.is_none());
    assert_eq!(calls[0], "load f.mkv 600 false");
}

#[test]
fn ac_set2_6_resume_never_starts_at_zero_and_keeps_the_place() {
    let (v, calls) = opened(ResumeMode::Never);
    assert!(v.resume.is_none());
    assert_eq!(calls[0], "load f.mkv 0 false");
    // (the saved place is still there for the day it is Ask again)
    let mut s = Settings::default();
    s.video.remember("/films/f.mkv", Some(600.0));
    s.video.resume_mode = ResumeMode::Never;
    assert_eq!(s.video.resume_at("/films/f.mkv"), Some(600.0));
}

fn track(kind: TrackKind, id: i64, lang: &str) -> Track {
    Track {
        kind,
        id,
        title: None,
        lang: Some(lang.into()),
        codec: None,
        channels: None,
        external: false,
        file: None,
        selected: false,
    }
}

/// The calls the engine got when a film with these tracks loaded under `s`.
fn chosen(s: &mut Settings) -> Vec<String> {
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open(PathBuf::from("/films/f.mkv"), s);
    v.engine_ready(fake.clone(), s);
    let path = v.path.clone().unwrap();
    send(
        &mut v,
        Msg::Engine(VideoEvent::Loaded {
            path,
            duration: Some(100.0),
        }),
        s,
    );
    fake.take();
    let tracks = vec![
        track(TrackKind::Audio, 1, "jpn"),
        track(TrackKind::Audio, 2, "ger"),
        track(TrackKind::Subtitle, 1, "fra"),
        track(TrackKind::Subtitle, 2, "eng"),
        track(TrackKind::Subtitle, 3, "ger"),
    ];
    send(&mut v, Msg::Engine(VideoEvent::Tracks(tracks)), s);
    (fake.take().into_iter())
        .filter(|c| c.starts_with("sid") || c.starts_with("aid"))
        .collect()
}

#[test]
fn ac_set2_6_a_preferred_language_matches_any_code_form() {
    let mut s = Settings::default();
    s.video.subtitles = true;
    s.video.sub_lang = "deu".into(); // the track says `ger` (639-2/B)
    s.video.audio_lang = "deu".into();
    assert_eq!(chosen(&mut s), ["sid Some(3)", "aid Some(2)"]);
}

#[test]
fn ac_set2_6_automatic_subtitles_follow_the_app_language_else_the_first() {
    let mut s = Settings::default();
    s.video.subtitles = true;
    crate::i18n::set(crate::i18n::Lang::of("de"));
    let de = chosen(&mut s);
    crate::i18n::set(crate::i18n::Lang::of("tr"));
    let tr = chosen(&mut s);
    crate::i18n::set(crate::i18n::Lang::EN);
    let en = chosen(&mut s);
    assert_eq!(de, ["sid Some(3)"], "the app language's own track");
    assert_eq!(tr, ["sid Some(1)"], "no Turkish track: the first");
    assert_eq!(en, ["sid Some(2)"]);
    // Original audio (""): the film's own default is left alone
    assert!(!en.iter().any(|c| c.starts_with("aid")));
}
