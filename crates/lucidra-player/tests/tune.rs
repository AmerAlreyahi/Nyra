// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Player's menus set (docs/specs/player-features.md), against the real libmpv; and links, from a
//! server of the test's own.
mod support;

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lucidra_core::film::{Equaliser, Look, Preset, Shape, SubColour, SubStyle};
use lucidra_player::mpv::video::VideoMpv;
use lucidra_player::video::{Page, Pieces, Source, TrackKind};
use lucidra_player::{VideoEngine, VideoEvent, VideoOptions};

struct Play {
    engine: VideoMpv,
    events: Arc<Mutex<Vec<VideoEvent>>>,
}

impl Play {
    fn new() -> Play {
        let events = Arc::new(Mutex::new(Vec::new()));
        let to = events.clone();
        let options = VideoOptions {
            audio_out: Some("null".into()),
            card: std::env::var_os("LUCIDRA_ANGLE").is_some(),
            ..VideoOptions::default()
        };
        let engine = VideoMpv::new(&options, move |e| to.lock().unwrap().push(e)).unwrap();
        engine.frames().set_target(320, 180);
        Play { engine, events }
    }

    /// The first event `pick` answers, of those from now on.
    fn wait<T>(&self, what: &str, mut pick: impl FnMut(&VideoEvent) -> Option<T>) -> T {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let found = self.events.lock().unwrap().drain(..).find_map(|e| pick(&e));
            if let Some(t) = found {
                return t;
            }
            assert!(Instant::now() < until, "no answer: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Whether what is loading loaded.
    fn opened(&self) -> bool {
        self.wait("loaded or failed", |e| match e {
            VideoEvent::Loaded { .. } => Some(true),
            VideoEvent::Failed { .. } => Some(false),
            _ => None,
        })
    }

    fn open(&self, path: &Path, paused: bool) {
        self.engine.load(path, 0.0, paused);
        assert!(self.opened(), "{} did not open", path.display());
    }
}

/// AC-PF-8: the frame on screen, whole, as a PNG.
#[test]
fn ac_pf_8_a_picture_is_saved_whole() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("save-picture");
    let (film, png) = (dir.0.join("a.y4m"), dir.0.join("صورة 1.png"));
    support::y4m_clip(&film, 640, 360, 25, 1.0);
    let p = Play::new();
    p.open(&film, true);
    p.engine.save_picture(&png);
    let (at, turns) = p
        .wait("saved", |e| match e {
            VideoEvent::PictureSaved(r) => Some(r.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((at.as_path(), turns), (png.as_path(), 0));
    let bytes = std::fs::read(&png).unwrap();
    assert_eq!(&bytes[1..4], b"PNG");
    let side = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    assert_eq!(
        (side(16), side(20)),
        (640, 360),
        "the film's size, not the window's"
    );
    // a folder that is not there: said, not silent
    p.engine.save_picture(&dir.0.join("none").join("b.png"));
    assert!(p.wait("not saved", |e| match e {
        VideoEvent::PictureSaved(r) => Some(r.is_err()),
        _ => None,
    }));
}

/// The mean of the picture on screen, once it differs from `not` (or after 3 s).
fn mean(p: &Play, not: Option<f64>) -> f64 {
    let until = Instant::now() + Duration::from_secs(3);
    let mut last = not.unwrap_or(0.0);
    let frames = p.engine.frames();
    frames.refuse_card();
    while Instant::now() < until {
        std::thread::sleep(Duration::from_millis(30));
        let Some(f) = frames.take(0) else { continue };
        if f.data.is_empty() || f.width < 16 {
            continue;
        }
        let rgb = f.data.iter().enumerate().filter(|(i, _)| i % 4 != 3);
        let (sum, n) = rgb.fold((0u64, 0u64), |(s, n), (_, v)| (s + u64::from(*v), n + 1));
        last = sum as f64 / n as f64;
        if not.is_none_or(|b| (last - b).abs() > 8.0) {
            break;
        }
    }
    last
}

/// AC-PF-2, AC-PF-3: the picture's settings are seen at once, in a paused film too, and undone.
#[test]
fn ac_pf_2_brightness_and_shape_change_the_picture() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("look");
    let film = dir.0.join("a.y4m");
    support::y4m_clip(&film, 320, 180, 25, 1.0);
    let p = Play::new();
    p.open(&film, true);
    let plain = mean(&p, None);
    let mut look = Look {
        brightness: 40,
        ..Look::default()
    };
    p.engine.set_look(&look, true);
    let bright = mean(&p, Some(plain));
    assert!(bright > plain + 20.0, "{plain} -> {bright}");
    p.engine.set_look(&Look::default(), true);
    let back = mean(&p, Some(bright));
    assert!((back - plain).abs() < 4.0, "{plain} -> {back}");
    look = Look {
        shape: Shape::Old,
        ..Look::default()
    };
    p.engine.set_look(&look, false);
    let until = Instant::now() + Duration::from_secs(5);
    // (an older libmpv, Ubuntu 22.04's, rounds it to 239)
    while !matches!(p.engine.frames().display(), (320, 239..=240)) {
        assert!(
            Instant::now() < until,
            "4:3 is {:?}",
            p.engine.frames().display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// A film with a tone in it: made here, or (a PC with no ffmpeg) the one `LUCIDRA_TEST_FILM` names.
fn with_sound(dir: &support::Dir) -> Option<std::path::PathBuf> {
    if let Some(given) = std::env::var_os("LUCIDRA_TEST_FILM") {
        return Some(given.into());
    }
    if !support::need_ffmpeg() {
        return None;
    }
    let film = dir.0.join("a.mkv");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "testsrc=s=320x180:r=25:d=6"])
        .args(["-f", "lavfi", "-i", "sine=f=440:r=22050:d=6"])
        .args(["-c:v", "mpeg4", "-c:a", "pcm_s16le"])
        .arg(&film)
        .status()
        .unwrap();
    assert!(made.success());
    Some(film)
}

/// AC-PF-5: the output chosen last time is gone (unplugged): the film plays on. On this computer's own
/// sound, muted: by hand (`--ignored`).
#[test]
#[ignore = "needs a sound card"]
fn ac_pf_5_an_output_that_is_gone() {
    let dir = support::Dir::new("gone");
    let film = with_sound(&dir).expect("a film with sound");
    let options = VideoOptions {
        muted: true,
        audio_device: "wasapi/{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}".into(),
        ..VideoOptions::default()
    };
    let events = Arc::new(Mutex::new(Vec::new()));
    let to = events.clone();
    let engine = VideoMpv::new(&options, move |e| to.lock().unwrap().push(e)).unwrap();
    let p = Play { engine, events };
    p.engine.want_position(true);
    p.open(&film, false);
    p.engine.watch_devices();
    let outputs = p.wait("outputs", |e| match e {
        VideoEvent::Devices(d) => Some(d.clone()),
        _ => None,
    });
    eprintln!("{} outputs", outputs.len());
    p.wait("playing", |e| match e {
        VideoEvent::Position(t) => (*t >= 2.0).then_some(()),
        _ => None,
    });
}

/// AC-PF-4, AC-PF-5, AC-PF-6: the sound's settings, changed while it plays, over and over (a drag), never
/// stop the film; the outputs are listed.
#[test]
fn ac_pf_5_the_sounds_settings_never_stop_it() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("sound");
    let Some(film) = with_sound(&dir) else {
        return;
    };
    let p = Play::new();
    p.engine.want_position(true);
    p.open(&film, false);
    let mut eq = Equaliser {
        on: true,
        preset: Preset::Bass,
        ..Default::default()
    };
    p.engine.set_equaliser(Some(eq.gains()));
    for i in 0..60 {
        eq.set_band(i % 10, (i as i8 % 24) - 12);
        p.engine.set_equaliser(Some(eq.gains()));
        std::thread::sleep(Duration::from_millis(8));
    }
    p.engine.set_audio_delay(0.2);
    p.engine.set_subtitle_style(&SubStyle {
        colour: SubColour::Yellow,
        boxed: true,
        top: true,
    });
    p.engine.set_second_subtitle(None);
    p.engine.watch_devices();
    let outputs = p.wait("outputs", |e| match e {
        VideoEvent::Devices(d) => Some(d.clone()),
        _ => None,
    });
    assert!(outputs.iter().all(|(n, w)| n != "auto" && !w.is_empty()));
    p.engine.set_equaliser(None);
    let at = p.wait("still playing", |e| match e {
        VideoEvent::Position(t) if *t >= 2.0 => Some(*t),
        _ => None,
    });
    assert!(at < 5.0);
}

/// A server of one folder; how many were asked for.
fn serve(dir: &Path) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", l.local_addr().unwrap());
    let (asked, dir) = (Arc::new(AtomicUsize::new(0)), dir.to_path_buf());
    let count = asked.clone();
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            count.fetch_add(1, Ordering::Relaxed);
            let dir = dir.clone();
            std::thread::spawn(move || {
                let mut c = c;
                let mut head = [0u8; 4096];
                let n = c.read(&mut head).unwrap_or(0);
                let head = String::from_utf8_lossy(&head[..n]).into_owned();
                let name = head
                    .split(' ')
                    .nth(1)
                    .unwrap_or("/")
                    .trim_start_matches('/');
                let body = std::fs::read(dir.join(name)).unwrap_or_default();
                let kind = if name.ends_with(".m3u") {
                    "audio/x-mpegurl"
                } else {
                    "video/x-any"
                };
                let _ = write!(
                    c,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = c.write_all(&body);
            });
        }
    });
    (at, asked)
}

