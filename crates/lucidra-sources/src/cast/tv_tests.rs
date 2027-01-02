// SPDX-License-Identifier: GPL-3.0-or-later
use super::*;
use crate::cast::fake;
use crate::cast::serve::{Door, Item};

struct Told(Receiver<Tell>);

impl Told {
    /// Waits for what `want` takes.
    fn until<T>(&self, mut want: impl FnMut(&Tell) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let tell = self.0.recv_timeout(left).expect("the TV says it");
            if let Some(t) = want(&tell) {
                return t;
            }
        }
    }

    fn does(&self, want: Does) -> f64 {
        self.until(|t| match t {
            Tell::Now { does, at, .. } if *does == want => Some(*at),
            _ => None,
        })
    }

    fn says(&self, want: Tell) {
        self.until(|t| (*t == want).then_some(()));
    }
}

fn open(tv: &fake::Tv) -> (Tv, Told) {
    let (send, told) = channel();
    let line = Tv::open(tv.at, move |t| {
        let _ = send.send(t);
    });
    (line, Told(told))
}

fn film(door: &Door, kind: &'static str) -> Load {
    Load {
        url: door.put(Item::Bytes(vec![7; 1000].into(), kind), "film"),
        kind: kind.into(),
        title: "Shoreline".into(),
        at: 12.0,
        paused: false,
        subtitles: None,
        length: None,
    }
}

fn door(tv: &fake::Tv) -> Door {
    Door::open(facing(tv.at).unwrap(), tv.at.ip()).unwrap()
}

/// AC-CAST-3: the film plays on the TV from its place, and pause, seek, speed and volume reach it.
#[test]
fn ac_cast_3_the_tv_plays_and_is_worked() {
    let tv = fake::Tv::new();
    let door = door(&tv);
    let (line, told) = open(&tv);
    // (asked at once: it waits until the TV's player is open)
    let words = door.put(Item::Bytes(b"WEBVTT\n"[..].into(), "text/vtt"), "a.vtt");
    line.ask(Ask::Load(Load {
        subtitles: Some(words),
        ..film(&door, "video/mp4")
    }));
    line.ask(Ask::Speed(1.5));
    told.until(|t| match t {
        Tell::Volume { level, fixed, .. } => {
            assert!((*level - 0.4).abs() < 1e-6 && !fixed);
            Some(())
        }
        _ => None,
    });
    told.says(Tell::Ready);
    let at = told.does(Does::Plays);
    assert!((12.0..13.0).contains(&at), "{at}");
    assert!(door.reached());
    {
        let state = tv.state.lock().unwrap();
        assert_eq!(state.fetched[0], ("video/mp4".into(), vec![7; 1000]));
        assert_eq!(state.fetched[1], ("text/vtt".into(), b"WEBVTT\n".into()));
    }
    let load = tv.last("LOAD").unwrap();
    assert_eq!(load["media"]["metadata"]["title"], "Shoreline");
    assert_eq!(load["activeTrackIds"], json!([1]));
    line.ask(Ask::Pause);
    told.does(Does::Paused);
    assert_eq!(tv.last("SET_PLAYBACK_RATE").unwrap()["playbackRate"], 1.5);
    line.ask(Ask::Seek(40.0));
    told.until(|t| matches!(t, Tell::Now { at, .. } if *at == 40.0).then_some(()));
    line.ask(Ask::Volume(0.8));
    told.until(|t| matches!(t, Tell::Volume { level, .. } if *level == 0.8).then_some(()));
    line.ask(Ask::Play);
    told.does(Does::Plays);
    // the next film in the same player, and its end
    tv.state.lock().unwrap().length = 13.0;
    line.ask(Ask::Load(film(&door, "video/webm")));
    told.does(Does::Ended);
    line.close();
    let end = Instant::now() + Duration::from_secs(5);
    while tv.last("STOP").is_none() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(tv.last("STOP").unwrap()["sessionId"], "session-1");
}

/// AC-CAST-7: what the TV can't play is said, and the line stays for another try.
#[test]
fn ac_cast_7_a_refused_film_can_be_sent_another_way() {
    let tv = fake::Tv::new();
    tv.state.lock().unwrap().refuses = vec!["video/x-matroska".into()];
    let door = door(&tv);
    let (line, told) = open(&tv);
    line.ask(Ask::Load(film(&door, "video/x-matroska")));
    told.says(Tell::Refused);
    line.ask(Ask::Load(film(&door, "video/mp4")));
    told.does(Does::Plays);
}

/// AC-CAST-8: a TV that goes away, one that somebody else takes, and one that was never there are told apart.
#[test]
fn ac_cast_8_the_tv_goes_away() {
    let tv = fake::Tv::new();
    let door = door(&tv);
    let (line, told) = open(&tv);
    line.ask(Ask::Load(film(&door, "video/mp4")));
    told.does(Does::Plays);
    // (its remote: the pause there is ours too)
    tv.state.lock().unwrap().remote = Some(true);
    told.does(Does::Paused);
    tv.state.lock().unwrap().vanish = true;
    told.says(Tell::Gone);
    drop(line);

    let tv = fake::Tv::new();
    let (line, told) = open(&tv);
    line.ask(Ask::Load(film(&door, "video/mp4")));
    told.does(Does::Plays);
    tv.state.lock().unwrap().other = true;
    told.says(Tell::Taken);
    drop(line);

    let nobody = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = nobody.local_addr().unwrap();
    drop(nobody);
    let (send, told) = channel();
    let _line = Tv::open(at, move |t| {
        let _ = send.send(t);
    });
    Told(told).says(Tell::Gone);
}
