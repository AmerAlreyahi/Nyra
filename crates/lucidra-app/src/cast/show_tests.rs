// SPDX-License-Identifier: GPL-3.0-or-later
//! The show against a TV that speaks the protocol and really fetches; the film's maker is a stand-in.
use std::sync::mpsc;

use lucidra_sources::cast::fake;

use super::super::plan::tests::{about, film};
use super::*;

/// What the maker was asked for, by its film: tests run side by side.
static JOBS: Mutex<Vec<Job>> = Mutex::new(Vec::new());

fn jobs(film: &Path) -> Vec<Job> {
    let all = JOBS.lock().unwrap();
    all.iter().filter(|j| j.film == film).cloned().collect()
}

/// Every piece at once, then it waits as the real one does when it is ahead.
fn makes(job: &Job, stop: &dyn Fn() -> bool) -> Result<(), Fail> {
    JOBS.lock().unwrap().push(job.clone());
    if job.film.to_string_lossy().contains("broken") {
        return Err(Fail::Failed);
    }
    for n in 0..40 {
        std::fs::write(job.out.with_file_name(format!("s{n}.ts")), [n as u8; 188]).unwrap();
    }
    while !stop() {
        std::thread::sleep(Duration::from_millis(5));
    }
    Err(Fail::Cancelled)
}

fn looks(film: &Path, _: &dyn Fn() -> bool) -> Option<About> {
    // (the name alone: macOS keeps what is temporary under /var/folders, which holds "old" too)
    let name = film.file_name().unwrap().to_string_lossy().into_owned();
    let mut a = about();
    if name.contains("old") {
        a.codec = "mpeg4".into();
    }
    if name.ends_with(".mkv") {
        a.container = "mkv".into();
    }
    (!name.contains("torn")).then_some(a)
}