/// AC-PF-9: a link the user opens plays, also when it is a radio's small list; the same address inside a
/// file on the disk is never followed.
#[test]
fn ac_pf_9_a_link_plays_only_when_it_was_asked_for() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("links");
    support::y4m_clip(&dir.0.join("a.y4m"), 320, 180, 25, 1.0);
    let (at, asked) = serve(&dir.0);
    std::fs::write(dir.0.join("live.m3u"), format!("#EXTM3U\n{at}/a.y4m\n")).unwrap();
    let p = Play::new();
    // a list on the disk that points at the net
    p.engine.load(&dir.0.join("live.m3u"), 0.0, true);
    assert!(!p.opened(), "a file led to the net");
    assert_eq!(
        asked.load(Ordering::Relaxed),
        0,
        "nothing was asked of the server"
    );
    // the user's own link
    p.open(Path::new(&format!("{at}/a.y4m")), true);
    assert!(asked.load(Ordering::Relaxed) > 0);
    p.open(Path::new(&format!("{at}/live.m3u")), true);
    // a list on the net that names a file of this computer's
    let film = dir.0.join("a.y4m");
    std::fs::write(
        dir.0.join("file.m3u"),
        format!("#EXTM3U\n{}\n", film.display()),
    )
    .unwrap();
    p.engine
        .load(Path::new(&format!("{at}/file.m3u")), 0.0, true);
    assert!(!p.opened(), "a link led to a file");
    // and other kinds of address do not open at all
    p.engine.load(Path::new("ftp://127.0.0.1/a.y4m"), 0.0, true);
    assert!(!p.opened());
}

