// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::context::{self, Action, Place};
use crate::library::Which;
use crate::origin::{Origin, Shelf};

const LIVE: &str = "https://radio.example.com/live.mp3";

fn state() -> State {
    State::new(Settings::default())
}

/// `address` plays, as the engine would say.
fn plays(s: &mut State, address: &str, secs: Option<f64>) {
    s.video.path = Some(address.into());
    s.video.shown = true;
    s.video.loaded = true;
    s.video.duration = secs;
    let _ = s.update(Message::Video(video::Msg::Engine(
        lucidra_player::video::VideoEvent::Waiting(false),
    )));
}

fn send(s: &mut State, m: LinkMsg) {
    let _ = s.update(Message::Link(m));
}

/// AC-LK-1: what plays is written down, once; a file is not, nor a link that did not open.
#[test]
fn ac_lk_1_a_link_that_plays_is_written_down() {
    let mut s = state();
    plays(&mut s, "/films/a.mkv", Some(60.0));
    assert!(s.settings.video.links.is_empty());
    s.video.path = Some(LIVE.into());
    s.video.loaded = false;
    let _ = s.update(Message::Focus(true));
    assert!(s.settings.video.links.is_empty());
    plays(&mut s, LIVE, None);
    plays(&mut s, LIVE, None);
    plays(&mut s, "https://a.org/x.mp4", Some(724.4));
    let links = &s.settings.video.links;
    assert_eq!((links.len(), links[0].secs, links[1].secs), (2, 724, 0));
    assert_eq!(links[1].title, "live.mp3");
    // (again after something else: the first of the list again)
    plays(&mut s, "/films/a.mkv", Some(60.0));
    plays(&mut s, LIVE, None);
    let links = &s.settings.video.links;
    assert_eq!((links.len(), &*links[0].address), (2, LIVE));
}

/// AC-LK-3, AC-LK-4, AC-LK-5: the heart, the menu, the switch.
#[test]
fn ac_lk_4_the_heart_the_menu_and_the_switch() {
    let mut s = state();
    plays(&mut s, LIVE, None);
    send(&mut s, LinkMsg::Keep(LIVE.into()));
    assert!(s.settings.video.links[0].kept);
    let rows = context::rows(&Place::Link(LIVE.into()), &s);
    let rows: Vec<Action> = rows.iter().map(|r| r.action).collect();
    let want = [
        Action::Play,
        Action::RemoveFavorite,
        Action::ForgetLink,
        Action::ClearLinks,
    ];
    assert_eq!(rows, want);
    send(&mut s, LinkMsg::Forget(LIVE.into()));
    assert!(s.settings.video.links.is_empty());
    // (it plays on: it is not written down again)
    let _ = s.update(Message::Video(video::Msg::PlayPause));
    assert!(s.settings.video.links.is_empty());
    plays(&mut s, "https://a.org/x.mp4", Some(60.0));
    send(&mut s, LinkMsg::Remember(false));
    plays(&mut s, "https://a.org/y.mp4", Some(60.0));
    assert!(s.settings.video.links.is_empty() && s.library.links == 0);
}

/// AC-LK-7: the grid leaves them room, on the Videos page alone, and none under a filter.
#[test]
fn ac_lk_7_the_room_they_take() {
    let mut s = state();
    s.library.show(crate::music_filter::fixture::catalog());
    let mode = lucidra_core::settings::GridLayout::Justified;
    let height = |s: &State, w| s.library.layout(w, 900.0, mode).height;
    let before = height(&s, Which::Videos);
    plays(&mut s, LIVE, None);
    let room = crate::view::opened::height(900.0, 1, false);
    assert!(room > 100.0);
    assert_eq!(height(&s, Which::Videos), before + room);
    assert_eq!(height(&s, Which::Timeline), before);
    let _ = s.update(Message::Library(library::Msg::Origin(
        Shelf::Media,
        Origin::Here,
    )));
    assert_eq!(height(&s, Which::Videos), before);
}

/// AC-LK-6: only the engine's answer to our own picture is taken: the user's Shift+S is theirs.
#[test]
fn ac_lk_6_the_users_own_picture_is_not_a_links() {
    let mut s = state();
    assert!(s.link_picture(&Ok(("/pictures/a.png".into(), 0))).is_none());
    s.links.taken = Some((LIVE.into(), "/cache/links/1.png".into()));
    assert!(s.link_picture(&Ok(("/pictures/a.png".into(), 0))).is_none());
    assert!(s.links.taken.is_some());
}

/// AC-LK-4: a picture that comes after its link was forgotten is not kept.
#[test]
fn ac_lk_4_a_late_picture_goes() {
    let mut s = state();
    let small = |n| Rgba {
        width: 1,
        height: 1,
        pixels: vec![n; 4],
    };
    plays(&mut s, LIVE, None);
    send(&mut s, LinkMsg::Pictures(vec![(LIVE.into(), small(1))]));
    assert_eq!(s.links.pictures.len(), 1);
    send(&mut s, LinkMsg::Clear);
    send(&mut s, LinkMsg::Pictures(vec![(LIVE.into(), small(2))]));
    assert!(s.links.pictures.is_empty());
    s.links.taken = Some((LIVE.into(), "/cache/links/1.png".into()));
    send(
        &mut s,
        LinkMsg::TakePicture(Some("/cache/links/1.png".into())),
    );
    assert!(s.links.taken.is_none());
}
