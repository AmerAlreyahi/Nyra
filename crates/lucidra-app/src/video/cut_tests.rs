// SPDX-License-Identifier: GPL-3.0-or-later
use std::time::Duration;

use super::super::tests::{Fake, playing, send, track};
use super::super::{Failure, Key};
use super::*;
use iced::futures::StreamExt;
use iced::futures::executor::block_on;

/// A 4K film of 90 minutes with sound and a subtitle, at 10:00.
fn film() -> (Video, Arc<Fake>, Settings) {
    let mut s = Settings::default();
    let (mut v, fake) = playing("The Coast Road.mkv", 5400.0, &mut s);
    v.frames.as_ref().unwrap().set_video(3840, 2160);
    v.tracks = vec![
        track(TrackKind::Video, 1, true),
        track(TrackKind::Audio, 1, false),
        track(TrackKind::Audio, 2, true),
        track(TrackKind::Subtitle, 1, false),
    ];
    send(&mut v, Msg::Seek(600.0), &mut s);
    fake.take();
    (v, fake, s)
}

fn press(v: &mut Video, key: Key, s: &mut Settings) -> Effects {
    send(v, Msg::Key(key), s)
}

fn cut(v: &mut Video, msg: Cut, s: &mut Settings) -> Effects {
    send(v, Msg::Cut(msg), s)
}

fn part(v: &Video) -> (f64, f64) {
    v.cut.open.as_ref().map(|p| (p.from, p.to)).unwrap()
}

/// Nothing is written: the place it would be at.
fn stand_in(
    job: &Job,
    folder: &Path,
    name: &str,
    cancelled: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(f64),
) -> Result<PathBuf, Fail> {
    progress(0.421);
    progress(0.424);
    progress(1.0);
    match cancelled() {
        true => Err(Fail::Cancelled),
        false => Ok(folder.join(format!("{name}.{}", job.kind.extension()))),
    }
}