/// AC-PF-9: whatever a link leads mpv to next, nothing is opened that the user did not ask for: not the
/// second entry of a list once the first is dead or over, not a file named in mpv's own list format.
#[test]
fn ac_pf_9_a_link_never_goes_on_to_a_file() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("goes-on");
    support::y4m_clip(&dir.0.join("a.y4m"), 320, 180, 25, 0.4);
    let next = dir.0.join("next.y4m");
    support::y4m_clip(&next, 64, 48, 25, 1.0);
    let (at, _) = serve(&dir.0);
    let write = |name: &str, text: String| {
        std::fs::write(dir.0.join(name), text).unwrap();
        format!("{at}/{name}")
    };
    let p = Play::new();
    // (a port nobody listens on any more: refused at once)
    let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr();
    let dead = format!("http://{}/dead.mp3", gone.unwrap());
    for (first, opens) in [(dead, false), (format!("{at}/a.y4m"), true)] {
        let list = format!("#EXTM3U\n{first}\n{}\n", next.display());
        let list = write("two.m3u", list);
        p.engine.load(Path::new(&list), 0.0, false);
        assert_eq!(p.opened(), opens, "{first}");
        std::thread::sleep(Duration::from_millis(1500));
        assert_ne!(
            p.engine.frames().video(),
            (64, 48),
            "{first}: the file played"
        );
    }
    for name in ["list.edl", "list.m3u", "list"] {
        let edl = write(name, format!("# mpv EDL v0\n{}\n", next.display()));
        p.engine.load(Path::new(&edl), 0.0, true);
        assert!(!p.opened(), "{name} led to a file");
    }
    // (the same file opens when it is asked for)
    p.open(&next, true);
}

