// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::tests::{Fake, send, track};
use super::*;
use std::sync::Arc;

const LINK: &str = "https://example.org/coast.ts";

/// A link that plays, 100 s of it come; live unless told otherwise.
fn link(at: &str, live: bool) -> (Video, Arc<Fake>, Settings) {
    let mut s = Settings::default();
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open(at.into(), &mut s);
    v.engine_ready(fake.clone(), &s);
    let (path, duration) = (at.into(), Some(100.0));
    let loaded = VideoEvent::Loaded { path, duration };
    send(&mut v, Msg::Engine(loaded), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Paused(false)), &mut s);
    if live {
        send(&mut v, Msg::Engine(VideoEvent::Live), &mut s);
    }
    let picture = vec![track(TrackKind::Video, 1, true)];
    send(&mut v, Msg::Engine(VideoEvent::Tracks(picture)), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Position(90.0)), &mut s);
    fake.take();
    (v, fake, s)
}

fn begin(v: &mut Video, s: &mut Settings) {
    let at = Rec::At(LINK.into(), Some("/v/Nyra/coast.mkv".into()));
    send(v, Msg::Rec(at), s);
}

fn come(v: &mut Video, secs: f64, s: &mut Settings) {
    send(v, Msg::Engine(VideoEvent::Duration(secs)), s);
}

fn kept(cut: bool) -> Msg {
    Msg::Rec(Rec::Kept(Kept {
        path: "/v/Nyra/coast.mkv".into(),
        secs: 60,
        cut,
        empty: false,
        picture: None,
    }))
}

fn told(f: &Fake) -> Vec<String> {
    (f.take().into_iter())
        .filter(|c| c.starts_with("record"))
        .collect()
}

/// AC-RL-1: only a link without an end can be recorded; never a film, and never a page's video.
#[test]
fn ac_rl_1_only_a_live_link_is_recorded() {
    assert!(link(LINK, true).0.recordable());
    assert!(!link(LINK, false).0.recordable(), "a film on a server");
    let page = "https://www.youtube.com/watch?v=aqz-KE-bpKQ";
    assert!(!link(page, true).0.recordable());
    let (mut v, f, mut s) = link(LINK, false);
    send(&mut v, Msg::Key(Key::Record), &mut s);
    assert!(!v.rec.starting && told(&f).is_empty());
    // (the next film starts as one with an end)
    let (mut v, _, mut s) = link(LINK, true);
    let _ = v.open("/films/a.mkv".into(), &mut s);
    assert!(!v.rec.live);
}

/// AC-RL-2: it begins at the picture on screen, and its length is all that came since.
#[test]
fn ac_rl_2_it_counts_what_came() {
    let (mut v, f, mut s) = link(LINK, true);
    send(&mut v, Msg::Key(Key::Record), &mut s);
    assert!(v.rec.starting && v.rec.now().is_none(), "looks for a place");
    begin(&mut v, &mut s);
    assert_eq!(told(&f), ["record coast.mkv"]);
    come(&mut v, 130.0, &mut s);
    assert!((v.recorded_secs() - 40.0).abs() < 0.5);
    // a pause and a step back change nothing of it
    send(&mut v, Msg::PlayPause, &mut s);
    send(&mut v, Msg::Seek(20.0), &mut s);
    come(&mut v, 150.0, &mut s);
    assert!((v.recorded_secs() - 60.0).abs() < 0.5);
    assert!(told(&f).is_empty());
    let weighed = Rec::Weigh("/v/Nyra/coast.mkv".into(), 5 << 20);
    send(&mut v, Msg::Rec(weighed), &mut s);
    assert_eq!(v.rec.now().unwrap().bytes, 5 << 20);
}

/// AC-RL-3: the button ends it, and a note says where it is, for a moment.
#[test]
fn ac_rl_3_the_button_ends_it() {
    let (mut v, f, mut s) = link(LINK, true);
    begin(&mut v, &mut s);
    told(&f);
    send(&mut v, Msg::Rec(Rec::Toggle), &mut s);
    assert_eq!(told(&f), ["record-stop"]);
    assert!(v.rec.now().is_none(), "the button is a record button again");
    send(&mut v, Msg::Engine(VideoEvent::Recorded(Ok(()))), &mut s);
    assert!(v.rec.now.is_none());
    send(&mut v, kept(false), &mut s);
    let wrote = v.saved.as_ref().unwrap().what;
    assert_eq!(
        wrote,
        tune::Wrote::Recording {
            secs: 60,
            cut: false
        }
    );
    // in the floating player the app says it
    v.saved = None;
    v.mini = true;
    let fx = send(&mut v, kept(true), &mut s);
    assert!(v.saved.is_none() && matches!(fx.wrote, Some(Ok(_))));
}

