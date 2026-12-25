// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::settings::Settings;
use lucidra_sources::fake::Fake;

use lucidra_core::settings_servers::{Files, Mode, What};

use super::*;
use crate::app::{Modal, SettingsPage};

const USER: &str = "7a7140ff-fb70-4063-acd2-ed76fbf60109";

/// An Immich with nothing on it, whose key is "good".
fn server() -> Fake {
    Fake::new(|a| {
        let text = match a.at.split('?').next().unwrap() {
            "/api/auth/login" if a.body.contains("good") => r#"{"accessToken":"t"}"#.into(),
            "/api/auth/login" => return (401, vec![]),
            "/api/api-keys" => r#"{"id":"k1","secret":"good"}"#.into(),
            "/api/auth/logout" | "/api/server/features" => "{}".into(),
            "/api/server/version" => r#"{"major":4,"minor":0,"patch":1}"#.into(),
            _ if a.key != "good" && a.key != "Bearer t" => return (401, vec![]),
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

fn ask_with_a_key(s: &mut State) {
    send(s, Msg::Ask(ServerKind::Immich, None));
    send(s, Msg::ByKey(true));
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
        signs_in: false,
        trusted: None,
        dropped: Arc::default(),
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
    assert_eq!(answer(&s), Some(Err(Trouble::Missing)));
    assert!(!s.servers.form.as_ref().unwrap().busy);
}

#[test]
fn ac_imm_2_the_test_answers_in_the_form_and_an_old_answer_is_dropped() {
    let (mut s, server) = (state(), server());
    ask_with_a_key(&mut s);
    press(&mut s, &server.base, "bad", form::check, Msg::Tested);
    let f = s.servers.form.clone().unwrap();
    assert_eq!(f.answer, Some(Err(Trouble::Server(Fault::WrongKey))));
    press(&mut s, &server.base, "good", form::check, Msg::Tested);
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
    ask_with_a_key(&mut s);
    press(&mut s, &server.base, "good", form::connect, Msg::Connected);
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
    send(&mut s, Msg::ByKey(true));
    press(&mut s, &server.base, "good", form::connect, Msg::Connected);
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
    ask_with_a_key(&mut s);
    let answer = form::connect(given(ServerKind::Immich, &server.base, "", "good"));
    let n = s.servers.press;
    let _ = s.update(Message::Escape);
    assert!(
        s.servers.page.is_none() && matches!(s.modal, Modal::Settings(_)),
        "one Esc, one thing"
    );
    send(&mut s, Msg::Connected(n, answer));
    assert!(s.settings.servers.is_empty());
}

#[test]
fn ac_imm_10_a_sync_that_failed_says_why_until_the_next() {
    let (mut s, server) = (state(), server());
    ask_with_a_key(&mut s);
    press(&mut s, &server.base, "good", form::connect, Msg::Connected);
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
        s.servers.live[0].stop.load(Ordering::Relaxed),
        "Stop reaches it"
    );
    let down = Fault::Unreachable("x".into());
    send(
        &mut s,
        Msg::Synced(id, Err(Stopped::Server(down.clone())), Ok(Moved::default())),
    );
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
    send(
        &mut s,
        Msg::Synced(id, Ok(Synced::default()), Ok(Moved::default())),
    );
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
    assert_eq!(answer(&s), Some(Err(Trouble::Missing)));
    send(&mut s, Msg::User("Amal".into()));
    send(&mut s, Msg::Test);
    assert_eq!(answer(&s), Some(Err(Trouble::Missing)));
    press(&mut s, &server.base, " pass ", form::check, Msg::Tested);
    let found = answer(&s).unwrap().unwrap();
    assert_eq!((&*found.version, found.songs), ("navidrome 0.66.0", 24));
    press(
        &mut s,
        &server.base,
        " pass ",
        form::connect,
        Msg::Connected,
    );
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
    press(&mut s, &server.base, "p", form::connect, Msg::Connected);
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

/// Connects an Immich that may upload, by name and password; its number.
fn signed_in(s: &mut State, server: &Fake) -> Source {
    send(s, Msg::Page(Some(ServerKind::Immich)));
    send(s, Msg::User("a@b.c".into()));
    let g = Given {
        signs_in: true,
        ..given(ServerKind::Immich, &server.base, "a@b.c", "good")
    };
    let n = s.servers.press;
    send(s, Msg::Connected(n, form::connect(g)));
    s.settings.servers[0].id().unwrap()
}

#[test]
fn ac_svc_2_and_5_a_password_makes_a_key_and_nothing_starts_by_itself() {
    let (mut s, server) = (state(), server());
    // a test signs in and out again, and makes no key
    let g = |key: &str| Given {
        signs_in: true,
        ..given(ServerKind::Immich, &server.base, "a@b.c", key)
    };
    assert_eq!(form::check(g("bad")), Err(Trouble::Server(Fault::WrongKey)));
    assert_eq!(form::check(g("good")).unwrap().photos, 3);
    let asked = |what: &str| {
        let all = server.asked.lock().unwrap();
        all.iter().filter(|a| a.at == what).count()
    };
    assert_eq!((asked("/api/api-keys"), asked("/api/auth/logout")), (0, 1));
    let id = signed_in(&mut s, &server);
    assert_eq!((asked("/api/api-keys"), asked("/api/auth/logout")), (1, 2));
    let saved = s.settings.servers[0].clone();
    assert!(!saved.started && saved.upload && s.servers.draft.is_some());
    assert_eq!(s.servers.doing(&id), Doing::Nothing, "no sync before Start");
    send(&mut s, Msg::Sync(id));
    assert_eq!(s.servers.doing(&id), Doing::Nothing);
    // left and opened again, it still waits for its choices
    send(&mut s, Msg::Page(None));
    assert!(s.servers.draft.is_none());
    send(&mut s, Msg::Page(Some(ServerKind::Immich)));
    assert_eq!(s.servers.draft.as_ref().unwrap().files.mode, Mode::Look);
    send(&mut s, Msg::Start);
    assert!(s.settings.servers[0].started && s.servers.draft.is_none());
}

#[test]
fn ac_svc_6_and_7_choices_hold_only_once_started_and_copies_are_shown_first() {
    let (mut s, server) = (state(), server());
    let id = signed_in(&mut s, &server);
    let pick = |s: &mut State, p| send(s, Msg::Pick(p));
    pick(&mut s, Pick::Mode(Mode::Both));
    let draft = |s: &State| s.servers.draft.clone().unwrap();
    // (no folder in this library yet: nothing to upload, so nothing to start)
    assert!(!State::is_ready(&draft(&s)));
    pick(&mut s, Pick::Folder("/p".into(), true));
    send(&mut s, Msg::PickedCopies(Some("/copies".into())));
    assert!(State::is_ready(&draft(&s)));
    pick(&mut s, Pick::What(What::Chosen));
    assert!(!State::is_ready(&draft(&s)), "no album is chosen");
    pick(&mut s, Pick::Chosen("a".into(), true));
    assert!(State::is_ready(&draft(&s)));
    assert_eq!(s.settings.servers[0].files, Files::default());
    // what would change comes: shown, not done
    let plan = Arc::new(Plan {
        drop_here: vec!["/copies/a.jpg".into(); 3],
        ..Plan::default()
    });
    let n = s.servers.press;
    send(&mut s, Msg::Planned(n + 1, Ok(plan.clone())));
    assert!(s.servers.preview.is_none(), "of another press");
    send(&mut s, Msg::Planned(n, Ok(plan)));
    assert!(s.servers.preview.is_some() && !s.settings.servers[0].started);
    let _ = s.update(Message::Escape);
    assert!(s.servers.preview.is_none() && s.servers.draft.is_some());
    // a change to the choices drops a plan on its way
    let n = s.servers.press;
    s.servers.planning = Some(Arc::default());
    pick(&mut s, Pick::Deletes(true));
    send(&mut s, Msg::Planned(n, Ok(Arc::default())));
    assert!(s.servers.preview.is_none());
    let n = s.servers.press;
    send(&mut s, Msg::Planned(n, Ok(Arc::default())));
    send(&mut s, Msg::Go);
    let saved = s.settings.servers[0].clone();
    assert!(saved.started && saved.files.deletes && saved.files.mode == Mode::Both);
    // a key that may not upload has only the ways that do not
    s.settings.servers[0].upload = false;
    s.settings.servers[0].files = Files::default();
    send(&mut s, Msg::Choose(id));
    pick(&mut s, Pick::Mode(Mode::Backup));
    assert_eq!(draft(&s).files.mode, Mode::Look);
    pick(&mut s, Pick::Mode(Mode::Copies));
    assert_eq!(draft(&s).files.mode, Mode::Copies);
    // Esc: the choices, then the page, then Settings
    for left in [true, false] {
        let _ = s.update(Message::Escape);
        assert!(s.servers.draft.is_none());
        assert_eq!(s.servers.page.is_some(), left);
    }
    let _ = s.update(Message::Escape);
    assert_eq!(s.modal, Modal::None);
}

#[test]
fn ac_svc_4_the_certificate_asked_about_is_the_one_trusted() {
    let mut s = state();
    send(&mut s, Msg::Page(Some(ServerKind::Immich)));
    let own = |print, changed| Err(Trouble::Server(Fault::Certificate { print, changed }));
    let n = s.servers.press;
    send(&mut s, Msg::Address("https://nas.local".into()));
    send(&mut s, Msg::Tested(n, own([7; 32], false)));
    assert!(
        s.servers.form.as_ref().unwrap().untrusted().is_none(),
        "old"
    );
    let n = s.servers.press;
    send(&mut s, Msg::Tested(n, own([7; 32], false)));
    send(&mut s, Msg::Trust);
    assert_eq!(s.servers.form.as_ref().unwrap().trusted, Some([7; 32]));
    // another address is another server
    send(&mut s, Msg::Address("https://other.local".into()));
    assert_eq!(s.servers.form.as_ref().unwrap().trusted, None);
}

#[test]
fn ac_sync_6_to_8_how_a_sync_ends_is_said() {
    let (mut s, server) = (state(), server());
    let id = signed_in(&mut s, &server);
    s.settings.servers[0].started = true;
    let mut end = |moved| {
        s.servers.set(id, Doing::Planning);
        send(&mut s, Msg::Synced(id, Ok(Synced::default()), moved));
        s.servers.doing(&id)
    };
    let held = Moved {
        held: true,
        ..Moved::default()
    };
    assert_eq!(end(Ok(held)), Doing::Held);
    let waiting = Moved {
        waiting: 312,
        ..Moved::default()
    };
    assert_eq!(end(Ok(waiting)), Doing::Waiting(312));
    let full = Halt::Full("/copies".into());
    assert_eq!(end(Err(full.clone())), Doing::Halted(full));
    let down = Fault::Unreachable("x".into());
    assert_eq!(end(Err(Halt::Server(down.clone()))), Doing::Failed(down));
    assert_eq!(end(Ok(Moved::default())), Doing::Nothing);
    // paused: it says so, and nothing starts it but the user
    s.servers.set(id, Doing::Files(FileStep::default()));
    send(&mut s, Msg::Pause(id));
    assert!(s.servers.is_paused(&id));
    send(
        &mut s,
        Msg::Synced(id, Ok(Synced::default()), Err(Halt::Asked)),
    );
    assert_eq!(s.servers.doing(&id), Doing::Paused);
}

#[test]
fn ac_sync_12_hearts_that_stay_here_are_not_told_to_the_server() {
    let (mut s, server) = (state(), server());
    let id = signed_in(&mut s, &server);
    let n = server.count();
    send(&mut s, Msg::Hearts(id, false));
    assert!(heart(&id, &[[1; 16]], true));
    assert_eq!(server.count(), n);
    send(&mut s, Msg::Hearts(id, true));
    heart(&id, &[[1; 16]], true);
    assert!(server.count() > n);
}

#[test]
fn ac_svc_6_what_the_choices_ask_of_the_sync() {
    use lucidra_library::mirror::{Into, Take};
    let mut f = Files {
        mode: Mode::Look,
        folders: vec!["/p".into()],
        copies: "/c".into(),
        deletes: true,
        ..Files::default()
    };
    let look = job::choice(&f, "Desk");
    assert!(look.up.is_empty() && look.down.is_none() && !look.deletes);
    f.mode = Mode::Backup;
    let up = job::choice(&f, "Desk");
    assert!(up.up.len() == 1 && up.down.is_none() && !up.deletes);
    assert_eq!(up.album, Into::One("Desk".into()));
    f.mode = Mode::Copies;
    let down = job::choice(&f, "Desk");
    assert!(down.up.is_empty() && down.down.is_some() && !down.deletes);
    f.mode = Mode::Both;
    f.what = What::Favorites;
    let both = job::choice(&f, "Desk");
    assert!(both.up.len() == 1 && both.down.is_some() && both.deletes);
    assert_eq!(both.take, Take::Favorites);
}

#[test]
fn ac_svc_2_a_key_made_for_nothing_is_taken_back() {
    let (mut s, server) = (state(), server());
    send(&mut s, Msg::Page(Some(ServerKind::Immich)));
    let g = Given {
        signs_in: true,
        ..given(ServerKind::Immich, &server.base, "a@b.c", "good")
    };
    g.dropped.store(true, Ordering::Relaxed);
    assert!(form::connect(g).is_err());
    let asked = server.asked.lock().unwrap();
    let back = |a: &&lucidra_sources::fake::Asked| a.at == "/api/api-keys/k1";
    assert_eq!(asked.iter().find(back).unwrap().method, "DELETE");
    assert!(asked.last().unwrap().at.ends_with("logout"));
    // every press after it tells the one before
    let first = s.servers.next_press();
    send(&mut s, Msg::Key("x".into()));
    assert!(first.load(Ordering::Relaxed));
}

/// AC-SYNC-11: the copies that went with the server are in Nyra's Trash, though no server is left to be heard.
#[test]
fn ac_sync_11_copies_that_went_with_the_server_can_be_put_back() {
    let mut s = state();
    assert!(s.settings.servers.is_empty());
    let gone = vec!["/copies/a.jpg".into(), "/copies/b.jpg".into()];
    send(&mut s, Msg::Gone([1; 16], true, gone));
    assert_eq!(s.undo.len(), 2);
}

#[test]
fn ac_sync_11_empty_folders_go_and_no_other() {
    let dir = std::env::temp_dir().join(format!("nyra-tidy-{}", std::process::id()));
    let own = lucidra_core::folder_art::OWN;
    let write = |at: &str| {
        let at = dir.join(at);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, b"x").unwrap();
        at
    };
    write(&format!("Nav/Sea/One/{own}"));
    write(&format!("Nav/Sea/Two/{own}"));
    write("Nav/Sea/Two/mine.txt");
    let gone = ["Nav/Sea/One/a.mp3", "Nav/Sea/Two/b.mp3"].map(|f| dir.join(f));
    tidy(&dir.join("Nav"), &gone);
    assert!(!dir.join("Nav/Sea/One").exists());
    assert!(dir.join("Nav/Sea/Two").join(own).exists());
    std::fs::remove_file(dir.join("Nav/Sea/Two/mine.txt")).unwrap();
    tidy(&dir.join("Nav"), &gone);
    assert!(!dir.join("Nav/Sea").exists() && dir.join("Nav").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// AC-SYNC-8: a sync that waited goes on by itself, and does not try at every look at the window.
#[test]
fn ac_sync_8_what_waited_goes_on() {
    let (mut s, server) = (state(), server());
    let id = signed_in(&mut s, &server);
    s.settings.servers[0].started = true;
    s.servers.set(id, Doing::Held);
    assert!(s.servers.tried.is_none());
    let _ = s.update(Message::Focus(true));
    let first = s.servers.tried.expect("not tried");
    let _ = s.update(Message::Focus(true));
    assert_eq!(s.servers.tried, Some(first), "again at once");
    // (Saver mode ended: that is worth a try whenever it is)
    let _ = s.resume_held(true);
    assert!(s.servers.tried > Some(first));
    // nothing waits: nothing is tried
    s.servers.set(id, Doing::Nothing);
    s.servers.tried = None;
    let _ = s.update(Message::Focus(true));
    assert!(s.servers.tried.is_none());
}
