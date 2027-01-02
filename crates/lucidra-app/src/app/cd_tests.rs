// SPDX-License-Identifier: GPL-3.0-or-later
//! The Music page's card, a CD's page and its messages (docs/specs/audio-cds.md).
use lucidra_core::settings::Settings;
use lucidra_player::Event;

use super::*;
use crate::cds::fake::{self, drive, shoreline};
use crate::cds::{GONE, UNREAD};
use crate::player::tests::Fake;

fn disc(secs: &[u32]) -> (Arc<fake::Drive>, Arc<CdIn>) {
    let d = drive(secs);
    let cd = CdIn::new(d.clone(), d.toc.clone(), &Found::default());
    (d, Arc::new(cd))
}

fn state() -> State {
    let mut s = State::new(Settings::default());
    s.player = player::Player::with_engine(Arc::new(Fake::default()));
    let _ = s.update(Message::Go(Route::Music));
    s
}

fn send(s: &mut State, m: CdMsg) {
    let _ = s.update(msg(m));
}

fn engine(s: &mut State, e: Event) {
    let _ = s.update(Message::Player(player::Msg::Engine(e)));
}

fn fails(s: &mut State, path: &Path, why: &str) {
    let message = format!("{why}x");
    let path = path.into();
    engine(s, Event::Failed { path, message });
}

