// SPDX-License-Identifier: GPL-3.0-or-later
//! The audio CD's card, page, question and messages (docs/specs/audio-cds.md): pictures in Daylight, Sapphire and OLED,
//! LTR and RTL, and what a press on them does. `LUCIDRA_UPDATE_GOLDEN=1` writes the pictures anew (then look at each).
mod common;

use std::sync::Arc;
use std::time::Duration;

use lucidra_app::app::cd::CdMsg;
use lucidra_app::app::{Message, State};
use lucidra_app::cds::CdIn;
use lucidra_app::player::Msg as P;
use lucidra_app::route::Route;
use lucidra_core::cd::{Found, path};
use lucidra_core::music_view::MusicView;
use lucidra_core::settings::Settings;
use lucidra_sources::cd_names::{Fault, id};

use common::cd::{SHORE, drive, shoreline};
use common::goldens::{self, SIZE};
use common::music;

/// The language and the theme are the process's: one test at a time.
static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn state() -> State {
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s
}

fn disc(named: bool) -> Arc<CdIn> {
    let secs = if named { &SHORE[..] } else { &SHORE[1..] };
    let d = drive(secs);
    let mut found = Found::default();
    if named {
        found.set(&id(&d.toc), shoreline());
    }
    Arc::new(CdIn::new(d.clone(), d.toc.clone(), &found))
}

fn cd(s: &mut State, m: CdMsg) {
    let _ = s.update(Message::Cd(m));
}

fn rest(s: &mut State) {
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
    let _ = s.update(Message::Tick(s.now + Duration::from_secs(5)));
}

fn track(p: std::path::PathBuf) -> lucidra_app::player::Track {
    let tags = lucidra_app::cds::tags(&p);
    let mut t = lucidra_app::player::Track::new(p);
    t.tagged(tags);
    t
}

/// The disc is in, the Music page shows.
fn put_in(s: &mut State, named: bool) -> Arc<CdIn> {
    let _ = s.update(Message::Go(Route::Music));
    let d = disc(named);
    cd(s, CdMsg::Found(vec![d.clone()]));
    rest(s);
    d
}

fn golden(name: &str, prepare: impl Fn(&mut State)) {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    goldens::check("audio-cds", "cd", name, state, |s| {
        prepare(s);
        rest(s);
    });
}

/// AC-CD-1: over the covers, over the songs, and with no library at all.
#[test]
fn ac_cd_1_the_card() {
    golden("covers", |s| {
        music::show(s, 24, 3, |a| a != 5);
        put_in(s, true);
    });
    golden("songs", |s| {
        music::show(s, 24, 3, |a| a != 5);
        s.settings.library.music_view = MusicView::Songs;
        put_in(s, true);
    });
    golden("alone", |s| {
        put_in(s, false);
    });
}

/// AC-CD-2: the disc's page; its playing song is marked.
#[test]
fn ac_cd_2_the_page() {
    golden("page", |s| {
        let d = put_in(s, true);
        cd(s, CdMsg::Open(d.id.clone()));
        s.player.queue.add(d.paths(0).into_iter().map(track));
        s.player.queue.play(2);
        let _ = s.update(Message::Player(P::Engine(lucidra_player::Event::Started {
            path: path(&d.id, 3),
            duration: Some(241.0),
        })));
        s.player.paused = false;
        s.player.position = 75.0;
    });
}

/// AC-CD-6: a disc nobody named: the question before the lookup, and a lookup that found nothing.
#[test]
fn ac_cd_6_finding_names() {
    golden("ask", |s| {
        let d = put_in(s, false);
        cd(s, CdMsg::Open(d.id.clone()));
        cd(s, CdMsg::AskNames);
    });
    golden("unknown", |s| {
        let d = put_in(s, false);
        cd(s, CdMsg::Open(d.id.clone()));
        cd(s, CdMsg::Names(d.id.clone(), Err(Fault::Unknown)));
    });
}

/// AC-CD-8: a disc that can't be read, and one that is out.
#[test]
fn ac_cd_8_the_messages() {
    for (name, why) in [
        ("unread", lucidra_app::cds::UNREAD),
        ("gone", lucidra_app::cds::GONE),
    ] {
        golden(name, |s| {
            music::show(s, 24, 3, |a| a != 5);
            let d = put_in(s, true);
            s.player.queue.add([track(path(&d.id, 1))]);
            s.player.queue.play(0);
            let _ = s.update(Message::Player(P::Engine(lucidra_player::Event::Failed {
                path: path(&d.id, 1),
                message: why.into(),
            })));
        });
    }
}
