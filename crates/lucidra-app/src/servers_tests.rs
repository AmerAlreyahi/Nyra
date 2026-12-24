// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::settings::Settings;
use lucidra_sources::fake::Fake;

use super::*;
use crate::app::{Modal, SettingsPage};

const USER: &str = "7a7140ff-fb70-4063-acd2-ed76fbf60109";

/// An Immich with nothing on it, whose key is "good".
fn server() -> Fake {
    Fake::new(|a| {
        let text = match a.at.split('?').next().unwrap() {
            "/api/server/version" => r#"{"major":4,"minor":0,"patch":1}"#.into(),
            _ if a.key != "good" => return (401, vec![]),
            "/api/users/me" => format!(r#"{{"id":"{USER}","name":"Amal"}}"#),
            "/api/assets/statistics" => r#"{"images":3,"videos":1}"#.into(),
            _ => return (404, vec![]),
        };
        (200, text.into_bytes())
    })
}

fn state() -> State {
    keys::pretend();
    let mut s = State::new(Settings::default());
    s.modal = Modal::Settings(SettingsPage::Sources);
    s
}

fn send(s: &mut State, m: Msg) {
    let _ = s.update(Message::Servers(m));
}

/// Fills the form and presses what `ask` is, as the app would, waiting for the answer.
fn press<T>(
    s: &mut State,
    at: &str,
    key: &str,
    ask: impl FnOnce(Given) -> Result<T, Trouble>,
    then: fn(u64, Result<T, Trouble>) -> Msg,
) {
    send(s, Msg::Address(at.into()));
    send(s, Msg::Key(key.into()));
    let form = s.servers.form.as_ref().unwrap();
    let answer = ask(given(form.kind, at, &form.user, key));
    let n = s.servers.press;
    send(s, then(n, answer));
}

fn given(kind: ServerKind, at: &str, user: &str, key: &str) -> Given {
    Given {
        kind,
        at: address::base(at).unwrap(),
        user: user.into(),
        key: key.into(),
    }
}

#[test]
fn ac_imm_1_nothing_is_asked_without_a_server() {
    let mut s = state();
    assert!(s.settings.servers.is_empty() && s.servers.form.is_none());
    let _ = s.open_servers();
    // the form alone asks nobody either, and says what is missing
    send(&mut s, Msg::Ask(ServerKind::Immich, None));
    send(&mut s, Msg::Test);
    let answer = |s: &State| s.servers.form.as_ref().unwrap().answer.clone();
    assert_eq!(answer(&s), Some(Err(Trouble::BadAddress)));
    send(&mut s, Msg::Address("photos.example.com".into()));
    assert_eq!(
        answer(&s),
        None,
        "the words changed: the answer is not theirs"
    );
    send(&mut s, Msg::Connect);
    assert_eq!(answer(&s), Some(Err(Trouble::NoKey)));
    assert!(!s.servers.form.as_ref().unwrap().busy);
}

#[test]
fn ac_imm_2_the_test_answers_in_the_form_and_an_old_answer_is_dropped() {
    let (mut s, server) = (state(), server());
    send(&mut s, Msg::Ask(ServerKind::Immich, None));
    press(&mut s, &server.base, "bad", check, Msg::Tested);
    let f = s.servers.form.clone().unwrap();
    assert_eq!(f.answer, Some(Err(Trouble::Server(Fault::WrongKey))));
    press(&mut s, &server.base, "good", check, Msg::Tested);
    let found = s.servers.form.clone().unwrap().answer.unwrap().unwrap();
    assert_eq!((found.photos, found.videos), (3, 1));
    let old = s.servers.press;
    send(&mut s, Msg::Key("other".into()));
    send(&mut s, Msg::Tested(old, Ok(found)));
    assert_eq!(s.servers.form.as_ref().unwrap().answer, None);
}

#[test]
fn ac_imm_3_connect_keeps_the_key_in_the_keyring_alone_and_disconnect_forgets_it() {
    let (mut s, server) = (state(), server());
    send(&mut s, Msg::Ask(ServerKind::Immich, None));
    press(&mut s, &server.base, "good", connect, Msg::Connected);
    assert!(s.servers.form.is_none());
    let saved = s.settings.servers[0].clone();
    let id = saved.id().unwrap();
    assert_eq!(
        (saved.address.as_str(), saved.user.as_str()),
        (server.base.as_str(), "Amal")
    );
    let kept = account(ServerKind::Immich, &id);
    assert_eq!(keys::load(&kept).as_deref(), Ok("good"));
    assert!(!format!("{:?}", s.settings.servers).contains("good"));
    assert!(open::server(&id).is_some());
    let root = remote::root(&id);
    assert_eq!(s.server_name(&root), Some(address::short(&server.base)));
    // connecting it again changes its key, not the list
    send(&mut s, Msg::Ask(ServerKind::Immich, Some(id)));
    assert_eq!(s.servers.form.as_ref().unwrap().address, saved.address);
    press(&mut s, &server.base, "good", connect, Msg::Connected);
    assert_eq!(s.settings.servers.len(), 1);
    // it asks first; Esc keeps it
    send(&mut s, Msg::AskDisconnect(id));
    let _ = s.update(Message::Escape);
    assert!(s.servers.leaving.is_none() && s.settings.servers.len() == 1);
    assert!(matches!(s.modal, Modal::Settings(_)));
    send(&mut s, Msg::AskDisconnect(id));
    send(&mut s, Msg::Disconnect);
    assert!(s.settings.servers.is_empty() && s.servers.leaving.is_none());
    assert_eq!(s.servers.doing(&id), Doing::NoKey);
}

#[test]
fn ac_imm_3_a_connection_cancelled_on_its_way_is_not_kept() {
    let (mut s, server) = (state(), server());
    send(&mut s, Msg::Ask(ServerKind::Immich, None));
    let answer = connect(given(ServerKind::Immich, &server.base, "", "good"));
    let n = s.servers.press;
    let _ = s.update(Message::Escape);
    assert!(
        s.servers.form.is_none() && matches!(s.modal, Modal::Settings(_)),
        "one Esc, one thing"
    );
    send(&mut s, Msg::Connected(n, answer));
    assert!(s.settings.servers.is_empty());
}

#[test]
fn ac_imm_10_a_sync_that_failed_says_why_until_the_next() {
    let (mut s, server) = (state(), server());
    send(&mut s, Msg::Ask(ServerKind::Immich, None));
    press(&mut s, &server.base, "good", connect, Msg::Connected);
    let id = s.settings.servers[0].id().unwrap();
    s.servers.set(id, Doing::Syncing(0));
    send(
        &mut s,
        Msg::Step(
            id,
            Step {
                done: 1200,
                of: 4800,
            },
        ),
    );
    assert_eq!(s.servers.syncing(), Some(1200));
    let share = s.activity.indexing.as_ref().map(|i| i.share);
    assert!(
        share.is_some_and(|x| x > 0.0 && x < 1.0),
        "the title bar shows it: {share:?}"
    );
    s.stop_syncs();
    assert!(
        s.servers.live[0].2.load(Ordering::Relaxed),
        "Stop reaches it"
    );
    let down = Fault::Unreachable("x".into());
    send(&mut s, Msg::Synced(id, Err(Stopped::Server(down.clone()))));
    assert_eq!(s.servers.doing(&id), Doing::Failed(down));
    // (a step that was still on its way does not bring the sync back)
    send(
        &mut s,
        Msg::Step(
            id,
            Step {
                done: 1300,
                of: 4800,
            },
        ),
    );
    assert_eq!(s.servers.syncing(), None);
    send(&mut s, Msg::Synced(id, Ok(Synced::default())));
    assert_eq!(s.servers.doing(&id), Doing::Nothing);
}

/// AC-IMM-11: whatever would change a file, or show it in the file manager, is not for a server's photo.
#[test]
fn ac_imm_11_a_servers_photo_is_not_changed() {
    use crate::viewer::files::Act;
    use crate::viewer::{Key, Msg as V};
    let mut s = State::new(Settings::default());
    let path = remote::root(&[1; 16]).join(remote::rel(2026, 1, &[2; 16], "a.jpg"));
    let _ = s.viewer_msg(V::Open(path.clone()));
    for m in [
        V::Rotate(true),
        V::Key(Key::RotateCw),
        V::ShowInFolder,
        V::Files(Act::Ask),
        V::Files(Act::Rename),
    ] {
        assert!(changes_file(&m), "{m:?}");
        let _ = s.viewer_msg(m);
    }
    assert!(s.prefs.trash.is_none() && s.viewer.turn().quarters == 0);
    assert!(!changes_file(&V::Flip) && !changes_file(&V::Info));
    // from the grid: nothing to ask about when only the server's are selected
    let target = |p: &Path| crate::select::Target {
        path: p.into(),
        ..Default::default()
    };
    let ask = |files| crate::select::Ask {
        files,
        viewer: false,
    };
    let _ = s.ask_trash(ask(vec![target(&path)]));
    assert!(s.prefs.trash.is_none());
    let _ = s.ask_trash(ask(vec![target(&path), target(Path::new("/p/a.jpg"))]));
    assert!(
        s.prefs.trash.is_some(),
        "the file among them is still asked about"
    );
}

/// A music server with nothing on it; it takes any password.
fn music() -> Fake {
    Fake::new(|_| {
        let ok = r#"{"subsonic-response":{"status":"ok","type":"navidrome","serverVersion":"0.66.0",
            "scanStatus":{"scanning":false,"count":24,"lastScan":"x"}}}"#;
        (200, ok.into())
    })
}