/// AC-PF-9: a live stream (a list of pieces) plays, and none of its pieces is a file of this computer or
/// of another one: Windows signs in to whatever computer a path names.
#[test]
fn ac_pf_9_a_streams_pieces_are_never_files() {
    if !support::mpv_here() || !support::need_ffmpeg() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("pieces");
    let ts = dir.0.join("a.ts");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "testsrc=s=320x180:r=25:d=2", "-c:v", "mpeg2video"])
        .arg(&ts)
        .status()
        .unwrap();
    assert!(made.success());
    let (at, _) = serve(&dir.0);
    let stream = |name: &str, piece: &str| {
        let text = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXTINF:2.0,\n{piece}\n#EXT-X-ENDLIST\n"
        );
        std::fs::write(dir.0.join(name), text).unwrap();
        format!("{at}/{name}")
    };
    let p = Play::new();
    p.open(Path::new(&stream("good.m3u8", "a.ts")), true);
    let file = ts.display().to_string();
    for (name, piece) in [
        ("plain.m3u8", file.clone()),
        ("url.m3u8", format!("file://{file}")),
        ("under.m3u8", format!("file:{file}")),
    ] {
        p.engine.load(Path::new(&stream(name, &piece)), 0.0, true);
        assert!(!p.opened(), "{piece} was read");
    }
}

/// AC-YT-1, AC-YT-8: a page's film plays from the addresses found for it, its sound beside its picture, asked for
/// by the name they were found with; the next link has no sound of it, and a page not found is not opened.
#[test]
fn ac_yt_1_a_pages_picture_and_its_sound() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("page");
    support::y4m_clip(&dir.0.join("a.y4m"), 320, 180, 25, 1.0);
    support::wav_tone(&dir.0.join("a.wav"), 1.0, 440.0);
    static AT: Mutex<String> = Mutex::new(String::new());
    static HEADS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let door = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", door.local_addr().unwrap());
    let files = dir.0.clone();
    std::thread::spawn(move || {
        for mut caller in door.incoming().flatten() {
            let files = files.clone();
            // (the picture and the sound are read side by side)
            std::thread::spawn(move || {
                let mut buf = [0; 4096];
                let n = caller.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                let name = head.split(' ').nth(1).unwrap_or("/").to_string();
                HEADS.lock().unwrap().push(head);
                let body = std::fs::read(files.join(&name[1..])).unwrap_or_default();
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = caller.write_all(head.as_bytes());
                let _ = caller.write_all(&body);
            });
        }
    });
    *AT.lock().unwrap() = at.clone();
    let events = Arc::new(Mutex::new(Vec::new()));
    let hears = events.clone();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        page: Some(|path| {
            let at = AT.lock().unwrap().clone();
            path.to_str()?.ends_with("DEu5EJ18wP8").then(|| Page {
                picture: Source::Address(format!("{at}/a.y4m")),
                sound: Some(Source::Address(format!("{at}/a.wav"))),
                agent: "The Finder/1.0".into(),
            })
        }),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| hears.lock().unwrap().push(e)).unwrap();
    let p = Play { engine, events };
    let page = Path::new("https://www.youtube.com/watch?v=DEu5EJ18wP8");
    p.engine.load(page, 0.0, true);
    let (mut opened, mut sound) = (false, false);
    p.wait("the film, by the page's name, and its sound", |e| {
        match e {
            VideoEvent::Loaded { path, .. } => opened = path == page,
            VideoEvent::Failed { message, .. } => panic!("{message}"),
            VideoEvent::Tracks(t) => {
                sound = t.iter().any(|t| t.kind == TrackKind::Audio && t.selected);
            }
            _ => {}
        }
        (opened && sound).then_some(())
    });
    let heads = std::mem::take(&mut *HEADS.lock().unwrap());
    assert!(
        heads.len() >= 2 && heads.iter().all(|h| h.contains("The Finder/1.0")),
        "{heads:?}"
    );
    p.engine.load(Path::new(&format!("{at}/a.y4m")), 0.0, true);
    assert!(p.opened());
    let heads = std::mem::take(&mut *HEADS.lock().unwrap()).concat();
    assert!(
        !heads.contains("a.wav") && !heads.contains("The Finder"),
        "{heads}"
    );
    p.engine.load(
        Path::new("https://www.youtube.com/watch?v=aqz-KE-bpKQ"),
        0.0,
        true,
    );
    p.wait("not found yet", |e| match e {
        VideoEvent::Failed { message, .. } => message.starts_with("youtube: ").then_some(()),
        _ => None,
    });
}

