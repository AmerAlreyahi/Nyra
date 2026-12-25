// SPDX-License-Identifier: GPL-3.0-or-later
use lucidra_core::remote::{Remote, song_rel};
use lucidra_core::settings::Settings;
use lucidra_player::Event;

use super::*;
use crate::player;

const S: Source = [0x5b; 16];

fn song(n: u8) -> PathBuf {
    let name = format!("{n:02} Tone.mp3");
    remote::music_root(&S).join(song_rel("Sea", "Waves", &[n; 16], &name))
}

fn state(tell: bool) -> State {
    let mut s = State::new(Settings::default());
    s.settings.servers.push(Saved {
        kind: ServerKind::Music,
        address: "http://127.0.0.1:1".into(),
        source: remote::hex(&S),
        tell,
        ..Saved::default()
    });
    let songs = [song(1), song(2), "/music/own.mp3".into()];
    s.player.queue.add(songs.map(player::Track::new));
    s
}

/// Song `n` of the queue starts, as the engine says it.
fn start(s: &mut State, n: usize, seconds: f64) {
    s.player.queue.set_current(n);
    s.player.paused = false;
    let path = s.player.current().unwrap().path.clone();
    let duration = Some(seconds);
    let _ = s.update(Message::Player(player::Msg::Engine(Event::Started {
        path,
        duration,
    })));
}

fn after(s: &State, seconds: u64) -> Instant {
    s.servers.told.since.unwrap() + Duration::from_secs(seconds)
}

#[test]
fn ac_sub_5_nothing_is_told_unless_it_is_asked_for() {
    let mut s = state(false);
    start(&mut s, 0, 100.0);
    assert!(s.player.playing() && s.servers.told.song.is_none());
    assert!(!s.servers.told.waits, "no clock runs for it either");
    let _ = s.servers_msg(Msg::Tell(S, true));
    assert!(s.settings.servers[0].tell);
    // a file of this computer is nobody's business
    start(&mut s, 2, 100.0);
    assert!(s.servers.told.song.is_none() && !s.servers.told.waits);
}

#[test]
fn ac_sub_5_a_song_is_heard_after_half_of_it_or_four_minutes_once() {
    for (seconds, half) in [(100.0, 50), (3600.0, 240)] {
        let mut s = state(true);
        start(&mut s, 0, seconds);
        assert_eq!(
            s.servers.told.song,
            Some(song(1)),
            "that it plays is told at once"
        );
        let (early, there) = (after(&s, half - 1), after(&s, half));
        let _ = s.heard(early);
        assert!(
            !s.servers.told.whole && s.servers.told.waits,
            "asked again later"
        );
        let _ = s.heard(there);
        assert!(s.servers.told.whole);
        assert_eq!(s.servers.told.count(there + LONG), None, "once");
        // the next one starts anew, the same song too
        start(&mut s, 0, seconds);
        assert!(!s.servers.told.whole && s.servers.told.heard.is_zero());
    }
}

#[test]
fn ac_sub_5_a_pause_does_not_count_and_one_clock_runs() {
    let mut s = state(true);
    start(&mut s, 0, 100.0);
    let pause = after(&s, 30);
    s.player.paused = true;
    let _ = s.tell_server(pause);
    assert_eq!(s.servers.told.heard, Duration::from_secs(30));
    assert!(s.servers.told.since.is_none() && s.servers.told.waits);
    let much_later = pause + Duration::from_secs(1000);
    s.player.paused = false;
    let _ = s.tell_server(much_later);
    assert_eq!(
        s.servers.told.heard,
        Duration::from_secs(30),
        "the pause is not heard"
    );
    assert_eq!(s.servers.told.left(), Duration::from_secs(20));
    // skipped to the next one after more than half: that is told as it leaves
    let end = much_later + Duration::from_secs(25);
    assert_eq!(s.servers.told.count(end), Some(song(1)));
}

/// What is told is about the right song, in the server's own words, and a silent server stops nothing.
#[test]
fn ac_sub_5_a_server_that_is_not_there_changes_nothing() {
    assert!(!clients::played(&song(1), true));
    assert!(!clients::played(Path::new("/music/own.mp3"), true));
    let at = remote::parse(&song(1)).unwrap();
    assert_eq!(
        at,
        Remote {
            source: S,
            item: [1; 16]
        }
    );
}

#[test]
fn ac_sub_5_switched_off_nothing_heard_before_is_told() {
    let mut s = state(true);
    start(&mut s, 0, 100.0);
    let there = after(&s, 60);
    let _ = s.servers_msg(Msg::Tell(S, false));
    assert_eq!(s.servers.told.count(there), None);
    // on again: it starts from nothing
    let _ = s.servers_msg(Msg::Tell(S, true));
    assert!(s.servers.told.heard.is_zero() && s.servers.told.song.is_none());
}

#[test]
fn ac_sub_5_a_song_may_say_any_length() {
    for seconds in [f64::MAX, 1e300, f64::INFINITY, f64::NAN, -5.0, 0.0] {
        let mut s = state(true);
        start(&mut s, 0, seconds);
        assert_eq!(s.servers.told.enough, LONG, "{seconds}");
    }
}
