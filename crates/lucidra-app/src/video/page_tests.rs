// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/youtube.md in the Player, on a fake engine: no helper runs here (a test's own program has none
//! beside it), its answers are the tests'. What is known is the process's, so every test has ids of its own.
use super::super::tests::{Fake, send};
use super::*;

fn page(id: &str) -> PathBuf {
    tube::video(id).into()
}

fn a_film(title: &str) -> Film {
    Film {
        title: title.into(),
        url: format!("https://r1.googlevideo.com/{title}"),
        sound: Some("https://r1.googlevideo.com/sound?clen=5".into()),
        agent: "UA".into(),
        chapters: vec![(0.0, Some("Start".into()))],
    }
}

fn row(id: &str, title: &str) -> Row {
    Row {
        id: id.into(),
        title: title.into(),
        length: Some(60.0),
    }
}

/// The Player on `path`, its engine there and waiting.
fn on(path: &Path, s: &mut Settings) -> (Video, Arc<Fake>) {
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open(path.into(), s);
    v.engine_ready(fake.clone(), s);
    (v, fake)
}

fn loads(f: &Fake) -> Vec<String> {
    let calls = f.take().into_iter();
    calls.filter(|c| c.starts_with("load")).collect()
}

fn found(v: &mut Video, path: &Path, title: &str, s: &mut Settings) {
    keep(path, a_film(title));
    send(v, Msg::Found(path.into(), Ok(())), s);
}

fn loaded(v: &mut Video, path: &Path, s: &mut Settings) {
    let e = VideoEvent::Loaded {
        path: path.into(),
        duration: Some(60.0),
    };
    send(v, Msg::Engine(e), s);
}

/// AC-YT-1, AC-YT-2: the engine is asked only once the addresses are found, from the link's own time; the title
/// and the chapters are the video's.
#[test]
fn ac_yt_1_the_engine_waits_for_the_addresses() {
    let mut s = Settings::default();
    let a = page("aaaaaaaaa01");
    let mut v = Video::default();
    let fake = Arc::new(Fake::default());
    let _ = v.open_at(a.clone(), Some(30.0), &mut s);
    assert_eq!(v.title(), "YouTube");
    v.engine_ready(fake.clone(), &s);
    assert!(loads(&fake).is_empty() && v.failure.is_none());
    found(&mut v, &a, "One", &mut s);
    assert_eq!(loads(&fake), ["load watch?v=aaaaaaaaa01 30 false"]);
    let p = addresses(&a).unwrap();
    assert!(matches!(p.picture, Source::Address(u) if u == "https://r1.googlevideo.com/One"));
    assert!(matches!(p.sound, Some(Source::Pieces(f, _)) if f.size() == 5));
    loaded(&mut v, &a, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::Chapters(vec![])), &mut s);
    assert_eq!((v.title().as_str(), v.chapters.len()), ("One", 1));
    // found before the engine is there: it takes the film when it comes
    let b = page("aaaaaaaaa02");
    let mut v = Video::default();
    let _ = v.open(b.clone(), &mut s);
    found(&mut v, &b, "Two", &mut s);
    v.engine_ready(fake.clone(), &s);
    assert_eq!(loads(&fake), ["load watch?v=aaaaaaaaa02 0 false"]);
}

/// AC-YT-5: what was looked for before is stopped, and its late answer changes nothing.
#[test]
fn ac_yt_5_another_film_or_a_close_stops_the_search() {
    let mut s = Settings::default();
    let a = page("aaaaaaaaa03");
    let (mut v, fake) = on(&a, &mut s);
    let stop = v.finding.as_ref().unwrap().stop.clone();
    let _ = v.open("/films/b.mkv".into(), &mut s);
    assert!(stop.load(Ordering::Relaxed));
    assert_eq!(loads(&fake), ["load b.mkv 0 false"]);
    found(&mut v, &a, "One", &mut s);
    assert!(loads(&fake).is_empty());
    let c = page("aaaaaaaaa04");
    let _ = v.open(c.clone(), &mut s);
    let stop = v.finding.as_ref().unwrap().stop.clone();
    let _ = v.close(&mut s);
    assert!(stop.load(Ordering::Relaxed));
    send(
        &mut v,
        Msg::Found(c, Err(Trouble::Gone("x".into()))),
        &mut s,
    );
    assert!(v.failure.is_none() && !v.shown);
}