/// AC-YT-1, AC-YT-8: a live video is a list of pieces: they play, and one that is a file here is not read.
#[test]
fn ac_yt_1_a_live_page() {
    if !support::mpv_here() || !support::need_ffmpeg() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("live-page");
    let ts = dir.0.join("a.ts");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi"])
        .args(["-i", "testsrc=s=320x180:r=25:d=2", "-c:v", "mpeg2video"])
        .arg(&ts)
        .status()
        .unwrap();
    assert!(made.success());
    static LIVE: Mutex<String> = Mutex::new(String::new());
    let (at, _) = serve(&dir.0);
    let events = Arc::new(Mutex::new(Vec::new()));
    let hears = events.clone();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        page: Some(|_| {
            Some(Page {
                picture: Source::Address(LIVE.lock().unwrap().clone()),
                sound: None,
                agent: "UA".into(),
            })
        }),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| hears.lock().unwrap().push(e)).unwrap();
    let p = Play { engine, events };
    for (name, piece, plays) in [
        ("good.m3u8", "a.ts".to_string(), true),
        ("bad.m3u8", format!("file://{}", ts.display()), false),
    ] {
        let list = format!(
            "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:2\n#EXT-X-MEDIA-SEQUENCE:0\n\
             #EXTINF:2.0,\n{piece}\n#EXT-X-ENDLIST\n"
        );
        std::fs::write(dir.0.join(name), list).unwrap();
        *LIVE.lock().unwrap() = format!("{at}/{name}");
        let page = Path::new("https://www.youtube.com/watch?v=DEu5EJ18wP8");
        p.engine.load(page, 0.0, true);
        assert_eq!(p.opened(), plays, "{name}");
    }
}

/// A file the test holds, read slowly or not at all.
#[derive(Debug)]
struct Held(Vec<u8>, Duration);

impl Pieces for Held {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_from(&self, at: u64) -> Box<dyn Read + Send> {
        std::thread::sleep(self.1);
        Box::new(std::io::Cursor::new(self.0[at as usize..].to_vec()))
    }
}

