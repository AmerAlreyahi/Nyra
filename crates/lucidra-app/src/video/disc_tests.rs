// SPDX-License-Identifier: GPL-3.0-or-later
//! Discs in the Player (docs/specs/discs.md), against an engine that writes down what it is told.
use std::sync::Arc;

use lucidra_player::disc::{Disc, Kind, Pick, Title};

use super::super::tests::{Fake, send};
use super::*;

pub(crate) fn coast_road(kind: Kind) -> Disc {
    let title = |number, secs| Title { number, secs };
    Disc {
        kind,
        name: "The Coast Road".into(),
        titles: vec![title(1, 6482.0), title(2, 760.0), title(3, 130.0)],
        locked: false,
        root: "/media/amer/COAST_ROAD".into(),
    }
}

/// A disc that plays its film; the menu is there or not.
fn playing(kind: Kind, menu: bool) -> (Video, Arc<Fake>, Settings) {
    let (mut v, mut s, fake) = (
        Video::default(),
        Settings::default(),
        Arc::<Fake>::default(),
    );
    let _ = v.open("/media/amer/COAST_ROAD".into(), &mut s);
    v.viewport = iced::Size::new(1280.0, 720.0);
    v.engine_ready(fake.clone(), &s);
    told(&mut v, &mut s, Pick::Film, kind, menu);
    fake.take();
    (v, fake, s)
}

fn told(v: &mut Video, s: &mut Settings, pick: Pick, kind: Kind, menu: bool) {
    let disc = coast_road(kind);
    for e in [
        VideoEvent::Disc { disc, pick, menu },
        VideoEvent::Loaded {
            path: "/media/amer/COAST_ROAD".into(),
            duration: Some(6482.0),
        },
        VideoEvent::Paused(false),
    ] {
        send(v, Msg::Engine(e), s);
    }
}

/// AC-DI-8: a disc starts at its film, is called by its name, and has no file to change.
#[test]
fn ac_di_8_a_disc_starts_at_its_film() {
    let (v, _, _) = playing(Kind::Dvd, true);
    assert_eq!(v.title(), "The Coast Road");
    assert_eq!(v.disc.title, Some(0));
    assert!(v.disc.is_film(0) && !v.disc.is_film(1));
    assert_eq!(v.local(), None, "nothing to cut, show or remove");
    assert!(!v.markable());
    assert!(v.disc.rows[0].contains("1:48:02"), "{:?}", v.disc.rows);
    assert!(v.disc.rows[1].contains("0:12:40"));
}

/// AC-DI-9: another title starts at its beginning; the one that plays is left alone.
#[test]
fn ac_di_9_another_title() {
    let (mut v, fake, mut s) = playing(Kind::BluRay, false);
    send(&mut v, Msg::Engine(VideoEvent::Position(600.0)), &mut s);
    send(&mut v, Msg::Disc(Act::Title(0)), &mut s);
    assert!(fake.take().is_empty());
    send(&mut v, Msg::Disc(Act::Title(1)), &mut s);
    assert_eq!(fake.take(), ["load COAST_ROAD Title(2) 0 false"]);
    told(&mut v, &mut s, Pick::Title(2), Kind::BluRay, false);
    assert_eq!(v.disc.title, Some(1));
    // (an extra is not where the film goes on the next time)
    send(&mut v, Msg::Engine(VideoEvent::Position(300.0)), &mut s);
    send(&mut v, Msg::Close, &mut s);
    assert!(s.video.resume.is_empty(), "{:?}", s.video.resume);
}

/// A DVD that changes its title by itself (the end of an extra, a press in its menu) says so.
#[test]
fn ac_di_9_the_disc_changes_its_title() {
    let (mut v, _, mut s) = playing(Kind::Dvd, true);
    send(&mut v, Msg::Engine(VideoEvent::DiscTitle(2)), &mut s);
    assert_eq!(v.disc.title, Some(2));
    // (an ordinary film with editions is none of this)
    let mut s = Settings::default();
    let (mut v, _) = super::super::tests::playing("a.mkv", 60.0, &mut s);
    send(&mut v, Msg::Engine(VideoEvent::DiscTitle(2)), &mut s);
    send(&mut v, Msg::Engine(VideoEvent::DiscMenu(true)), &mut s);
    assert!(v.disc.title.is_none() && !v.in_disc_menu());
}

