// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use lucidra_core::settings::Settings;

fn state() -> State {
    State::new(Settings::default())
}

fn send(s: &mut State, m: LinkMsg) {
    let _ = s.update(Message::Link(m));
}

/// AC-PF-9: Ctrl+N asks; a wrong address says so and opens nothing; Open plays the right one, and the
/// link is not remembered anywhere.
#[test]
fn ac_pf_9_a_link_is_played_only_on_open() {
    let mut s = state();
    send(&mut s, LinkMsg::Open);
    assert!(!s.video.shown, "no dialog, no link");
    send(&mut s, LinkMsg::Ask);
    assert_eq!(s.modal, Modal::OpenLink);
    send(&mut s, LinkMsg::Typed("file:///etc/passwd".into()));
    send(&mut s, LinkMsg::Open);
    assert!(s.link.bad && !s.video.shown && s.modal == Modal::OpenLink);
    send(
        &mut s,
        LinkMsg::Typed("https://me:secret@a.org/tv/news.m3u8".into()),
    );
    assert!(!s.link.bad);
    send(&mut s, LinkMsg::Open);
    assert!(s.video.shown && s.video.online() && s.modal == Modal::None);
    assert_eq!(s.video.title(), "news.m3u8");
    assert!(s.link.text.is_empty(), "the field does not keep it");
    s.video.loaded = true;
    s.video.position = 600.0;
    let _ = s.update(Message::Video(video::Msg::Close));
    assert!(s.settings.video.resume.is_empty(), "nor the resume list");
}

/// AC-PF-9: Esc closes the dialog though its field has the keyboard.
#[test]
fn ac_pf_9_esc_closes_the_dialog() {
    let mut s = state();
    send(&mut s, LinkMsg::Ask);
    let _ = s.update(Message::EscapeCaptured);
    assert_eq!(s.modal, Modal::None);
}

/// AC-PF-10: a playlist plays from its first film, in its own order; one that starts with a link asks
/// first, then keeps its list; one with nothing says so.
#[test]
fn ac_pf_10_a_playlist_plays_and_a_link_in_it_asks() {
    let list = |names: &[&str]| LinkMsg::ListRead(names.iter().map(PathBuf::from).collect());
    let mut s = state();
    send(&mut s, list(&["/f/b.mkv", "/f/a.mkv", "/f/song.mp3"]));
    assert_eq!(
        s.video.path.as_deref(),
        Some(std::path::Path::new("/f/b.mkv"))
    );
    assert_eq!((s.video.list.entries.len(), s.video.list.at), (2, Some(0)));
    let _ = s.update(Message::Video(video::Msg::Step(true)));
    assert_eq!(s.video.list.at, Some(1));
    let mut s = state();
    send(&mut s, list(&["https://a.org/1", "/f/a.mkv"]));
    assert!(!s.video.shown && s.modal == Modal::OpenLink, "it asks");
    send(&mut s, LinkMsg::Open);
    assert!(s.video.online());
    assert_eq!(s.video.list.entries.len(), 2);
    let mut s = state();
    send(&mut s, list(&[]));
    assert!(!s.video.shown && s.modal == Modal::None);
}
