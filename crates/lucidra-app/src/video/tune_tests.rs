// SPDX-License-Identifier: GPL-3.0-or-later
use super::super::tests::{Fake, playing, send};
use super::*;
use lucidra_core::film::SubColour;

fn film() -> (Video, Arc<Fake>, Settings) {
    let mut s = Settings::default();
    let (v, fake) = playing("a.mkv", 100.0, &mut s);
    (v, fake, s)
}

fn asked(f: &Fake) -> Vec<String> {
    let mut calls = f.take();
    calls.retain(|c| !c.starts_with("sub-pos"));
    calls
}

/// AC-PF-1..6: each change reaches the engine once, and only what changed; the menu stays open.
#[test]
fn ac_pf_each_change_is_told_once() {
    let (mut v, fake, mut s) = film();
    send(&mut v, Msg::Menu(Menu::Picture), &mut s);
    assert!(
        asked(&fake).is_empty(),
        "a new film asks nothing of an engine as made"
    );
    send(&mut v, Msg::Tune(Tune::Knob(Knob::Brightness, 12)), &mut s);
    let calls = asked(&fake);
    assert!(
        calls.len() == 1 && calls[0].starts_with("look "),
        "{calls:?}"
    );
    send(&mut v, Msg::Tune(Tune::Knob(Knob::Brightness, 12)), &mut s);
    assert!(asked(&fake).is_empty(), "nothing new");
    send(&mut v, Msg::Tune(Tune::Shape(Shape::Old)), &mut s);
    send(&mut v, Msg::Tune(Tune::PlainLook), &mut s);
    assert_eq!((v.look().plain(), v.look().shape), (true, Shape::Old));
    assert_eq!(v.menu, Some(Menu::Picture));
    asked(&fake);
    send(&mut v, Msg::Tune(Tune::SoundDelay(true)), &mut s);
    send(&mut v, Msg::Tune(Tune::SoundDelay(true)), &mut s);
    assert_eq!(asked(&fake), ["audio-delay 0.1", "audio-delay 0.2"]);
    send(&mut v, Msg::Tune(Tune::FineSpeed(true)), &mut s);
    send(&mut v, Msg::Tune(Tune::FineSpeed(false)), &mut s);
    assert_eq!(asked(&fake), ["speed 1.05", "speed 1"]);
}

/// AC-PF-5: a preset turns the equaliser on; off tells the engine so; all of it is kept.
#[test]
fn ac_pf_5_the_equaliser_is_kept_for_every_film() {
    let (mut v, fake, mut s) = film();
    send(&mut v, Msg::Tune(Tune::Preset(Preset::Bass)), &mut s);
    assert!(s.video.equaliser.on);
    assert_eq!(asked(&fake).len(), 1);
    let fx = send(&mut v, Msg::Tune(Tune::Band(0, -12)), &mut s);
    assert!(fx.save && s.video.equaliser.preset == Preset::Own);
    send(&mut v, Msg::Tune(Tune::Equaliser(false)), &mut s);
    assert_eq!(asked(&fake).last().unwrap(), "eq None");
    // the next film on the same engine has it already
    send(&mut v, Msg::Tune(Tune::Equaliser(true)), &mut s);
    asked(&fake);
    let _ = v.open("/films/b.mkv".into(), &mut s);
    assert!(!asked(&fake).iter().any(|c| c.starts_with("eq")));
}

/// AC-PF-2, AC-PF-4: the picture's settings stay for the next film, the sound's delay does not.
#[test]
fn ac_pf_4_a_delay_belongs_to_its_film() {
    let (mut v, fake, mut s) = film();
    send(&mut v, Msg::Tune(Tune::SoundDelay(true)), &mut s);
    send(&mut v, Msg::Tune(Tune::Knob(Knob::Colour, 20)), &mut s);
    asked(&fake);
    let _ = v.open("/films/b.mkv".into(), &mut s);
    assert_eq!((v.sound_delay(), v.look().colour), (0.0, 20));
    assert!(asked(&fake).contains(&"audio-delay 0".to_string()));
}

