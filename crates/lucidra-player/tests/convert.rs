// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/cut-convert.md: a part of a film as a file of its own, made by the helper process.
//!
//! Runs where libmpv loads and ffmpeg makes the film; elsewhere a visible `SKIP`, unless
//! `LUCIDRA_REQUIRE_MPV=1`.
mod support;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use lucidra_player::mpv::convert::child::{save, set_executable};
use lucidra_player::mpv::convert::{Fail, Job, Kind, Subs};
use support::{Dir, serial};

/// 30 s of 640x360 at 25 a second, a key picture every 3 s, with two sounds and a subtitle.
fn film(dir: &Dir, more: &[&str]) -> PathBuf {
    let srt = dir.0.join("film.srt");
    support::srt(&srt, "HELLO");
    let out = dir.0.join("film.mkv");
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=640x360:rate=25:duration=30")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=30"])
        .args(["-f", "lavfi", "-i", "sine=frequency=880:duration=30"])
        .args(["-map", "0", "-map", "1", "-map", "2"])
        .args(["-c:v", "libx264", "-preset", "ultrafast", "-g", "75"])
        .args([
            "-keyint_min",
            "75",
            "-sc_threshold",
            "0",
            "-pix_fmt",
            "yuv420p",
        ])
        .args(["-c:a", "aac"])
        .args(more)
        .arg(&out)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg makes the film");
    out
}

fn ready() -> bool {
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_lucidra-convert")),
        Vec::new(),
    );
    support::need_ffmpeg() && support::mpv_here()
}

fn job(film: &Path, from: f64, to: f64, kind: Kind) -> Job {
    Job {
        film: film.into(),
        out: PathBuf::new(),
        from: Some(from),
        to: Some(to),
        kind,
        sound: Some(1),
        sound_file: None,
        sound_delay: 0.0,
        subs: None,
        turns: 0,
    }
}

/// What ffprobe says of a file: `entries` as it names them, one line for each stream.
fn about(file: &Path, entries: &str) -> String {
    let out = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", entries, "-of", "csv=p=0"])
        .arg(file)
        .output()
        .expect("ffprobe");
    // (the sound may come before the picture or after it)
    let out = String::from_utf8_lossy(&out.stdout);
    let mut lines: Vec<&str> = out.split_whitespace().collect();
    lines.sort_unstable_by(|a, b| b.cmp(a));
    lines.join("\n")
}

fn length(file: &Path) -> f64 {
    about(file, "format=duration").parse().expect("a length")
}

fn make(job: Job, dir: &Dir) -> Result<PathBuf, Fail> {
    save(job, &dir.0.join("made"), "Clip", &|| false, &mut |_| {})
}