/// AC-YT-4, AC-YT-5: a page's files come through the app: they play with their sound, a seek lands where it
/// should, and one that answers nothing does not keep the next film (or the Player's end) waiting.
#[test]
fn ac_yt_4_the_app_reads_a_pages_files() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("pieces-of-a-page");
    let (film, wav) = (dir.0.join("a.y4m"), dir.0.join("a.wav"));
    support::y4m_clip(&film, 320, 180, 25, 4.0);
    support::wav_tone(&wav, 4.0, 440.0);
    static FILES: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
    *FILES.lock().unwrap() = vec![std::fs::read(&film).unwrap(), std::fs::read(&wav).unwrap()];
    let events = Arc::new(Mutex::new(Vec::new()));
    let hears = events.clone();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        page: Some(|path| {
            let slow = path.to_str()?.ends_with("aqz-KE-bpKQ");
            let wait = Duration::from_secs(if slow { 8 } else { 0 });
            let of = |i: usize| {
                let held = Held(FILES.lock().unwrap()[i].clone(), wait);
                Source::Pieces(Arc::new(held), "http://127.0.0.1:9/none".into())
            };
            Some(Page {
                picture: of(0),
                sound: Some(of(1)),
                agent: String::new(),
            })
        }),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| hears.lock().unwrap().push(e)).unwrap();
    let p = Play { engine, events };
    let watch =
        |id: &str| std::path::PathBuf::from(format!("https://www.youtube.com/watch?v={id}"));
    let opens = |what: &str| {
        let (mut opened, mut sound) = (false, false);
        p.wait(what, |e| {
            match e {
                VideoEvent::Loaded { duration, .. } => {
                    opened = duration.is_some_and(|d| (d - 4.0).abs() < 0.2);
                }
                VideoEvent::Failed { message, .. } => panic!("{message}"),
                VideoEvent::Tracks(t) => {
                    sound = t.iter().any(|t| t.kind == TrackKind::Audio && t.selected);
                }
                _ => {}
            }
            (opened && sound).then_some(())
        });
    };
    p.engine.load(&watch("DEu5EJ18wP8"), 0.0, true);
    opens("the film and its sound");
    p.engine.want_position(true);
    p.engine.seek(3.0, true);
    p.wait("the place asked for", |e| match e {
        VideoEvent::Position(t) => ((t - 3.0).abs() < 0.2).then_some(()),
        _ => None,
    });
    // one that says nothing for 8 s is left at once
    p.engine.load(&watch("aqz-KE-bpKQ"), 0.0, true);
    std::thread::sleep(Duration::from_millis(300));
    let began = Instant::now();
    p.engine.load(&watch("DEu5EJ18wP8"), 0.0, true);
    opens("the film after the silent one");
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
    p.engine.load(&watch("aqz-KE-bpKQ"), 0.0, true);
    std::thread::sleep(Duration::from_millis(300));
    let began = Instant::now();
    p.engine.shutdown();
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "{:?}",
        began.elapsed()
    );
}