/// AC-CV-1: X swaps the controls for the cutting bar and back; the film plays on, the bar stays.
#[test]
fn ac_cv_1_the_key_opens_and_closes_it() {
    let (mut v, fake, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    assert_eq!(part(&v), (600.0, 630.0), "30 s from here");
    let told = fake.take();
    assert!(told.iter().all(|c| c.starts_with("sub-pos")), "{told:?}");
    assert!(v.playing() && !v.may_hide());
    press(&mut v, Key::Cut, &mut s);
    assert!(!v.cutting() && v.playing());
    // (Esc: the page over it, then it)
    press(&mut v, Key::Cut, &mut s);
    send(&mut v, Msg::Menu(Menu::Copy), &mut s);
    let _ = v.escape(&mut s);
    assert!(v.cutting() && v.menu.is_none());
    let _ = v.escape(&mut s);
    assert!(!v.cutting());
    // (another menu, the small player, a film that fails: the controls are back)
    for out in [Msg::Menu(Menu::More), Msg::Collapse] {
        cut(&mut v, Cut::Toggle, &mut s);
        assert!(v.cutting());
        send(&mut v, out, &mut s);
        assert!(!v.cutting());
        send(&mut v, Msg::Expand, &mut s);
        send(&mut v, Msg::CloseMenu, &mut s);
    }
    cut(&mut v, Cut::Toggle, &mut s);
    v.failure = Some(Failure::Unplayable("x".into()));
    send(&mut v, Msg::CloseMenu, &mut s);
    assert!(!v.cutting());
}

/// AC-CV-1: the loop's part is the part; near the film's end it is the last 30 s; a short film is whole.
#[test]
fn ac_cv_1_what_a_fresh_cut_starts_with() {
    let (mut v, _, mut s) = film();
    (v.abloop.a, v.abloop.b) = (Some(100.0), Some(160.0));
    press(&mut v, Key::Cut, &mut s);
    assert_eq!(part(&v), (100.0, 160.0));
    let (mut v, _, mut s) = film();
    send(&mut v, Msg::Seek(5395.0), &mut s);
    press(&mut v, Key::Cut, &mut s);
    assert_eq!(part(&v), (5370.0, 5400.0));
    let mut s = Settings::default();
    let (mut v, _) = playing("short.mkv", 8.0, &mut s);
    v.tracks = vec![track(TrackKind::Video, 1, true)];
    press(&mut v, Key::Cut, &mut s);
    assert_eq!(part(&v), (0.0, 8.0));
    assert_eq!(v.cut.open.as_ref().unwrap().window, (0.0, 8.0));
}

/// AC-CV-1: a link is not cut, and it says why.
#[test]
fn ac_cv_1_a_link_is_not_cut() {
    let (mut v, _, mut s) = film();
    v.path = Some("https://example.com/live.m3u8".into());
    press(&mut v, Key::Cut, &mut s);
    assert!(!v.cutting() && v.said.is_some());
}

/// AC-CV-2: an end dragged shows its frame and never passes the other; let go, the pictures follow.
#[test]
fn ac_cv_2_drag_the_ends() {
    let (mut v, fake, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Touch(Touch::End(true, 650.0)), &mut s);
    assert_eq!(part(&v), (600.0, 650.0));
    assert!(!v.playing(), "the film stands at the frame");
    assert!(fake.take().iter().any(|c| c.starts_with("seek 650")));
    cut(&mut v, Cut::Touch(Touch::End(false, 700.0)), &mut s);
    assert_eq!(part(&v), (649.5, 650.0));
    let before = v.cut.open.as_ref().unwrap().window;
    cut(&mut v, Cut::Touch(Touch::Let), &mut s);
    let (a, z) = v.cut.open.as_ref().unwrap().window;
    assert_ne!((a, z), before);
    assert!(
        a <= 649.5 && z >= 650.0 && z - a >= 10.0,
        "never closer than 10 s"
    );
    // (the thin line: the pictures go there, the part stays)
    cut(&mut v, Cut::Touch(Touch::Far(3000.0)), &mut s);
    let (a, z) = v.cut.open.as_ref().unwrap().window;
    assert!(a < 3000.0 && z > 3000.0 && part(&v) == (649.5, 650.0));
    assert_eq!(v.position, 3000.0);
}

/// AC-CV-2: I and O set the ends where the film is; past the other end the part keeps its length. Outside the
/// cutting bar I is the small player as ever, O nothing.
#[test]
fn ac_cv_2_the_keys_i_and_o() {
    let (mut v, _, mut s) = film();
    press(&mut v, Key::CutEnd, &mut s);
    assert!(!v.mini && !v.cutting());
    press(&mut v, Key::Cut, &mut s);
    send(&mut v, Msg::Seek(610.0), &mut s);
    press(&mut v, Key::Mini, &mut s);
    assert!(!v.mini);
    assert_eq!(part(&v), (610.0, 630.0));
    send(&mut v, Msg::Seek(620.0), &mut s);
    press(&mut v, Key::CutEnd, &mut s);
    assert_eq!(part(&v), (610.0, 620.0));
    send(&mut v, Msg::Seek(700.0), &mut s);
    press(&mut v, Key::Mini, &mut s);
    assert_eq!(part(&v), (700.0, 710.0));
    send(&mut v, Msg::Seek(50.0), &mut s);
    press(&mut v, Key::CutEnd, &mut s);
    assert_eq!(part(&v), (40.0, 50.0));
}

/// AC-CV-2: a time is typed in place; Enter keeps it, Esc leaves it, another control keeps it.
#[test]
fn ac_cv_2_type_the_times() {
    let (mut v, _, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Type(End::Stop), &mut s);
    assert!(v.cut_typing());
    cut(&mut v, Cut::Typed("0:11:00x".into()), &mut s);
    cut(&mut v, Cut::Keep, &mut s);
    assert_eq!(part(&v), (600.0, 660.0));
    assert_eq!(v.position, 660.0, "the film shows it");
    cut(&mut v, Cut::Type(End::Start), &mut s);
    cut(&mut v, Cut::Typed("5".into()), &mut s);
    let _ = v.escape(&mut s);
    assert!(!v.cut_typing() && v.cutting() && part(&v) == (600.0, 660.0));
    cut(&mut v, Cut::Type(End::Start), &mut s);
    cut(&mut v, Cut::Typed("10:30".into()), &mut s);
    send(&mut v, Msg::PlayPause, &mut s);
    assert_eq!(part(&v), (630.0, 660.0));
    // (pressed and left as it was: the part of a second stays)
    v.cut.open.as_mut().unwrap().from = 630.4;
    cut(&mut v, Cut::Type(End::Start), &mut s);
    cut(&mut v, Cut::Keep, &mut s);
    assert_eq!(part(&v).0, 630.4);
}

/// AC-CV-4: what "Save a copy" offers is never larger than the film, with its size.
#[test]
fn ac_cv_4_the_choices_fit_the_film() {
    let (mut v, _, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    let film = v.path.clone().unwrap();
    cut(&mut v, Cut::Weighed(film, 54_000_000_000), &mut s);
    let rows = v.cut_choices(Tab::Video);
    let of = |rows: &[Choice]| rows.iter().map(|r| (r.kind, r.lines)).collect::<Vec<_>>();
    assert_eq!(
        of(&rows),
        [
            (Kind::Same, 2160),
            (Kind::Video { side: 1080 }, 1080),
            (Kind::Video { side: 720 }, 720)
        ]
    );
    assert_eq!(rows[0].bytes, Some(300_000_000.0), "30 s of 90 minutes");
    assert!(rows[1].bytes < rows[0].bytes && rows[2].bytes < rows[1].bytes);
    // (a wide film counts as the screen it fills; a small one is not made larger)
    let frames = v.frames.clone().unwrap();
    frames.set_video(3840, 1600);
    assert_eq!(
        of(&v.cut_choices(Tab::Video))[1],
        (Kind::Video { side: 800 }, 1080)
    );
    frames.set_video(1080, 1920);
    assert_eq!(
        of(&v.cut_choices(Tab::Video))[1],
        (Kind::Video { side: 1080 }, 1080)
    );
    frames.set_video(640, 360);
    let small = [(Kind::Same, 360), (Kind::Video { side: 360 }, 360)];
    assert_eq!(of(&v.cut_choices(Tab::Video)), small);
    // (a small file's copy is never said to be larger than it)
    let film = v.path.clone().unwrap();
    cut(&mut v, Cut::Weighed(film, 18_000_000), &mut s);
    let rows = v.cut_choices(Tab::Video);
    assert!(rows[1].bytes <= rows[0].bytes);
}

/// AC-CV-5, AC-CV-6: no sound, no Sound page; a GIF of more than 30 s can't be saved.
#[test]
fn ac_cv_5_and_6_the_pages() {
    let (mut v, _, mut s) = film();
    v.cut.maker = stand_in;
    press(&mut v, Key::Cut, &mut s);
    assert_eq!(v.cut_tabs(), [Tab::Video, Tab::Sound, Tab::Gif]);
    cut(&mut v, Cut::Tab(Tab::Gif), &mut s);
    assert!(!v.gif_too_long(), "30 s is allowed");
    cut(&mut v, Cut::Touch(Touch::End(true, 640.0)), &mut s);
    assert!(v.gif_too_long());
    cut(&mut v, Cut::Save, &mut s);
    assert!(v.cut.saving.is_none() && v.cutting());
    v.tracks = vec![track(TrackKind::Video, 1, true)];
    assert_eq!(v.cut_tabs(), [Tab::Video, Tab::Gif]);
    cut(&mut v, Cut::Tab(Tab::Sound), &mut s);
    assert_eq!(v.cut_tab(), Tab::Video);
}

/// AC-CV-7: the subtitles switch is there for a picture drawn anew, when the film has any.
#[test]
fn ac_cv_7_subtitles_only_where_they_can_be_drawn() {
    let (mut v, _, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    assert!(!v.cut_subs(), "the same quality keeps them as tracks");
    cut(&mut v, Cut::Pick(1), &mut s);
    assert!(v.cut_subs());
    cut(&mut v, Cut::Tab(Tab::Sound), &mut s);
    assert!(!v.cut_subs());
    cut(&mut v, Cut::Tab(Tab::Gif), &mut s);
    assert!(v.cut_subs());
    v.tracks.pop();
    assert!(!v.cut_subs());
}

/// AC-CV-8: the chip counts while the film plays on; the end is said, here or over the library; a stop says
/// nothing more.
#[test]
fn ac_cv_8_saving_and_its_end() {
    let (mut v, _, mut s) = film();
    v.cut.maker = stand_in;
    press(&mut v, Key::Cut, &mut s);
    send(&mut v, Msg::Menu(Menu::Copy), &mut s);
    cut(&mut v, Cut::Save, &mut s);
    assert!(!v.cutting() && v.menu.is_none() && v.playing());
    let id = v.cut.saving.as_ref().unwrap().id;
    cut(&mut v, Cut::Progress(id, 42), &mut s);
    assert_eq!(v.cut.saving.as_ref().unwrap().percent, 42);
    cut(&mut v, Cut::Progress(id + 999, 80), &mut s);
    assert_eq!(v.cut.saving.as_ref().unwrap().percent, 42, "not its own");
    // (one at a time)
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Save, &mut s);
    assert_eq!(v.cut.saving.as_ref().unwrap().id, id);
    press(&mut v, Key::Cut, &mut s);
    let out = PathBuf::from("/home/me/Videos/Nyra/a.mkv");
    let fx = cut(&mut v, Cut::Done(id, Ok(out.clone())), &mut s);
    let saved = v.saved.as_ref().unwrap();
    assert!(saved.what == tune::Wrote::Clip && saved.path == out && fx.wrote.is_none());
    assert!(v.cut.saving.is_none());

    // (stopped: its thread is told, its end finds nothing)
    v.saved = None;
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Save, &mut s);
    let (id, stop) = {
        let saving = v.cut.saving.as_ref().unwrap();
        (saving.id, saving.stop.clone())
    };
    cut(&mut v, Cut::Stop, &mut s);
    assert!(stop.load(Ordering::Relaxed) && v.cut.saving.is_none());
    cut(&mut v, Cut::Done(id, Err(Fail::Cancelled)), &mut s);
    assert!(v.saved.is_none());

    // (another film meanwhile, and the small player: the library says it)
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Save, &mut s);
    let _ = v.open("/films/b.mkv".into(), &mut s);
    let id = v.cut.saving.as_ref().expect("it goes on").id;
    send(&mut v, Msg::Collapse, &mut s);
    let fx = cut(&mut v, Cut::Done(id, Ok(out.clone())), &mut s);
    assert_eq!(fx.wrote, Some(Ok((tune::Wrote::Clip, out))));
}

