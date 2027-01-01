// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-DI-5 to 8: discs played by the real engine. The Blu-ray is written here byte by byte round two small films;
//! the DVD is made by `dvdauthor` and `genisoimage` where they are (a visible skip elsewhere).
#[path = "support/discs.rs"]
mod made;
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_player::disc::{Kind, Pick};
use lucidra_player::mpv::video::VideoMpv;
use lucidra_player::{VideoEngine, VideoEvent, VideoOptions};

struct Player {
    engine: VideoMpv,
    events: mpsc::Receiver<VideoEvent>,
}

impl Player {
    fn new() -> Player {
        let (to, events) = mpsc::channel();
        let options = VideoOptions {
            audio_out: Some("null".into()),
            ..VideoOptions::default()
        };
        let engine = VideoMpv::new(&options, move |e| {
            let _ = to.send(e);
        })
        .expect("mpv starts");
        Player { engine, events }
    }

    /// What the disc is said to be, and how long the part that opened is; or why it did not.
    fn open(&self, path: &Path, pick: Pick) -> (Option<(Kind, usize)>, Result<f64, String>) {
        self.engine.load_part(path, pick, 0.0, true);
        let (mut disc, until) = (None, Instant::now() + Duration::from_secs(20));
        loop {
            match (self.events).recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(VideoEvent::Disc {
                    disc: d, pick: p, ..
                }) => {
                    assert_eq!(p, pick);
                    disc = Some((d.kind, d.titles.len()));
                }
                Ok(VideoEvent::Loaded { path: p, duration }) => {
                    assert_eq!(p, path, "named as the app named it");
                    return (disc, Ok(duration.unwrap_or(0.0)));
                }
                Ok(VideoEvent::Failed { message, .. }) => return (disc, Err(message)),
                Ok(_) => {}
                Err(_) => panic!("nothing opened within 20 s"),
            }
        }
    }
}

