// SPDX-License-Identifier: GPL-3.0-or-later
//! The Videos page's card, and folders that hold a disc (docs/specs/discs.md).
use std::path::PathBuf;

use lucidra_core::settings::Settings;
use lucidra_player::disc::{Kind, Title};

use super::*;

fn disc(name: &str) -> Disc {
    Disc {
        kind: Kind::Dvd,
        name: name.into(),
        titles: vec![Title {
            number: 1,
            secs: 6482.0,
        }],
        locked: false,
        root: "D:\\".into(),
    }
}

/// AC-DI-15: the card is there while the disc is, and plays it under the card's name.
#[test]
fn ac_di_15_the_card_comes_and_goes() {
    let mut s = State::new(Settings::default());
    let _ = s.update(Message::Go(Route::Videos));
    assert!(s.watches_drives());
    let _ = s.update(msg(DriveMsg::Found(vec![disc("The Coast Road")])));
    assert_eq!(s.library.discs, 1);
    let kind = crate::view::library::Body::of_videos(&s.library);
    assert_eq!(kind, crate::view::library::Body::Grid, "a page of its own");
    let _ = s.update(msg(DriveMsg::Play(0)));
    assert!(s.video.shown);
    assert_eq!(s.video.title(), "The Coast Road");
    assert!(
        !s.watches_drives(),
        "a film over the page: no drive is asked"
    );
    let _ = s.update(Message::Video(video::Msg::Close));
    let _ = s.update(msg(DriveMsg::Found(Vec::new())));
    assert_eq!(s.library.discs, 0);
    let _ = s.update(msg(DriveMsg::Play(0)));
    assert!(!s.video.shown, "taken out meanwhile");
}

/// Drives are asked on the Videos page alone.
#[test]
fn ac_di_15_only_while_the_page_shows() {
    let mut s = State::new(Settings::default());
    for route in [Route::Timeline, Route::Films, Route::Folders] {
        let _ = s.update(Message::Go(route));
        assert!(!s.watches_drives(), "{route:?}");
    }
}

/// AC-DI-14: a folder that holds a disc plays; any other goes where it always went.
#[test]
fn ac_di_14_a_folder_is_looked_into() {
    let looked = |came, root: Option<&str>| {
        let mut s = State::new(Settings::default());
        let root = root.map(PathBuf::from);
        let _ = s.update(msg(DriveMsg::Looked("/films/Coast".into(), came, root)));
        (s.video.shown, s.viewer.shown)
    };
    assert_eq!(looked(Came::Launch, Some("/films/Coast")), (true, false));
    assert_eq!(looked(Came::Dropped, Some("/films/Coast")), (true, false));
    assert_eq!(looked(Came::Launch, None), (false, true));
    assert_eq!(looked(Came::Dropped, None), (false, false));
}