/// AC-CV-8: a full disk and a copy that fails are said in words.
#[test]
fn ac_cv_8_failures_are_said() {
    let words = crate::i18n::s();
    for (e, said) in [
        (Fail::Disk, words.cv_disk),
        (Fail::NoEncoder, words.cv_failed),
    ] {
        let (mut v, _, mut s) = film();
        v.cut.maker = stand_in;
        press(&mut v, Key::Cut, &mut s);
        cut(&mut v, Cut::Save, &mut s);
        let id = v.cut.saving.as_ref().unwrap().id;
        cut(&mut v, Cut::Done(id, Err(e)), &mut s);
        assert_eq!(v.said.as_deref(), Some(said));
        assert!(v.saved.is_none() && v.cut.saving.is_none());
    }
}

/// AC-CV-8: the thread tells each percent once, then the end.
#[test]
fn ac_cv_8_the_thread_tells() {
    let job = Job {
        film: "/films/a.mkv".into(),
        out: PathBuf::new(),
        from: Some(1.0),
        to: Some(2.0),
        kind: Kind::Mp3,
        sound: Some(1),
        sound_file: None,
        sound_delay: 0.0,
        subs: None,
        turns: 0,
    };
    let told = |stopped| {
        let stop = Arc::new(AtomicBool::new(stopped));
        let rx = write(stand_in, job.clone(), "/out".into(), "a".into(), 7, stop);
        block_on(rx.collect::<Vec<_>>())
    };
    let all = told(false);
    assert!(
        matches!(
            &all[..],
            [Cut::Progress(7, 42), Cut::Progress(7, 99), Cut::Done(7, Ok(p))] if p == Path::new("/out/a.mp3")
        ),
        "{all:?}"
    );
    let none = told(true);
    assert!(
        matches!(&none[..], [Cut::Done(7, Err(Fail::Cancelled))]),
        "{none:?}"
    );
}