fn run(program: &str, args: &[&str], dir: &Path) -> bool {
    (Command::new(program).args(args).current_dir(dir))
        .env("VIDEO_FORMAT", "PAL")
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn films(dir: &Path, secs: &[u32], args: &[&str], ext: &str) -> Vec<PathBuf> {
    (secs.iter().enumerate())
        .map(|(n, secs)| {
            let to = dir.join(format!("{:05}.{ext}", n + 1));
            let from = format!("testsrc2=size=352x288:rate=25:duration={secs}");
            let mut all = vec!["-v", "error", "-y", "-f", "lavfi", "-i", &from];
            all.extend(args);
            let name = to.to_string_lossy().into_owned();
            all.push(&name);
            assert!(run("ffmpeg", &all, dir), "ffmpeg");
            to
        })
        .collect()
}

/// AC-DI-5: a Blu-ray's folder plays at its longest title, and each title by itself.
#[test]
fn ac_di_5_a_blu_ray_folder_plays() {
    let _one = support::serial();
    if !support::mpv_here() || !support::need_ffmpeg() {
        return;
    }
    let dir = support::Dir::new("bluray");
    let disc = dir.0.join("NIGHT_HARBOUR");
    let stream = disc.join("BDMV/STREAM");
    std::fs::create_dir_all(&stream).unwrap();
    let secs = [2, 5];
    let args = [
        &["-c:v", "libx264", "-preset", "ultrafast", "-g", "25"][..],
        &["-pix_fmt", "yuv420p", "-mpegts_m2ts_mode", "1"],
        &["-mpegts_start_pid", "0x1011", "-f", "mpegts"],
    ]
    .concat();
    let made_films = films(&stream, &secs, &args, "m2ts");
    let probe = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=start_time", "-of"])
        .args(["csv=p=0"])
        .arg(&made_films[1])
        .output();
    let start = String::from_utf8(probe.expect("ffprobe").stdout).unwrap();
    let start: f64 = start
        .lines()
        .next()
        .unwrap()
        .trim_matches(',')
        .parse()
        .unwrap();
    let from = (start * 45_000.0) as u32;
    let to = |n: usize| from + secs[n] * 45_000;
    for (n, film) in made_films.iter().enumerate() {
        let packets = std::fs::metadata(film).unwrap().len() / 192;
        made::write(
            &disc.join("BDMV/CLIPINF"),
            &[(
                format!("{:05}.clpi", n + 1),
                made::clip(from, to(n), packets as u32),
            )],
        );
        let name = format!("{:05}", n + 1);
        made::write(
            &disc.join("BDMV/PLAYLIST"),
            &[(
                format!("{n:05}.mpls"),
                made::playlist(&[(&name, from, to(n))]),
            )],
        );
    }
    let p = Player::new();
    let (what, length) = p.open(&disc, Pick::Film);
    assert_eq!(what, Some((Kind::BluRay, 2)));
    assert!((length.expect("plays") - 5.0).abs() < 1.5);
    // (the folder inside it, and its other title)
    let (_, length) = p.open(&disc.join("BDMV"), Pick::Title(0));
    assert!(length.expect("plays") < 4.0);
    p.engine.shutdown();
}

/// AC-DI-6: a DVD: its image and its folder, its longest title first, and another by its number.
#[test]
fn ac_di_6_a_dvd_plays() {
    let _one = support::serial();
    if !support::mpv_here() || !support::need_ffmpeg() {
        return;
    }
    if !run("dvdauthor", &["--version"], Path::new("."))
        && !Path::new("/usr/bin/dvdauthor").exists()
    {
        eprintln!("SKIP a DVD played (no dvdauthor here)");
        return;
    }
    let dir = support::Dir::new("dvd");
    films(
        &dir.0,
        &[2, 6],
        &["-target", "pal-dvd", "-s", "352x288"],
        "mpg",
    );
    std::fs::write(
        dir.0.join("disc.xml"),
        "<dvdauthor><vmgm/><titleset><titles><pgc><vob file=\"00001.mpg\"/></pgc>\
         <pgc><vob file=\"00002.mpg\" chapters=\"0,0:03\"/></pgc></titles></titleset></dvdauthor>",
    )
    .unwrap();
    assert!(run("dvdauthor", &["-o", "out", "-x", "disc.xml"], &dir.0));
    let p = Player::new();
    let mut discs = vec![dir.0.join("out")];
    let args = [
        "-quiet",
        "-dvd-video",
        "-V",
        "COAST_ROAD",
        "-o",
        "disc.iso",
        "out",
    ];
    if run("genisoimage", &args, &dir.0) {
        discs.push(dir.0.join("disc.iso"));
    }
    for disc in discs {
        let (what, length) = p.open(&disc, Pick::Film);
        assert_eq!(what, Some((Kind::Dvd, 2)), "{disc:?}");
        assert!((length.expect("plays") - 6.0).abs() < 1.5, "{disc:?}");
        let (_, length) = p.open(&disc, Pick::Title(1));
        assert!(length.expect("plays") < 4.0, "{disc:?}");
    }
    p.engine.shutdown();
}

/// AC-DI-7: a folder that is no disc and an image of something else are not given to mpv.
#[test]
fn ac_di_7_what_is_no_disc_is_refused() {
    let _one = support::serial();
    if !support::mpv_here() {
        return;
    }
    let dir = support::Dir::new("nodisc");
    let image = dir.0.join("setup.iso");
    std::fs::write(&image, made::iso("SETUP", "BOOT", &[])).unwrap();
    let p = Player::new();
    for (path, why) in [(&image, "an image"), (&dir.0, "not a regular file")] {
        let (disc, answer) = p.open(path, Pick::Film);
        assert_eq!(disc, None);
        let message = answer.expect_err("refused");
        assert!(message.starts_with(why), "{message}");
    }
    p.engine.shutdown();
}