/// A show on a TV of its own, and what it told.
struct Stage {
    tv: fake::Tv,
    show: Option<Show>,
    told: mpsc::Receiver<Told>,
    heard: Vec<Told>,
    dir: PathBuf,
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Stage {
    fn new(name: &str) -> Stage {
        let dir = std::env::temp_dir().join(format!("nyra-show-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tv = fake::Tv::new();
        let (to, told) = mpsc::channel();
        let tools = Tools {
            look: looks,
            make: makes,
            cache: dir.join("cache"),
        };
        let at = Tv {
            id: "1".into(),
            name: "Living room TV".into(),
            model: "Chromecast".into(),
            at: tv.at,
        };
        let show = Show::open(at, tools, move |t| {
            let _ = to.send(t);
        });
        Stage {
            tv,
            show: Some(show),
            told,
            heard: Vec::new(),
            dir,
        }
    }

    fn film(&self, name: &str) -> Film {
        let path = self.dir.join(name);
        std::fs::write(&path, vec![7u8; 100_000]).unwrap();
        Film { path, ..film("") }
    }

    fn order(&self, order: Order) {
        self.show.as_ref().unwrap().order(order);
    }

    /// Opens `film` there, as the Player does.
    fn play(&self, film: &Film, at: f64) {
        self.order(Order::Opening { at, paused: false });
        self.order(Order::Film(film.clone()));
    }

    /// Waits until `seen`, hearing what is told.
    fn until(&mut self, what: &str, seen: impl Fn(&Stage) -> bool) {
        let end = Instant::now() + Duration::from_secs(15);
        while !seen(self) {
            assert!(
                Instant::now() < end,
                "{what}: asked {:?}, told {:?}",
                self.tv.asked(),
                self.heard
            );
            if let Ok(t) = self.told.recv_timeout(Duration::from_millis(20)) {
                self.heard.push(t);
            }
        }
    }

    fn until_told(&mut self, told: Told) {
        self.until(&format!("{told:?}"), |s| s.heard.contains(&told));
    }

    fn loads(&self) -> usize {
        self.tv.asked().iter().filter(|a| *a == "LOAD").count()
    }

    fn place(&self) -> f64 {
        let last = self.heard.iter().rev().find_map(|t| match t {
            Told::Place(at) => Some(*at),
            _ => None,
        });
        last.unwrap_or(-1.0)
    }

    fn set(&self, change: impl FnOnce(&mut fake::State)) {
        change(&mut self.tv.state.lock().unwrap());
    }
}

/// AC-CAST-3, 5: a film the TV takes is handed over as it is, from the place it had here, its subtitle file as text;
/// pause, a seek, the speed and the volume go there, and the place comes back.
#[test]
fn ac_cast_3_a_film_on_the_tv() {
    let mut s = Stage::new("whole");
    let mut film = s.film("sea.mp4");
    let words = s.dir.join("sea.srt");
    std::fs::write(&words, "1\n00:00:01,000 --> 00:00:03,000\nTea\n").unwrap();
    film.subs = Some(convert::Subs {
        track: None,
        file: Some(words),
        delay: 0.0,
        scale: 1.0,
    });
    s.play(&film, 20.0);
    s.until("it plays from 20 s", |s| s.place() > 20.0);
    assert!(s.heard.contains(&Told::Ready) && s.heard.contains(&Told::Converting(false)));
    assert!(s.place() < 30.0, "{}", s.place());
    let load = s.tv.last("LOAD").unwrap();
    assert_eq!(load["media"]["contentType"], "video/mp4");
    assert_eq!(load["currentTime"], 20.0);
    let fetched = s.tv.state.lock().unwrap().fetched.clone();
    assert!(
        fetched
            .iter()
            .any(|(k, b)| k == "video/mp4" && b.len() == 65536)
    );
    assert!(
        fetched
            .iter()
            .any(|(k, b)| k.starts_with("text/vtt") && b.starts_with(b"WEBVTT"))
    );
    assert!(jobs(&film.path).is_empty());

    s.order(Order::Pause(true));
    s.until("paused", |s| s.tv.last("PAUSE").is_some());
    s.until_told(Told::Paused(true));
    s.order(Order::Seek(40.0, true));
    s.until("there", |s| (s.place() - 40.0).abs() < 0.5);
    assert_eq!(s.tv.last("SEEK").unwrap()["currentTime"], 40.0);
    s.order(Order::Speed(1.5));
    s.until("faster", |s| s.tv.last("SET_PLAYBACK_RATE").is_some());
    s.order(Order::Volume(70));
    s.until("louder", |s| s.tv.state.lock().unwrap().volume == 0.7);
    s.until_told(Told::Volume {
        percent: 70,
        muted: false,
        fixed: false,
    });
    s.show = None;
    s.until("it stops there", |s| s.tv.asked().contains(&"STOP".into()));
    assert!(!s.heard.iter().any(|t| matches!(t, Told::Over(_))));
}

/// AC-CAST-6: a film the TV can't take is made for it from the place it had; a seek past what is made starts there
/// again, one within goes to the TV alone. What was made is gone at the end.
#[test]
fn ac_cast_6_a_film_made_for_the_tv() {
    let mut s = Stage::new("made");
    let film = Film {
        length: 3600.0,
        ..s.film("old.avi")
    };
    s.set(|t| t.length = 3600.0);
    s.play(&film, 600.0);
    s.until_told(Told::Converting(true));
    s.until("it plays from 600 s", |s| s.place() > 600.0);
    let load = s.tv.last("LOAD").unwrap();
    assert_eq!(load["media"]["contentType"], serve::HLS);
    assert_eq!(load["currentTime"], 0.0);
    let made = jobs(&film.path);
    assert_eq!((made.len(), made[0].from), (1, Some(600.0)));
    let folder = made[0].out.parent().unwrap().to_path_buf();
    assert!(folder.starts_with(&s.dir));
    s.until("pieces", |s| {
        let t = s.tv.state.lock().unwrap();
        t.fetched.iter().any(|(k, _)| k == "video/mp2t")
    });

    s.order(Order::Seek(610.0, true));
    s.until("within", |s| s.tv.last("SEEK").is_some());
    assert_eq!(s.tv.last("SEEK").unwrap()["currentTime"], 10.0);
    s.until("there", |s| s.place() >= 610.0);
    s.order(Order::Seek(3000.0, true));
    s.until("far", |s| s.place() >= 3000.0);
    let made = jobs(&film.path);
    assert_eq!((made.len(), made[1].from), (2, Some(3000.0)));
    // (its maker clears up when it hears that it is over)
    s.until("the first try goes", |_| !folder.exists());

    // back before its start as well, and a drag asks once it rests
    for to in [500.0, 400.0, 300.0] {
        s.order(Order::Seek(to, false));
    }
    s.until("back", |s| s.place() >= 300.0 && s.place() < 400.0);
    let made = jobs(&film.path);
    assert_eq!((made.len(), made[2].from), (3, Some(300.0)));
    s.show = None;
    let cache = s.dir.join("cache");
    s.until("nothing stays", |_| {
        std::fs::read_dir(&cache).unwrap().next().is_none()
    });
}

/// AC-CAST-5: another sound or subtitle is the film sent again from the same place, once for several choices.
#[test]
fn ac_cast_5_another_choice_sends_it_again() {
    let mut s = Stage::new("again");
    let film = s.film("sea.mkv");
    s.play(&film, 10.0);
    s.until("it plays", |s| s.place() > 10.0);
    let late = |by: f64| Film {
        sound_delay: by,
        ..film.clone()
    };
    for by in [0.1, 0.2, 0.3] {
        s.order(Order::Film(late(by)));
    }
    s.until("again", |s| s.loads() == 2);
    s.until_told(Told::Converting(true));
    let made = jobs(&film.path);
    assert_eq!((made.len(), made[0].sound_delay), (1, 0.3));
    let from = made[0].from.unwrap();
    assert!((10.0..16.0).contains(&from), "{from}");
    // and as it was: the TV takes it as it is again
    s.order(Order::Film(film.clone()));
    s.until("as it was", |s| s.loads() == 3);
    let kind = s.tv.last("LOAD").unwrap()["media"]["contentType"].clone();
    assert_eq!(kind, "video/x-matroska");
}

/// AC-CAST-7: a TV that refuses the file gets it made; one that refuses that as well says so.
#[test]
fn ac_cast_7_refused_films_are_made() {
    let mut s = Stage::new("refused");
    let film = s.film("sea.mkv");
    s.set(|t| t.refuses.push("video/x-matroska".into()));
    s.play(&film, 5.0);
    s.until_told(Told::Converting(true));
    s.until("it plays", |s| s.place() > 5.0);
    s.set(|t| t.refuses.push(serve::HLS.into()));
    let other = s.film("old two.avi");
    s.play(&other, 0.0);
    s.until_told(Told::Over(Over::Refused));
}

/// AC-CAST-10: the end is told once; a looping film and a looping part start again there.
#[test]
fn ac_cast_10_the_end_and_the_loops() {
    let mut s = Stage::new("end");
    s.set(|t| t.length = 8.0);
    let film = Film {
        length: 8.0,
        ..s.film("short.mp4")
    };
    s.play(&film, 1.0);
    s.order(Order::Part(Some((1.0, 3.0))));
    s.until("the part again", |s| s.tv.last("SEEK").is_some());
    assert_eq!(s.tv.last("SEEK").unwrap()["currentTime"], 1.0);
    s.order(Order::Part(None));
    s.order(Order::Again(true));
    s.order(Order::Seek(6.5, true));
    s.until("the film again", |s| s.loads() == 2);
    assert_eq!(s.tv.last("LOAD").unwrap()["currentTime"], 0.0);
    assert!(!s.heard.contains(&Told::Ended));
    s.order(Order::Again(false));
    s.until("it plays", |s| s.place() < 2.0);
    s.order(Order::Seek(6.5, true));
    s.until_told(Told::Ended);
    // play starts it again from where the Player puts it
    s.order(Order::Seek(0.0, true));
    s.order(Order::Pause(false));
    s.until("once more", |s| s.loads() == 3);
}

/// AC-CAST-8: what somebody does at the TV is followed: pause, a jump, another app, the plug.
#[test]
fn ac_cast_8_the_tv_has_its_own_remote() {
    let mut s = Stage::new("remote");
    let film = s.film("sea.mp4");
    s.play(&film, 0.0);
    s.until("it plays", |s| s.place() > 0.5);
    s.set(|t| t.remote = Some(true));
    s.until_told(Told::Paused(true));
    s.set(|t| t.jump = Some(33.0));
    s.until("there", |s| (s.place() - 33.0).abs() < 1.0);
    s.set(|t| t.other = true);
    s.until_told(Told::Over(Over::Taken));

    let mut s = Stage::new("plug");
    s.play(&film, 0.0);
    s.until("it plays", |s| s.place() > 0.0);
    s.set(|t| t.vanish = true);
    s.until_told(Told::Over(Over::Gone));
}

/// AC-CAST-7: a film that can't be read or made ends it instead of leaving a dark TV.
#[test]
fn ac_cast_7_broken_films() {
    for name in ["torn.mp4", "broken old.avi"] {
        let mut s = Stage::new(name);
        let film = s.film(name);
        s.play(&film, 0.0);
        s.until_told(Told::Over(Over::Broken));
    }
}