/// AC-CV-9: the folder picked is kept; the usual one again is kept as "the usual one".
#[test]
fn ac_cv_9_the_folder() {
    let (mut v, _, mut s) = film();
    press(&mut v, Key::Cut, &mut s);
    assert!(s.video.clips.as_os_str().is_empty());
    let fx = cut(&mut v, Cut::Picked(Some("/media/big/clips".into())), &mut s);
    assert!(fx.save);
    assert_eq!(folder(&s).unwrap(), Path::new("/media/big/clips"));
    assert_eq!(place_words(&folder(&s).unwrap()), "big › clips");
    cut(&mut v, Cut::Picked(None), &mut s);
    assert_eq!(s.video.clips, Path::new("/media/big/clips"));
    if let Some(usual) = usual() {
        cut(&mut v, Cut::Picked(Some(usual.clone())), &mut s);
        assert!(s.video.clips.as_os_str().is_empty());
        assert_eq!(place_words(&usual), "Videos › Nyra");
    }
}

#[test]
fn lengths_and_sizes_in_words() {
    assert_eq!(long(8.44), "8.4 s");
    assert_eq!(long(59.97), "1 min 0 s");
    assert_eq!(long(84.0), "1 min 24 s");
    assert_eq!(long(4320.0), "1 h 12 min");
    assert_eq!(weight(1_300_000.0), "1.3 MB");
    assert_eq!(weight(190_400_000.0), "190 MB");
    assert_eq!(weight(2_400_000_000.0), "2.4 GB");
    assert_eq!(weight(0.0), "0.1 MB");
}