#[test]
fn ac_sub_1_a_music_server_is_connected_with_a_name_and_a_password() {
    let (mut s, server) = (state(), music());
    send(&mut s, Msg::Ask(ServerKind::Music, None));
    send(&mut s, Msg::Address(server.base.clone()));
    let answer = |s: &State| s.servers.form.as_ref().unwrap().answer.clone();
    send(&mut s, Msg::Test);
    assert_eq!(answer(&s), Some(Err(Trouble::NoUser)));
    send(&mut s, Msg::User("Amal".into()));
    send(&mut s, Msg::Test);
    assert_eq!(answer(&s), Some(Err(Trouble::NoKey)));
    press(&mut s, &server.base, " pass ", check, Msg::Tested);
    let found = answer(&s).unwrap().unwrap();
    assert_eq!((&*found.version, found.songs), ("navidrome 0.66.0", 24));
    press(&mut s, &server.base, " pass ", connect, Msg::Connected);
    let saved = s.settings.servers[0].clone();
    assert_eq!((saved.kind, &*saved.user), (ServerKind::Music, "Amal"));
    assert!(kind_name(saved.kind).starts_with("Navidrome"));
    let id = saved.id().unwrap();
    let kept = account(ServerKind::Music, &id);
    assert_eq!(keys::load(&kept).as_deref(), Ok(" pass "));
    assert!(open::server(&id).unwrap().music().is_some());
    assert!(!format!("{:?} {:?}", s.settings.servers, open::server(&id)).contains("pass"));
    // its password is changed under the same name
    send(&mut s, Msg::Ask(ServerKind::Music, Some(id)));
    assert_eq!(s.servers.form.as_ref().unwrap().user, "Amal");
}