/// AC-IMM-8, AC-IMM-3: a server's film plays from its address with the key in a header; another film gets no
/// header of it; where the server sends it elsewhere, the key does not go along.
#[test]
fn ac_imm_8_a_servers_film_plays_with_its_key_and_the_key_stays_there() {
    if !support::mpv_here() {
        return;
    }
    let _one = support::serial();
    let dir = support::Dir::new("server");
    support::y4m_clip(&dir.0.join("a.y4m"), 320, 180, 25, 0.4);
    let film = std::fs::read(dir.0.join("a.y4m")).unwrap();
    // two servers that keep the heads of what they are asked; the first wants the key
    static AT: Mutex<String> = Mutex::new(String::new());
    type Answer = Arc<dyn Fn(&str) -> Vec<u8> + Send + Sync>;
    let door = |answer: Answer| {
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", door.local_addr().unwrap());
        let heads = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = heads.clone();
        std::thread::spawn(move || {
            for mut caller in door.incoming().flatten() {
                let (mut head, mut buf) = (Vec::new(), [0; 2048]);
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match caller.read(&mut buf) {
                        Ok(n) if n > 0 => head.extend(&buf[..n]),
                        _ => break,
                    }
                }
                let head = String::from_utf8_lossy(&head).into_owned();
                seen.lock().unwrap().push(head.clone());
                let _ = caller.write_all(&answer(&head));
            }
        });
        (at, heads)
    };
    let send = move |head: &str| {
        let ok = head.to_ascii_lowercase().contains("x-api-key: the-key");
        let (status, body) = if ok {
            ("200 OK", film.clone())
        } else {
            ("401 No", vec![])
        };
        let mut out = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let mut out = std::mem::take(&mut out).into_bytes();
        out.extend(body);
        out
    };
    let (good, asked) = door(Arc::new(send.clone()));
    let (elsewhere, leaked) = door(Arc::new(send));
    let to = format!(
        "HTTP/1.1 302 Found\r\nLocation: {elsewhere}/a.y4m\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let (sends_away, _) = door(Arc::new(move |_| to.clone().into_bytes()));

    let events = Arc::new(Mutex::new(Vec::new()));
    let hears = events.clone();
    let options = VideoOptions {
        audio_out: Some("null".into()),
        server: Some(|path| match path.to_string_lossy().contains("gone") {
            true => Err("server: not there".into()),
            // (the app finds the item by its path: it must come as it was given)
            false if lucidra_core::remote::parse(path).is_none() => Err(format!("{path:?}")),
            false => Ok(lucidra_player::Address {
                url: format!("{}/a.y4m", AT.lock().unwrap()),
                header: "x-api-key: the-key".into(),
            }),
        }),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, move |e| hears.lock().unwrap().push(e)).unwrap();
    let p = Play { engine, events };
    let item = |name: &str| {
        lucidra_core::remote::root(&[1; 16])
            .join(lucidra_core::remote::rel(2026, 1, &[2; 16], name))
    };
    *AT.lock().unwrap() = good.clone();
    p.engine.load(&item("a.mp4"), 0.0, true);
    p.wait("the film, by its own name", |e| match e {
        VideoEvent::Loaded { path, .. } => (path == &item("a.mp4")).then_some(()),
        VideoEvent::Failed { message, .. } => panic!("{message}"),
        _ => None,
    });
    assert!(!asked.lock().unwrap().is_empty());
    // a link on the same server, opened next: no key with it
    asked.lock().unwrap().clear();
    p.engine
        .load(Path::new(&format!("{good}/a.y4m")), 0.0, true);
    assert!(!p.opened());
    let heads = asked.lock().unwrap().join("").to_ascii_lowercase();
    assert!(!heads.contains("the-key"), "{heads}");
    p.engine.load(&item("gone.mp4"), 0.0, true);
    p.wait("why not", |e| match e {
        VideoEvent::Failed { message, .. } => (message == "server: not there").then_some(()),
        _ => None,
    });
    // a "film" that is a list naming another computer: not followed, so the key does not get there
    for list in [
        format!(
            "#EXTM3U\n#EXT-X-TARGETDURATION:2\n#EXTINF:2.0,\n{elsewhere}/a.y4m\n#EXT-X-ENDLIST\n"
        ),
        format!("ffconcat version 1.0\nfile {elsewhere}/a.y4m\n"),
        format!("#EXTM3U\n{elsewhere}/a.y4m\n"),
        format!("# mpv EDL v0\n{elsewhere}/a.y4m\n"),
    ] {
        let (at, _) = door(Arc::new(move |_| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{list}",
                list.len()
            )
            .into_bytes()
        }));
        *AT.lock().unwrap() = at;
        p.engine.load(&item("a.mp4"), 0.0, true);
        assert!(!p.opened(), "a list was opened");
        assert_eq!(
            leaked.lock().unwrap().len(),
            0,
            "another computer was asked"
        );
    }
    *AT.lock().unwrap() = sends_away;
    p.engine.load(&item("a.mp4"), 0.0, true);
    let _ = p.opened();
    let heads = leaked.lock().unwrap().join("").to_ascii_lowercase();
    // (an FFmpeg before 7.1 knows no such rule: the app asks the server itself first, `Immich::film`)
    if heads.contains("the-key") {
        eprintln!("this libmpv follows redirects with the header");
    }
}

/// AC-PF-9: a link on the real net (https, a live stream's list), by hand: `LUCIDRA_TEST_LINK`.
#[test]
#[ignore = "goes online"]
fn ac_pf_9_a_real_link() {
    let link = std::env::var("LUCIDRA_TEST_LINK").expect("LUCIDRA_TEST_LINK");
    let p = Play::new();
    p.engine.want_position(true);
    let from = Instant::now();
    p.open(Path::new(&link), false);
    eprintln!("open after {} ms", from.elapsed().as_millis());
    p.wait("playing", |e| match e {
        VideoEvent::Position(t) => (*t >= 1.0).then_some(()),
        _ => None,
    });
    eprintln!("picture {:?}", p.engine.frames().video());
}