/// The names in the folder the files go to.
fn left(dir: &Dir) -> Vec<String> {
    let mut v: Vec<_> = std::fs::read_dir(dir.0.join("made"))
        .map(|d| {
            d.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// AC-CV-4, 5, 6: every kind comes out as what it says, as long as the part, and never larger than the film.
#[test]
fn ac_cv_5_every_kind_is_what_it_says() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = Dir::new("convert-kinds");
    let film = film(&dir, &[]);
    let near = |file: &Path, want: f64| {
        let is = length(file);
        assert!((is - want).abs() < 0.35, "{}: {is} s", file.display());
    };

    let mut told = Vec::new();
    let mp4 = save(
        job(&film, 10.4, 16.4, Kind::Video { side: 240 }),
        &dir.0.join("made"),
        "Clip",
        &|| false,
        &mut |p| told.push(p),
    )
    .expect("an MP4");
    assert_eq!(
        about(&mp4, "stream=codec_name,width,height,pix_fmt"),
        "h264,426,240,yuv420p\naac"
    );
    near(&mp4, 6.0);
    assert!(!told.is_empty() && told.is_sorted(), "{told:?}");

    let big = make(job(&film, 0.0, 2.0, Kind::Video { side: 1080 }), &dir).expect("an MP4");
    assert_eq!(about(&big, "stream=width,height").trim(), "640,360");
    assert_eq!(left(&dir), ["Clip (2).mp4", "Clip.mp4"]);

    let mp3 = make(job(&film, 5.0, 12.0, Kind::Mp3), &dir).expect("an MP3");
    assert_eq!(about(&mp3, "stream=codec_name,channels"), "mp3,2");
    near(&mp3, 7.0);
    let m4a = make(job(&film, 5.0, 12.0, Kind::M4a), &dir).expect("an M4A");
    assert_eq!(about(&m4a, "stream=codec_name,channels"), "aac,2");
    near(&m4a, 7.0);

    let gif = Kind::Gif {
        width: 320,
        fps: 10,
    };
    let gif = make(job(&film, 3.0, 6.0, gif), &dir).expect("a GIF");
    assert_eq!(about(&gif, "stream=codec_name,width,height"), "gif,320,180");
    near(&gif, 3.0);
}

/// AC-CV-3: the same quality is the same picture, untouched, from the key picture before the start.
#[test]
fn ac_cv_3_same_quality_moves_the_picture_and_makes_nothing() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = Dir::new("convert-same");
    let film = film(&dir, &[]);
    let t = Instant::now();
    let mut j = job(&film, 10.0, 16.0, Kind::Same);
    j.sound = Some(2);
    let made = make(j, &dir).expect("a copy");
    assert_eq!(made.extension().unwrap(), "mkv");
    assert_eq!(
        about(&made, "stream=codec_name,width,height"),
        "h264,640,360\naac"
    );
    let is = length(&made);
    assert!((6.0..11.0).contains(&is), "{is} s");
    eprintln!("same quality: {is} s in {:?}", t.elapsed());

    // all of it: to the very end
    let mut j = job(&film, 0.0, 0.0, Kind::Same);
    (j.from, j.to) = (None, None);
    let made = make(j, &dir).expect("a copy of all of it");
    assert!((length(&made) - 30.0).abs() < 0.5, "{}", length(&made));
    assert_eq!(left(&dir), ["Clip (2).mkv", "Clip.mkv"]);
}

/// The mean brightness of the made file's lower fifth, over its whole length.
fn bottom(file: &Path) -> f64 {
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(file)
        .args(["-vf", "crop=iw:ih/5:0:ih*4/5,format=gray"])
        .args(["-f", "rawvideo", "-"])
        .output()
        .expect("ffmpeg");
    out.stdout.iter().map(|b| f64::from(*b)).sum::<f64>() / out.stdout.len().max(1) as f64
}

/// AC-CV-7: subtitles from a file beside the film are drawn in, and a turned film comes out turned.
#[test]
fn ac_cv_7_subtitles_and_turns_are_in_the_picture() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = Dir::new("convert-subs");
    let film = film(&dir, &["-vf", "drawbox=t=fill:color=black"]);
    let kind = Kind::Video { side: 360 };
    let plain = make(job(&film, 0.0, 2.0, kind), &dir).expect("without");
    let mut j = job(&film, 0.0, 2.0, kind);
    j.subs = Some(Subs {
        track: None,
        file: Some(dir.0.join("film.srt")),
        delay: 0.0,
        scale: 1.0,
    });
    let with = make(j, &dir).expect("with");
    let (a, b) = (bottom(&plain), bottom(&with));
    assert!(b > a + 1.0, "no subtitles in the picture: {a} {b}");

    let mut j = job(&film, 0.0, 2.0, kind);
    j.turns = 1;
    let turned = make(j, &dir).expect("turned");
    assert_eq!(about(&turned, "stream=width,height").trim(), "360,640");
}

/// AC-CV-8: a stopped save leaves nothing behind, and the next one works; so does one that can't be made.
#[test]
fn ac_cv_8_a_stopped_or_broken_save_leaves_nothing() {
    let _one = serial();
    if !ready() {
        return;
    }
    let dir = Dir::new("convert-stop");
    let film = film(&dir, &[]);
    for kind in [Kind::Video { side: 360 }, Kind::Same] {
        let t = Instant::now();
        let out = save(
            job(&film, 0.0, 30.0, kind),
            &dir.0.join("made"),
            "Clip",
            &|| t.elapsed() > Duration::from_millis(250),
            &mut |_| {},
        );
        // (a copy may be done by then: then it is whole)
        if let Ok(p) = &out {
            assert_eq!(kind, Kind::Same);
            std::fs::remove_file(p).unwrap();
        } else {
            assert_eq!(out, Err(Fail::Cancelled));
        }
        assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
        assert_eq!(left(&dir), [""; 0]);
    }
    let gone = job(&dir.0.join("gone.mkv"), 0.0, 1.0, Kind::Mp3);
    assert_eq!(make(gone, &dir), Err(Fail::NotAFile));
    let text = dir.0.join("text.mkv");
    std::fs::write(&text, "no film").unwrap();
    assert_eq!(
        make(job(&text, 0.0, 1.0, Kind::Video { side: 360 }), &dir),
        Err(Fail::Failed)
    );
    assert_eq!(left(&dir), [""; 0]);
    // (the folder is a file: it can't be written to)
    let out = save(
        job(&film, 0.0, 1.0, Kind::Mp3),
        &text,
        "Clip",
        &|| false,
        &mut |_| {},
    );
    assert_eq!(out, Err(Fail::Disk));
    assert!(make(job(&film, 0.0, 1.0, Kind::Mp3), &dir).is_ok());
}