#[test]
fn ac_sub_9_its_songs_leave_the_queue_with_the_server() {
    let (mut s, server) = (state(), music());
    send(&mut s, Msg::Ask(ServerKind::Music, None));
    send(&mut s, Msg::User("Amal".into()));
    press(&mut s, &server.base, "p", connect, Msg::Connected);
    let id = s.settings.servers[0].id().unwrap();
    let song =
        |n: u8| remote::music_root(&id).join(remote::song_rel("Sea", "Waves", &[n; 16], "a.mp3"));
    let here = std::path::PathBuf::from("/m/here.mp3");
    let list = vec![song(1), here.clone(), song(2)];
    let _ = s.update(Message::Player(crate::player::Msg::Found(list, true)));
    assert_eq!(s.player.current().unwrap().path, song(1));
    send(&mut s, Msg::AskDisconnect(id));
    send(&mut s, Msg::Disconnect);
    let left: Vec<_> = s.player.queue.items().iter().map(|t| &t.path).collect();
    assert_eq!(left, [&here]);
    assert_eq!(s.player.current().unwrap().path, here);
    let kept = &s.settings.player;
    assert!(kept.queue.iter().all(|p| !p.starts_with("subsonic:")));
}

/// AC-SUB-7: a server that is not there: its songs are passed over together, a local one still plays, and with
/// none left the card says it is the server.
#[test]
fn ac_sub_7_a_dead_servers_songs_are_not_tried_one_by_one() {
    use crate::player::{Failure, Msg as P};
    use lucidra_player::Event;
    let song = |n: u8| {
        remote::music_root(&[7; 16]).join(remote::song_rel("Sea", "Waves", &[n; 16], "a.mp3"))
    };
    let failed = |n: u8, why: &str| {
        Message::Player(P::Engine(Event::Failed {
            path: song(n),
            message: why.into(),
        }))
    };
    let here = std::path::PathBuf::from("/m/here.mp3");
    let mut s = state();
    let list = vec![song(1), song(2), here.clone(), song(3)];
    let _ = s.update(Message::Player(P::Found(list, true)));
    let _ = s.update(failed(1, &format!("{DOWN}x")));
    assert_eq!(s.player.current().unwrap().path, here);
    let mut s = state();
    let _ = s.update(Message::Player(P::Found(vec![song(1), song(2)], true)));
    let _ = s.update(failed(1, &format!("{DOWN}x")));
    assert!(matches!(s.player.failure, Some(Failure::Server(_))));
    // (one song that is gone says nothing of the others)
    let mut s = state();
    let _ = s.update(Message::Player(P::Found(vec![song(1), song(2)], true)));
    let _ = s.update(failed(1, "server: no such song"));
    assert_eq!(s.player.current().unwrap().path, song(2));
}