/// AC-CV-3: the copy has the heard sound, its file when it came from one, and the film's turn.
#[test]
fn ac_cv_3_the_job_is_what_plays() {
    static SEEN: Mutex<Option<(Job, String)>> = Mutex::new(None);
    fn look(
        job: &Job,
        _: &Path,
        name: &str,
        _: &dyn Fn() -> bool,
        _: &mut dyn FnMut(f64),
    ) -> Result<PathBuf, Fail> {
        *SEEN.lock().unwrap() = Some((job.clone(), name.to_string()));
        Err(Fail::Failed)
    }
    let (mut v, _, mut s) = film();
    v.cut.maker = look;
    v.turn = 1;
    v.tracks[2].file = Some("/films/dub.ac3".into());
    press(&mut v, Key::Cut, &mut s);
    cut(&mut v, Cut::Save, &mut s);
    let seen = (0..200).find_map(|_| {
        std::thread::sleep(Duration::from_millis(10));
        SEEN.lock().unwrap().take()
    });
    let (job, name) = seen.expect("the thread ran");
    assert_eq!((job.from, job.to), (Some(600.0), Some(630.0)));
    assert_eq!(job.kind, Kind::Same);
    assert_eq!(job.sound, None);
    assert_eq!(job.sound_file.as_deref(), Some(Path::new("/films/dub.ac3")));
    assert!(job.turns == 1 && job.subs.is_none());
    assert_eq!(name, "The Coast Road 0-10-00-0-10-30");
}
