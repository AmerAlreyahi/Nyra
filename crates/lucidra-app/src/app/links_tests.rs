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
/// one with a password in it is not remembered anywhere.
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
    assert!(s.settings.video.links.is_empty(), "nor one with a password");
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

/// AC-PF-15: a link typed in the search is played on Enter, never searched for, never kept; other words
/// are a search as ever.
#[test]
fn ac_pf_15_the_search_plays_a_link() {
    let mut s = state();
    let _ = s.update(Message::Search("beach https://a.org/x".into()));
    assert_eq!(s.search_link(), None, "words with a link in them are words");
    let link = "https://me:secret@a.org/live.m3u8";
    let _ = s.update(Message::Search(link.into()));
    assert_eq!(s.search_link().as_deref(), Some(link));
    let _ = s.update(Message::SearchSubmit);
    assert!(s.video.online() && s.search.is_empty());
    assert!(
        s.settings.general.recent_searches.is_empty(),
        "its password was kept"
    );
}

/// AC-PF-12: a dropped link plays, over a page or a film, but not over a question that waits; a dropped
/// playlist is read, not taken for a folder.
#[test]
fn ac_pf_12_a_dropped_link_plays() {
    let link = || LinkMsg::Play("https://a.org/live.m3u8".into());
    let mut s = state();
    s.modal = Modal::EmptyTrash;
    send(&mut s, link());
    assert!(!s.video.shown && s.modal == Modal::EmptyTrash);
    s.modal = Modal::Settings(SettingsPage::Player);
    send(&mut s, link());
    assert!(s.video.online() && s.modal == Modal::None);
    send(&mut s, LinkMsg::Play("not a link".into()));
    assert_eq!(s.video.title(), "live.m3u8");
}

/// AC-PF-14: the Open button's menu: a file, a link, a playlist, hanging from the button; on its own pages
/// only.
#[test]
fn ac_pf_14_the_open_buttons_menu() {
    use crate::context::Action;
    let at = iced::Rectangle::new(Point::new(900.0, 80.0), iced::Size::new(90.0, 32.0));
    let mut s = state();
    s.window_size = iced::Size::new(1280.0, 800.0);
    let _ = s.update(Message::Go(Route::Videos));
    let _ = s.update(Message::OpenMenuAt(None));
    assert!(s.ctx.is_none(), "the button is not on screen");
    let _ = s.update(Message::OpenMenuAt(Some(at)));
    let menu = s.ctx.as_ref().expect("a menu");
    let rows: Vec<Action> = menu.rows.iter().map(|r| r.action).collect();
    assert_eq!(rows, [Action::OpenFile, Action::OpenLink, Action::OpenList]);
    assert!(menu.at.y > at.y + at.height && menu.at.x == at.x + at.width);
    let drawn = crate::view::context::placed(menu, &s, crate::i18n::s());
    assert!(
        (drawn.x + drawn.width - at.x - at.width).abs() < 1.0,
        "it ends where the button ends"
    );
    let _ = s.update(Message::Go(Route::Timeline));
    assert!(s.ctx.is_none(), "it went with its page");
}

/// AC-PF-16, AC-YT-6: a page of YouTube with nothing to play is never opened (nothing goes online): the search
/// stays with its words, a drop and the dialog say why.
#[test]
fn ac_pf_16_a_page_with_nothing_to_play_says_so_at_once() {
    let page = "https://www.youtube.com/@somebody";
    let mut s = state();
    let _ = s.update(Message::Search(page.into()));
    let _ = s.update(Message::SearchSubmit);
    assert!(!s.video.shown && s.search == page);
    assert!(s.settings.general.recent_searches.is_empty());
    let mut s = state();
    send(&mut s, LinkMsg::Play(page.into()));
    assert!(!s.video.shown && s.modal == Modal::OpenLink);
    assert!(s.link.bad && s.link.text == page);
    send(&mut s, LinkMsg::Open);
    assert!(!s.video.shown && s.link.bad);
    send(&mut s, LinkMsg::Typed("https://a.org/live.m3u8".into()));
    send(&mut s, LinkMsg::Open);
    assert!(s.video.online());
}

/// AC-YT-1, AC-YT-8: a YouTube link pasted in the search, the dialog, dropped, or in a playlist file opens the
/// Player on the plain address; it is not among the recent searches, and nothing of it is saved.
#[test]
fn ac_yt_1_a_link_opens_from_everywhere() {
    let link = "https://youtu.be/DEu5EJ18wP8?si=who-shared-it&t=30";
    let plain = std::path::Path::new("https://www.youtube.com/watch?v=DEu5EJ18wP8");
    let mut s = state();
    let _ = s.update(Message::Search(link.into()));
    let _ = s.update(Message::SearchSubmit);
    assert_eq!(s.video.path.as_deref(), Some(plain));
    assert!(s.settings.general.recent_searches.is_empty());
    let mut s = state();
    send(&mut s, LinkMsg::Play(link.into()));
    assert_eq!(s.video.path.as_deref(), Some(plain));
    let mut s = state();
    send(&mut s, LinkMsg::Ask);
    send(&mut s, LinkMsg::Typed(link.into()));
    send(&mut s, LinkMsg::Open);
    assert!(s.modal == Modal::None && s.video.path.as_deref() == Some(plain));
    let _ = s.video_msg(crate::video::Msg::Close);
    let kept = serde_json::to_string(&s.settings).unwrap();
    assert!(!kept.contains("DEu5EJ18wP8"), "{kept}");
    // from a file: asked first, as any link; its list stays round it
    let mut s = state();
    let two = [link, "https://youtu.be/aqz-KE-bpKQ"].map(PathBuf::from);
    send(&mut s, LinkMsg::ListRead(two.to_vec()));
    assert!(!s.video.shown && s.link.text == plain.to_str().unwrap());
    send(&mut s, LinkMsg::Open);
    assert_eq!(s.video.path.as_deref(), Some(plain));
    assert_eq!(s.video.list.entries.len(), 2);
}

/// AC-PF-9: the floating player says where a link comes from (never the name or password in it).
#[test]
fn ac_pf_9_the_floating_player_names_the_place() {
    let mut s = state();
    send(
        &mut s,
        LinkMsg::Play("https://me:secret@a.org/live.m3u8".into()),
    );
    let look = crate::view::current::look(&s, crate::current::Item::Video, crate::i18n::s());
    assert_eq!(look.byline, "a.org");
}

/// The app itself stays "the app itself" once its library has started (its outputs were never listed).
#[test]
fn a_real_run_stays_one() {
    let mut s = state();
    assert!(!s.real_run());
    s.real = true;
    s.library_paths = None;
    assert!(s.real_run());
}

/// One Esc, one thing: the one that closed an open list leaves Settings open.
#[test]
fn an_esc_a_list_took_leaves_settings_open() {
    let mut s = state();
    s.modal = Modal::Settings(SettingsPage::Player);
    lucidra_kit::dropdown::tests_took_escape();
    let _ = s.update(Message::EscapeCaptured);
    assert!(matches!(s.modal, Modal::Settings(_)));
    let _ = s.update(Message::EscapeCaptured);
    assert_eq!(s.modal, Modal::None);
}
