// SPDX-License-Identifier: GPL-3.0-or-later
//! The Player with a film on a TV (docs/specs/cast.md): a stand-in engine here, and a TV that speaks the protocol and
//! really fetches there.
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use lucidra_player::mpv::convert::{About, Fail, Job};
use lucidra_sources::cast::fake;

use super::*;
use crate::video::tests::{Fake, send, track};

/// What is told waits in one place of the program, so only one of these tests starts a cast at a time.
static ONE: Mutex<()> = Mutex::new(());

fn cache() -> PathBuf {
    std::env::temp_dir().join(format!("nyra-cast-{}", std::process::id()))
}

fn look(_: &Path, _: &dyn Fn() -> bool) -> Option<About> {
    Some(crate::cast::plan::tests::about())
}

fn make(_: &Job, _: &dyn Fn() -> bool) -> Result<(), Fail> {
    Err(Fail::Failed)
}

fn tools() -> Option<Tools> {
    Some(Tools {
        look,
        make,
        cache: cache().join("made"),
    })
}

/// A Player with a real (small) file, its engine and a TV.
struct Room {
    v: Video,
    here: Arc<Fake>,
    s: Settings,
    tv: fake::Tv,
    told: Option<mpsc::UnboundedReceiver<(u64, Told)>>,
    dir: PathBuf,
    _one: MutexGuard<'static, ()>,
}

impl Drop for Room {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Room {
    fn new(name: &str) -> Room {
        let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let dir = cache().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["sea.mp4", "tide.mp4"] {
            std::fs::write(dir.join(file), vec![7u8; 100_000]).unwrap();
        }
        let tv = fake::Tv::new();
        tv.state.lock().unwrap().length = 5000.0;
        let mut room = Room {
            v: Video::default(),
            here: Arc::new(Fake::default()),
            s: Settings::default(),
            tv,
            told: None,
            dir,
            _one: one,
        };
        room.v.cast.tools = tools;
        room.open("sea.mp4");
        room
    }

    fn open(&mut self, file: &str) {
        let _ = self.v.open(self.dir.join(file), &mut self.s);
        if !self.v.cast.active() {
            self.v.engine_ready(self.here.clone(), &self.s);
        }
        self.loaded();
    }

    fn loaded(&mut self) {
        let path = self.v.path.clone().unwrap();
        let duration = Some(5000.0);
        self.here(VideoEvent::Loaded { path, duration });
        self.here(VideoEvent::Tracks(vec![
            track(TrackKind::Video, 1, true),
            track(TrackKind::Audio, 1, true),
        ]));
        self.here(VideoEvent::Paused(false));
        self.v.still_since = None;
    }

    /// The engine here says so.
    fn here(&mut self, e: VideoEvent) {
        self.send(Msg::Engine(e));
    }

    fn send(&mut self, msg: Msg) -> Effects {
        send(&mut self.v, msg, &mut self.s)
    }

    fn at(&self, model: &str) -> Tv {
        Tv {
            id: model.into(),
            name: "Living room TV".into(),
            model: model.into(),
            at: self.tv.at,
        }
    }

    fn cast(&mut self) {
        let tv = self.at("Chromecast");
        self.send(Msg::Cast(Cast::To(tv)));
        self.told = TOLD.take(self.v.cast.generation);
        assert!(self.told.is_some() && self.v.cast.active());
    }

    /// Waits until `seen`, with everything the TV tells reaching the Player.
    fn until(&mut self, what: &str, seen: impl Fn(&Room) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !seen(self) {
            assert!(
                Instant::now() < end,
                "{what}: {:?}, {:?}, {}",
                self.tv.asked(),
                self.v.cast.note,
                self.v.position
            );
            match self.told.as_mut().and_then(|t| t.try_recv().ok()) {
                Some((g, t)) => drop(self.send(Msg::Cast(Cast::Told(g, t)))),
                None => std::thread::sleep(Duration::from_millis(10)),
            }
        }
    }

    fn calls(&self) -> Vec<String> {
        self.here.take()
    }
}

/// AC-CAST-3: the film goes to the TV from where it is, stands still here, and every control works the TV.
#[test]
fn ac_cast_3_the_controls_work_the_tv() {
    let mut r = Room::new("controls");
    assert!(r.v.castable());
    r.here(VideoEvent::Position(600.0));
    r.calls();
    r.cast();
    assert!(r.calls().contains(&"pause true".into()));
    assert_eq!(r.v.cast.stage(), ("Living room TV", false));
    r.until("it plays from there", |r| r.v.position > 600.5);
    assert!(r.v.position < 610.0 && r.v.playing());
    assert_eq!(r.v.cast.stage(), ("Living room TV", true));
    let load = r.tv.last("LOAD").unwrap();
    assert_eq!(load["currentTime"], 600.0);
    assert_eq!(load["media"]["metadata"]["title"], "sea");

    // what the engine here says of its own place is not the film's
    r.here(VideoEvent::Position(3.0));
    r.here(VideoEvent::Paused(true));
    r.here(VideoEvent::Ended);
    assert!(r.v.position > 600.0 && r.v.playing() && !r.v.ended);
    r.calls();

    r.send(Msg::PlayPause);
    r.until("paused", |r| r.tv.last("PAUSE").is_some());
    r.send(Msg::Seek(1200.0));
    r.until("there", |r| r.tv.last("SEEK").is_some());
    assert_eq!(r.tv.last("SEEK").unwrap()["currentTime"], 1200.0);
    r.send(Msg::Speed(4.0));
    assert_eq!(r.v.speed, 2.0, "a TV's fastest");
    r.until("fast", |r| r.tv.last("SET_PLAYBACK_RATE").is_some());
    let calls = r.calls();
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("seek") || c.starts_with("pause")),
        "{calls:?}"
    );
}