fn sub(id: i64, selected: bool) -> Track {
    Track {
        kind: TrackKind::Subtitle,
        id,
        title: None,
        lang: None,
        codec: None,
        channels: None,
        external: false,
        file: None,
        selected,
    }
}

/// AC-PF-6: two subtitles; the second gives its track up when the first one takes it, and at the next film.
#[test]
fn ac_pf_6_a_second_subtitle() {
    let (mut v, fake, mut s) = film();
    send(
        &mut v,
        Msg::Engine(VideoEvent::Tracks(vec![sub(1, true), sub(2, false)])),
        &mut s,
    );
    asked(&fake);
    send(&mut v, Msg::Tune(Tune::Second(Some(2))), &mut s);
    assert_eq!(asked(&fake), ["sid2 Some(2)"]);
    assert_eq!(
        v.menu,
        Some(Menu::Subtitles),
        "back where it was asked from"
    );
    assert!(v.second_label().is_some());
    send(&mut v, Msg::Subtitle(Some(2)), &mut s);
    assert_eq!(asked(&fake), ["sid2 None", "sid Some(2)"]);
    send(&mut v, Msg::Tune(Tune::Second(Some(1))), &mut s);
    let _ = v.open("/films/b.mkv".into(), &mut s);
    assert!(v.second.is_none() && asked(&fake).contains(&"sid2 None".to_string()));
    let yellow = SubStyle {
        colour: SubColour::Yellow,
        ..Default::default()
    };
    send(&mut v, Msg::Tune(Tune::Style(yellow)), &mut s);
    assert_eq!(s.video.sub_style, yellow);
}

/// AC-PF-7: a key or a notch stops at 100 % on its way up; past it only by asking again; never over 200.
#[test]
fn ac_pf_7_louder_than_the_film() {
    assert_eq!(louder(95, 5), 100);
    assert_eq!(louder(98, 5), 100);
    assert_eq!(louder(90, 500), 100);
    assert_eq!(louder(100, 5), 105);
    assert_eq!(louder(198, 5), 200);
    assert_eq!(louder(110, -500), 0);
    let (mut v, fake, mut s) = film();
    send(&mut v, Msg::Volume(255), &mut s);
    assert_eq!(asked(&fake), ["volume 200"]);
    assert_eq!(
        (s.player.film_volume(), s.player.volume()),
        (200, 100),
        "music never"
    );
}