/// AC-CD-1: the card is there while the disc is, and only the Music page asks the drives.
#[test]
fn ac_cd_1_the_card_comes_and_goes() {
    let mut s = State::new(Settings::default());
    assert!(!s.watches_cds());
    let _ = s.update(Message::Go(Route::Music));
    assert!(s.watches_cds());
    let (_, d) = disc(&[30, 31]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    assert_eq!(s.library.cds, 1);
    send(&mut s, CdMsg::Open(d.id.clone()));
    assert!(s.cds.shown().is_some());
    // another view of the page leaves the disc's own
    let _ = s.update(Message::MusicView(
        lucidra_core::music_view::MusicView::Songs,
    ));
    assert!(s.cds.shown().is_none());
    send(&mut s, CdMsg::Open(d.id.clone()));
    send(&mut s, CdMsg::Found(Vec::new()));
    assert_eq!((s.library.cds, &s.cds.open), (0, &None));
}

/// AC-CD-3: Play takes the whole disc, a song the disc from it on.
#[test]
fn ac_cd_3_play_and_a_song() {
    let mut s = state();
    let (_, d) = disc(&[32, 33, 34]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    assert_eq!(s.player.queue.len(), 3);
    send(&mut s, CdMsg::Play(d.id.clone(), 2));
    assert_eq!(s.player.queue.len(), 2);
    let now = s.player.current().unwrap();
    assert_eq!(now.path, cd::path(&d.id, 2));
}

/// AC-CD-9: a CD's songs are not remembered: they are not there without their disc.
#[test]
fn ac_cd_9_nothing_is_remembered() {
    let mut s = state();
    let (_, d) = disc(&[35, 36]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    let path = cd::path(&d.id, 1);
    let duration = Some(35.0);
    engine(&mut s, Event::Started { path, duration });
    s.remember();
    assert!(s.settings.player.recent.is_empty());
    assert!(s.settings.player.queue.is_empty());
}

/// AC-CD-8: a disc that is out takes all its songs along at once, and says so where one is, not on another page.
#[test]
fn ac_cd_8_the_disc_is_out() {
    let mut s = state();
    let (_, d) = disc(&[37, 38, 39]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    let _ = s.update(Message::Go(Route::Folders));
    fails(&mut s, &cd::path(&d.id, 1), GONE);
    assert_eq!(s.player.failure, Some(player::Failure::Disc { gone: true }));
    assert_eq!(s.route(), Route::Folders);
    assert!(s.cds.card.on());
    // the same again: Try again asks the drive
    let _ = s.update(Message::Player(player::Msg::Retry));
    assert!(!s.cds.card.on() && s.player.failure.is_none());
    fails(&mut s, &cd::path(&d.id, 1), GONE);
    assert!(s.cds.card.on());
    let _ = s.update(Message::Escape);
    assert!(!s.cds.card.on(), "Esc closes it");
}

/// AC-CD-8: one unreadable song is passed over; a second in a row, and the disc is given up.
#[test]
fn ac_cd_8_an_unreadable_disc() {
    let mut s = state();
    let (_, d) = disc(&[40, 41, 42, 43]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    fails(&mut s, &cd::path(&d.id, 1), UNREAD);
    assert_eq!(s.player.current().unwrap().path, cd::path(&d.id, 2));
    assert!(s.player.failure.is_none());
    fails(&mut s, &cd::path(&d.id, 2), UNREAD);
    assert_eq!(
        s.player.failure,
        Some(player::Failure::Disc { gone: false })
    );
    let said = s.cds.card.value().unwrap();
    assert_eq!((said.disc.as_str(), said.gone), (d.id.as_str(), false));
}

/// A disc's trouble leaves the other songs of the queue alone.
#[test]
fn ac_cd_8_the_queue_goes_on_with_other_songs() {
    let mut s = state();
    let (_, d) = disc(&[44, 45]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    let mut list = d.paths(0);
    list.push("/m/after.flac".into());
    let _ = s.update(Message::Player(player::Msg::PlayList(list)));
    fails(&mut s, &cd::path(&d.id, 1), GONE);
    let now = s.player.current().unwrap();
    assert_eq!(now.path, Path::new("/m/after.flac"));
    assert!(s.player.failure.is_none());
}

/// AC-CD-6: the lookup asks first, one at a time; what it finds shows at once, in the queue too.
#[test]
fn ac_cd_6_names_are_asked_for_first() {
    let mut s = state();
    let (_, d) = disc(&[46, 47]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::AskNames);
    assert_eq!(s.modal, Modal::None, "only on a disc's page");
    send(&mut s, CdMsg::Open(d.id.clone()));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    send(&mut s, CdMsg::AskNames);
    assert_eq!(s.modal, Modal::FindNames);
    assert!(s.cds.finding.is_none(), "nothing is sent yet");
    let _ = s.update(Message::CloseModal);
    assert!(s.cds.finding.is_none(), "nor after Not now");
    send(&mut s, CdMsg::AskNames);
    send(&mut s, CdMsg::FindNames);
    assert_eq!(s.cds.finding.as_ref(), Some(&d.id));
    send(&mut s, CdMsg::Names(d.id.clone(), Err(Fault::Unknown)));
    assert_eq!(s.cds.fault, Some(Fault::Unknown));
    assert!(s.cds.finding.is_none());
    let mut got = (*d).clone();
    got.names = shoreline();
    send(&mut s, CdMsg::Names(d.id.clone(), Ok(Arc::new(got))));
    assert_eq!(s.cds.shown().unwrap().artist(), Some("Mira Sol"));
    let now = s.player.current().unwrap();
    assert_eq!(now.title, "First Light");
}

/// AC-CD-10: eject stops its songs and keeps the others; a drive that stays busy is said.
#[test]
fn ac_cd_10_eject() {
    let mut s = state();
    let (dr, d) = disc(&[48, 49]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    let mut list = d.paths(0);
    list.push("/m/stays.flac".into());
    let _ = s.update(Message::Player(player::Msg::PlayList(list)));
    send(&mut s, CdMsg::Eject(d.id.clone()));
    assert_eq!(s.player.queue.len(), 1);
    assert!(s.cds.ejecting);
    *dr.busy.lock().unwrap() = 1;
    assert!(eject(&d), "the second try");
    send(&mut s, CdMsg::Ejected(d.id.clone(), true));
    assert_eq!((s.cds.discs.len(), s.cds.ejecting), (0, false));
}

/// The song's stage makes room for the card.
#[test]
fn ac_cd_8_the_stage_closes_for_the_card() {
    let mut s = state();
    let (_, d) = disc(&[50, 51]);
    send(&mut s, CdMsg::Found(vec![d.clone()]));
    send(&mut s, CdMsg::Play(d.id.clone(), 0));
    s.current.expanded = true;
    fails(&mut s, &cd::path(&d.id, 1), GONE);
    assert!(s.cds.card.on() && !s.song_expanded());
}