/// AC-CAST-9: the volume is the TV's, at most full, and this computer keeps its own.
#[test]
fn ac_cast_9_the_volume_is_the_tvs() {
    let mut r = Room::new("volume");
    let own = r.s.player.film_volume();
    r.cast();
    r.until("its own", |r| r.v.cast.stage().1);
    r.send(Msg::Volume(130));
    assert_eq!(r.v.volume(&r.s.player), (100, false));
    assert_eq!(r.v.volume_top(), 100);
    r.until("loud", |r| r.tv.state.lock().unwrap().volume == 1.0);
    r.send(Msg::Mute);
    assert_eq!(r.v.volume(&r.s.player), (100, true));
    assert_eq!((r.s.player.film_volume(), r.s.player.muted), (own, false));
    r.send(Msg::Cast(Cast::Stop));
    assert_eq!(r.v.volume(&r.s.player), (own, false));
    // one that leaves it to its own remote
    r.cast();
    let fixed = Told::Volume {
        percent: 100,
        muted: false,
        fixed: true,
    };
    let g = r.v.cast.generation;
    r.send(Msg::Cast(Cast::Told(g, fixed)));
    assert!(!r.v.volume_moves());
    r.send(Msg::Volume(20));
    assert_eq!(r.v.volume(&r.s.player).0, 100);
}

/// AC-CAST-8: Stop casting leaves the film here, still, where the TV was; a TV that goes away does so too and says it,
/// and Play here goes on from there.
#[test]
fn ac_cast_8_back_here_at_the_same_place() {
    let mut r = Room::new("back");
    r.here(VideoEvent::Position(900.0));
    r.cast();
    r.until("it plays", |r| r.v.position > 900.5);
    r.calls();
    r.send(Msg::Cast(Cast::Stop));
    let at = r.v.position;
    assert!(!r.v.cast.active() && !r.v.playing() && (900.5..915.0).contains(&at));
    assert_eq!(r.v.tv_note(), None);
    let calls = r.calls();
    assert!(
        calls
            .iter()
            .any(|c| c.starts_with("seek 90") || c.starts_with("seek 91")),
        "{calls:?}"
    );
    assert!(calls.contains(&"pause true".into()));
    r.until("it stops there", |r| r.tv.asked().contains(&"STOP".into()));
    // (and its engine is heard again)
    r.here(VideoEvent::Position(950.0));
    assert_eq!(r.v.position, 950.0);

    r.cast();
    r.until("once more", |r| r.v.position > 950.5);
    r.tv.state.lock().unwrap().vanish = true;
    r.until("gone", |r| !r.v.cast.active());
    let Some(Note::Over(Over::Gone, kept)) = r.v.tv_note() else {
        panic!("{:?}", r.v.tv_note());
    };
    assert!(kept > 950.0 && !r.v.playing());
    r.calls();
    r.send(Msg::Cast(Cast::Here));
    assert!(r.v.tv_note().is_none());
    assert!(r.calls().contains(&"pause false".into()));
    r.here(VideoEvent::Paused(false));
    assert!(r.v.playing());
}

/// AC-CAST-10: the next film of the list carries on on the same TV; closing the Player ends it.
#[test]
fn ac_cast_10_the_next_film_stays_on_the_tv() {
    let mut r = Room::new("next");
    r.cast();
    r.until("the first", |r| r.v.position > 0.5);
    r.open("tide.mp4");
    assert!(r.v.cast.active());
    r.until("the second", |r| {
        let loads = r.tv.asked().iter().filter(|a| *a == "LOAD").count();
        loads == 2 && r.v.position > 0.2
    });
    assert_eq!(
        r.tv.last("LOAD").unwrap()["media"]["metadata"]["title"],
        "tide"
    );
    assert!(!r.calls().contains(&"pause false".into()), "silent here");
    let _ = r.v.close(&mut r.s);
    assert!(!r.v.cast.active());
    r.until("it stops there", |r| r.tv.asked().contains(&"STOP".into()));
}

/// AC-CAST-6: the note about the work is said once a cast, until its OK; another note goes first.
#[test]
fn ac_cast_6_the_note_is_said_once() {
    let mut r = Room::new("note");
    r.cast();
    let g = r.v.cast.generation;
    r.send(Msg::Cast(Cast::Told(g, Told::Converting(true))));
    assert_eq!(r.v.tv_note(), Some(Note::Converting));
    r.v.volume_note = Some(Instant::now());
    assert_eq!(r.v.tv_note(), None);
    r.v.volume_note = None;
    r.send(Msg::Cast(Cast::Understood));
    assert_eq!(r.v.tv_note(), None);
    r.send(Msg::Cast(Cast::Told(g, Told::Converting(true))));
    assert_eq!(r.v.tv_note(), None);
    // what an earlier cast still tells is not this one's
    r.send(Msg::Cast(Cast::Told(g - 1, Told::Over(Over::Gone))));
    assert!(r.v.cast.active());
}

/// AC-CAST-1: a link, a disc and a film of a server are not offered; the page looks anew each time it opens.
#[test]
fn ac_cast_1_what_can_go_there() {
    let mut s = Settings::default();
    let mut v = Video::default();
    let _ = v.open("https://example.org/a.mp4".into(), &mut s);
    assert!(!v.castable());
    let mut r = Room::new("offer");
    r.v.test_found(&[("Bedroom", "Chromecast")]);
    r.send(Msg::Menu(Menu::Cast));
    assert!(r.v.cast.found.is_none());
}