/// AC-YT-3: a video in a playlist plays at once; its list follows it, and the next one is made ready.
#[test]
fn ac_yt_3_a_video_and_its_list() {
    let mut s = Settings::default();
    let (a, b) = (page("aaaaaaaaa05"), page("aaaaaaaaa06"));
    let (mut v, fake) = on(&a, &mut s);
    let of = tube::page("https://youtu.be/aaaaaaaaa05?list=PLab").unwrap();
    let _ = v.list_with(of, &s);
    found(&mut v, &a, "One", &mut s);
    loaded(&mut v, &a, &mut s);
    assert!(v.ahead.is_none());
    let rows = vec![row("aaaaaaaaa05", "One"), row("aaaaaaaaa06", "Two")];
    send(&mut v, Msg::Listed(a.clone(), Ok(rows)), &mut s);
    assert_eq!((v.list.at, v.list.entries.len()), (Some(0), 2));
    assert_eq!(playlist::title_of(&b), "Two");
    assert_eq!(v.ahead.as_ref().unwrap().path, b);
    fake.take();
    // stepped to before it is ready: the search under way is the one used
    let stop = v.ahead.as_ref().unwrap().stop.clone();
    send(&mut v, Msg::Step(true), &mut s);
    assert!(!stop.load(Ordering::Relaxed) && v.finding.as_ref().unwrap().path == b);
    assert!(
        fake.take().iter().any(|c| c == "stop"),
        "the film before does not play on"
    );
    found(&mut v, &b, "Two", &mut s);
    assert_eq!(loads(&fake), ["load watch?v=aaaaaaaaa06 0 false"]);
    // back: known already, so at once
    send(&mut v, Msg::Step(false), &mut s);
    assert_eq!(loads(&fake), ["load watch?v=aaaaaaaaa05 0 false"]);
    // a mix need not hold the video it was made from: it stands first
    let c = page("aaaaaaaaa07");
    let (mut v, _) = on(&c, &mut s);
    let _ = v.list_with(
        tube::page("https://youtu.be/aaaaaaaaa07?list=PLab").unwrap(),
        &s,
    );
    send(
        &mut v,
        Msg::Listed(c.clone(), Ok(vec![row("aaaaaaaaa06", "Two")])),
        &mut s,
    );
    assert_eq!((v.list.at, v.list.entries[0].path.clone()), (Some(0), c));
}

/// AC-YT-3: a playlist's own link opens its first video; one that is gone says so, and Retry asks again.
#[test]
fn ac_yt_3_a_playlist_alone() {
    let mut s = Settings::default();
    let l = PathBuf::from("https://www.youtube.com/playlist?list=PLpage");
    let (mut v, fake) = on(&l, &mut s);
    let e = Err(Trouble::Gone("This playlist does not exist".into()));
    send(&mut v, Msg::Listed(l.clone(), e), &mut s);
    assert!(v.failure.is_some());
    send(&mut v, Msg::Retry, &mut s);
    assert!(v.failure.is_none() && v.finding.is_some());
    let rows = vec![row("aaaaaaaaa08", "One"), row("aaaaaaaaa09", "Two")];
    send(&mut v, Msg::Listed(l, Ok(rows)), &mut s);
    let first = page("aaaaaaaaa08");
    assert_eq!((v.path.as_ref(), v.list.at), (Some(&first), Some(0)));
    assert!(loads(&fake).is_empty());
    found(&mut v, &first, "One", &mut s);
    assert_eq!(loads(&fake).len(), 1);
}

/// AC-YT-6, AC-YT-7, AC-YT-9: each trouble has its words on the card; addresses that stopped working are not
/// used again.
#[test]
fn ac_yt_6_the_cards_words() {
    let mut s = Settings::default();
    let w = crate::i18n::s();
    let a = page("aaaaaaaaa10");
    let x = || "x".to_string();
    for (t, says) in [
        (Trouble::Gone(x()), w.yt_gone),
        (Trouble::SignIn(x()), w.yt_sign_in),
        (Trouble::Offline(x()), w.yt_offline),
        (Trouble::Broken(x()), w.yt_changed),
        (Trouble::Missing, w.yt_missing),
    ] {
        let (mut v, _) = on(&a, &mut s);
        send(&mut v, Msg::Found(a.clone(), Err(t)), &mut s);
        let Some(Failure::Unplayable(why)) = &v.failure else {
            panic!("no card")
        };
        assert_eq!(hint(why, w), Some(says));
    }
    assert_eq!(hint("server: Gone", w), None);
    assert_eq!(hint("no colon", w), None);
    let (mut v, _) = on(&a, &mut s);
    found(&mut v, &a, "One", &mut s);
    let e = VideoEvent::Failed {
        path: a.clone(),
        message: "loading failed".into(),
    };
    send(&mut v, Msg::Engine(e), &mut s);
    assert!(v.failure.is_some() && !is_ready(&a));
    send(&mut v, Msg::Retry, &mut s);
    assert!(v.finding.is_some(), "looked for again");
}