/// AC-PF-8: a name every system takes, never one that is taken.
#[test]
fn ac_pf_8_a_saved_pictures_name() {
    assert_eq!(
        picture_name("The Coast Road", 2467.4),
        "The Coast Road 0-41-07"
    );
    assert_eq!(picture_name("a/b:c?\n", 5.0), "a-b-c-- 0-00-05");
    assert_eq!(picture_name("...", 0.0), "0-00-00");
    assert_eq!(picture_name("فيلم", 3661.0), "فيلم 1-01-01");
    let dir = std::env::temp_dir().join(format!("lucidra-shots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), b"mine").unwrap();
    assert_eq!(free_in(&dir, "a"), Some(dir.join("a (2).png")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-PF-8: a failure is said; a saved one shows its note, which goes by itself.
#[test]
fn ac_pf_8_the_note_says_how_it_went() {
    let (mut v, fake, mut s) = film();
    send(
        &mut v,
        Msg::Tune(Tune::PictureAt(Some("/p/a.png".into()))),
        &mut s,
    );
    assert_eq!(asked(&fake), ["save /p/a.png"]);
    send(&mut v, Msg::Tune(Tune::PictureSaved(None)), &mut s);
    assert!(v.said.is_some() && v.saved.is_none());
    let done = Tune::PictureSaved(Some(("/p/a.png".into(), None)));
    send(&mut v, Msg::Tune(done), &mut s);
    assert!(v.saved.is_some() && v.needs_beat());
    v.saved_beat(Instant::now() + lucidra_kit::motion::TOAST_FOR);
    assert!(v.saved.is_none());
}

/// 2026-12-24: Next twice opened the same film again: the list never moved on with the film.
#[test]
fn next_moves_on_through_the_list() {
    let mut s = Settings::default();
    let (mut v, _) = playing("a.mkv", 100.0, &mut s);
    let films = ["a", "b", "c"].map(|n| PathBuf::from(format!("/films/{n}.mkv")));
    v.list = playlist::Playlist::listed(None, films.to_vec());
    for film in &films[1..] {
        send(&mut v, Msg::Step(true), &mut s);
        assert_eq!(v.path.as_ref(), Some(film));
    }
    send(&mut v, Msg::Step(false), &mut s);
    assert_eq!((v.path.as_ref(), v.list.at), (Some(&films[1]), Some(1)));
}

/// AC-PF-9: a film's end never leads to a link by itself.
#[test]
fn ac_pf_9_the_next_one_by_itself_is_never_a_link() {
    let mut s = Settings::default();
    let (mut v, _) = playing("a.mkv", 100.0, &mut s);
    let films = vec![PathBuf::from("/films/a.mkv"), "https://a.org/x".into()];
    v.list = playlist::Playlist::listed(None, films);
    send(&mut v, Msg::Engine(VideoEvent::Ended), &mut s);
    assert!(v.next_card.is_none());
}

/// AC-PF-19..21: a sound file joins the film; the speakers stay for the next film until Nyra closes;
/// even volume is a setting. Each is told once.
#[test]
fn ac_pf_20_the_speakers_stay_and_even_volume_is_kept() {
    use lucidra_core::film::Speakers;
    let (mut v, fake, mut s) = film();
    asked(&fake);
    let fx = send(&mut v, Msg::Tune(Tune::Speakers(Speakers::Mono)), &mut s);
    assert!(!fx.save, "the speakers are not a setting");
    let fx = send(&mut v, Msg::Tune(Tune::Even(true)), &mut s);
    assert!(fx.save && s.video.even);
    send(&mut v, Msg::SoundPicked(Some("/p/b.ac3".into())), &mut s);
    send(&mut v, Msg::SoundPicked(None), &mut s);
    assert_eq!(
        asked(&fake),
        ["speakers Mono", "even true", "audio-add /p/b.ac3"]
    );
    let _ = v.open("/films/next.mkv".into(), &mut s);
    assert_eq!(v.speakers(), Speakers::Mono);
    let again = asked(&fake);
    assert!(
        !again
            .iter()
            .any(|c| c.starts_with("speakers") || c.starts_with("even")),
        "the engine has both already: {again:?}"
    );
}

/// AC-PF-22: the picture turns with its previews, for this film alone.
#[test]
fn ac_pf_22_a_turn_is_this_films() {
    let (mut v, _, mut s) = film();
    let picture = lucidra_kit::upload::handle(2, 1, vec![1, 1, 1, 255, 2, 2, 2, 255]);
    v.seek.keep(0, picture, 2.0);
    let turned = |v: &Video| (v.turn, v.frames.as_ref().unwrap().turns());
    send(&mut v, Msg::Key(Key::Turn { clockwise: true }), &mut s);
    assert_eq!(turned(&v), (1, 1));
    assert!(v.said.as_ref().unwrap().contains("90°"), "{:?}", v.said);
    let (shown, aspect) = v.seek.nearest(0).unwrap();
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = shown
    else {
        panic!("a preview is pixels");
    };
    assert_eq!((width, height, aspect), (1, 2, 0.5));
    // (a turn to the right: what was at the left is on top)
    assert_eq!((pixels[0], pixels[4]), (1, 2));
    send(&mut v, Msg::Tune(Tune::Turn(false)), &mut s);
    send(&mut v, Msg::Tune(Tune::Turn(false)), &mut s);
    assert_eq!(turned(&v), (3, 3));
    let _ = v.open("/films/next.mkv".into(), &mut s);
    assert_eq!(turned(&v), (0, 0));
}

/// AC-PF-18: kept on top over the films of a session, and not once the Player is closed.
#[test]
fn ac_pf_18_on_top_ends_with_the_player() {
    let (mut v, _, mut s) = film();
    send(&mut v, Msg::Key(Key::OnTop), &mut s);
    assert!(v.on_top && v.said.is_some());
    let _ = v.open("/films/next.mkv".into(), &mut s);
    assert!(v.on_top);
    send(&mut v, Msg::Close, &mut s);
    assert!(!v.on_top);
}