/// AC-DI-11: G opens a DVD's menu where it plays; a Blu-ray starts again with its own.
#[test]
fn ac_di_11_the_way_to_the_menu() {
    let (mut v, fake, mut s) = playing(Kind::Dvd, true);
    send(&mut v, Msg::Key(Key::DiscMenu), &mut s);
    assert_eq!(fake.take(), ["disc Menu", "pause false"]);
    let (mut v, fake, mut s) = playing(Kind::BluRay, true);
    send(&mut v, Msg::Key(Key::DiscMenu), &mut s);
    assert_eq!(fake.take(), ["load COAST_ROAD Menu 0 false"]);
    // none here: the key does nothing
    let (mut v, fake, mut s) = playing(Kind::Dvd, false);
    send(&mut v, Msg::Key(Key::DiscMenu), &mut s);
    assert!(fake.take().is_empty());
}

/// AC-DI-12: in the disc's menu the arrows, Enter and the mouse are the menu's; Esc goes back to the film.
#[test]
fn ac_di_12_the_menu_takes_the_keys() {
    let (mut v, fake, mut s) = playing(Kind::Dvd, true);
    send(&mut v, Msg::Engine(VideoEvent::DiscMenu(true)), &mut s);
    assert!(v.in_disc_menu());
    let seek = |forward| Key::Seek {
        forward,
        fine: false,
    };
    for key in [
        Key::VolumeUp,
        Key::VolumeDown,
        seek(false),
        seek(true),
        Key::Enter,
    ] {
        send(&mut v, Msg::Key(key), &mut s);
    }
    let keys = ["Up", "Down", "Left", "Right", "Select"].map(|k| format!("disc {k}"));
    assert_eq!(fake.take(), keys);
    // the middle of the window is the middle of the picture; a press there presses the menu
    send(&mut v, Msg::Moved(Point::new(640.0, 360.0)), &mut s);
    send(&mut v, Msg::StagePress, &mut s);
    assert_eq!(
        fake.take(),
        ["disc Point(0.5, 0.5)", "disc Press(0.5, 0.5)"]
    );
    // a menu that stands still is not a film that waits
    send(&mut v, Msg::Engine(VideoEvent::Waiting(true)), &mut s);
    assert!(v.stalled.is_none() && v.waiting.is_none());
    let _ = v.escape(&mut s);
    assert_eq!(fake.take(), ["disc Back"]);
    send(&mut v, Msg::Engine(VideoEvent::DiscMenu(false)), &mut s);
    send(&mut v, Msg::Key(seek(true)), &mut s);
    assert!(
        fake.take().iter().all(|l| !l.starts_with("disc")),
        "the arrows seek again"
    );
}

/// AC-DI-13: why a disc does not play, in words of its own.
#[test]
fn ac_di_13_why_a_disc_does_not_play() {
    let s = crate::i18n::s();
    let why = |kind, locked, message: &str| {
        let (mut v, _, _) = playing(kind, false);
        if let Some(d) = &mut v.disc.disc {
            d.locked = locked;
        }
        v.why_not(message.into())
    };
    let no = lucidra_player::video::NO_DISCS;
    assert!(matches!(
        why(Kind::BluRay, true, "aacs"),
        Failure::Locked(Kind::BluRay, _)
    ));
    assert!(matches!(
        why(Kind::Dvd, true, no),
        Failure::NoDiscs(Kind::Dvd, _)
    ));
    assert!(matches!(
        why(Kind::Dvd, false, "scratched"),
        Failure::Unplayable(_)
    ));
    use crate::view::video::disc_words;
    let words = |kind, locked, mac| disc_words(kind, locked, mac, s).0;
    assert_eq!(words(Kind::BluRay, true, false), s.d_bd_locked);
    assert_eq!(words(Kind::Dvd, true, false), s.d_dvd_locked);
    assert_eq!(words(Kind::Dvd, false, true), s.d_mac);
    assert_eq!(words(Kind::Dvd, false, false), s.d_none);
}

/// AC-DI-14: an image opens like a film; a folder is looked into first.
#[test]
fn ac_di_14_what_opens_the_player() {
    assert!(opens(Path::new("/films/Coast.iso")));
    assert!(opens(Path::new("/films/a.mkv")));
    assert!(!opens(Path::new("/films/a.flac")));
}