/// AC-RL-4: the link's end ends it by itself.
#[test]
fn ac_rl_4_the_end_of_the_link_keeps_it() {
    for broken in [false, true] {
        let (mut v, f, mut s) = link(LINK, true);
        begin(&mut v, &mut s);
        told(&f);
        let (path, message) = (LINK.into(), "gone".into());
        let end = match broken {
            false => VideoEvent::Ended,
            true => VideoEvent::Failed { path, message },
        };
        send(&mut v, Msg::Engine(end), &mut s);
        assert_eq!(told(&f), ["record-stop"]);
        assert!(!v.rec.now.as_ref().unwrap().asked, "nobody stopped it");
    }
}

/// AC-RL-5: closing the Player, or another film, asks nothing and says what was kept.
#[test]
fn ac_rl_5_leaving_keeps_it() {
    let (mut v, _, mut s) = link(LINK, true);
    begin(&mut v, &mut s);
    come(&mut v, 150.0, &mut s);
    let fx = send(&mut v, Msg::Close, &mut s);
    let Some(Ok((tune::Wrote::Recording { secs, .. }, _))) = fx.wrote else {
        panic!("{:?}", fx.wrote);
    };
    assert!((59..=61).contains(&secs));
    let (mut v, _, mut s) = link(LINK, true);
    begin(&mut v, &mut s);
    let _ = v.open("/films/a.mkv".into(), &mut s);
    assert!(v.saved.is_some() && v.rec.now.is_none());
    // the engine's answer for the earlier film is not one of this film's
    v.saved = None;
    send(&mut v, Msg::Engine(VideoEvent::Recorded(Ok(()))), &mut s);
    assert!(v.saved.is_none());
    // a place found too late is not used
    begin(&mut v, &mut s);
    assert!(v.rec.now.is_none());
}

/// AC-RL-6: no folder, or nothing in the file: said, and no more.
#[test]
fn ac_rl_6_nothing_written_is_said() {
    let (mut v, f, mut s) = link(LINK, true);
    send(&mut v, Msg::Rec(Rec::At(LINK.into(), None)), &mut s);
    assert_eq!(v.said.as_deref(), Some(crate::i18n::s().rl_failed));
    assert!(told(&f).is_empty() && v.rec.now.is_none());
}

/// AC-RL-7: a film goes beside the clips, a radio to Music, an MP3 one as an MP3; a taken name is numbered.
#[test]
fn ac_rl_7_places_and_names() {
    let (mut v, _, mut s) = link(LINK, true);
    s.video.clips = "/clips".into();
    let (folder, ending) = v.record_place(&s);
    assert_eq!((folder, ending), (Some("/clips".into()), "mkv"));
    let mut sound = track(TrackKind::Audio, 1, true);
    sound.codec = Some("aac".into());
    v.tracks = vec![sound.clone()];
    assert_eq!(v.record_place(&s).1, "mka");
    sound.codec = Some("mp3".into());
    v.tracks = vec![sound];
    let (folder, ending) = v.record_place(&s);
    assert_eq!(ending, "mp3");
    assert!(folder.is_none_or(|f| f.ends_with("Nyra")));

    let dir = std::env::temp_dir().join(format!("nyra-rec-{}", std::process::id()));
    let folder = dir.join("Nyra");
    let first = free(&folder, "coast", "mkv").unwrap();
    assert!(first.ends_with("Nyra/coast.mkv"));
    std::fs::write(&first, b"x").unwrap();
    let second = free(&folder, "coast", "mkv").unwrap();
    assert!(second.ends_with("coast (2).mkv"));
    assert!(free(&folder, "", "mkv").unwrap().ends_with("Nyra.mkv"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A live link is wound to just before its newest picture: mpv ignores a place past it.
#[test]
fn a_live_link_is_wound_to_just_before_its_end() {
    let (mut v, f, mut s) = link(LINK, true);
    send(&mut v, Msg::Key(Key::End), &mut s);
    assert!(f.take().iter().any(|c| c.starts_with("seek 99")));
}
