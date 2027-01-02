// SPDX-License-Identifier: GPL-3.0-or-later
//! docs/specs/cast.md, the whole way: a real film, the app's own helper that makes it again, and a stand-in TV that
//! speaks the protocol and fetches over the network. What arrived there is then looked at with ffprobe.
//!
//! Runs where libmpv loads and ffmpeg makes the film; elsewhere a visible `SKIP`. `LUCIDRA_REQUIRE_MPV=1`: libmpv
//! must be there.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use lucidra_app::cast::Film;
use lucidra_app::cast::show::{Order, Show, Told, Tools};
use lucidra_player::mpv::convert::child::set_executable;
use lucidra_sources::cast::{Tv, fake};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn ready() -> bool {
    if let Err(e) = lucidra_player::mpv::library() {
        assert!(
            std::env::var("LUCIDRA_REQUIRE_MPV").as_deref() != Ok("1"),
            "LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}"
        );
        eprintln!("SKIP: no libmpv here: {e}");
        return false;
    }
    let ffmpeg =
        (Command::new("ffmpeg").arg("-version").output()).is_ok_and(|o| o.status.success());
    if !ffmpeg {
        eprintln!("SKIP: no ffmpeg on PATH");
    }
    ffmpeg
}

/// 20 s of 320x180 with a sound, in the given codecs.
fn film(out: &Path, codecs: &[&str]) {
    let ok = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc2=size=320x180:rate=25:duration=20")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=20"])
        .args(["-pix_fmt", "yuv420p"])
        .args(codecs)
        .arg(out)
        .status()
        .is_ok_and(|s| s.success());
    assert!(ok, "ffmpeg makes the film");
}

/// AC-CAST-3, 5, 6: an MP4 arrives as the very file, an old AVI as pieces a Chromecast plays, and both start at once.
#[test]
fn ac_cast_6_the_whole_way_to_a_tv() {
    if !ready() {
        return;
    }
    set_executable(
        PathBuf::from(env!("CARGO_BIN_EXE_nyra")),
        vec!["--convert-helper".into()],
    );
    let dir = Dir(std::env::temp_dir().join(format!("nyra-cast-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let (new, old) = (dir.0.join("new.mp4"), dir.0.join("old.avi"));
    film(
        &new,
        &["-c:v", "libx264", "-preset", "ultrafast", "-c:a", "aac"],
    );
    film(&old, &["-c:v", "mpeg4", "-c:a", "mp2"]);

    for (path, kind) in [(&new, "video/mp4"), (&old, "video/mp2t")] {
        let tv = fake::Tv::new();
        tv.state.lock().unwrap().length = 20.0;
        let (to, told) = mpsc::channel();
        let tools = Tools {
            cache: dir.0.join("cache"),
            ..Tools::own().expect("a cache folder")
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
        show.order(Order::Opening {
            at: 2.0,
            paused: false,
        });
        show.order(Order::Film(Film {
            path: path.clone(),
            title: "Shoreline".into(),
            length: 20.0,
            sound: Some(1),
            sound_file: None,
            sound_delay: 0.0,
            subs: None,
            turns: 0,
        }));
        let end = Instant::now() + Duration::from_secs(60);
        let mut heard = Vec::new();
        while !heard
            .iter()
            .any(|t| matches!(t, Told::Place(p) if *p > 2.0))
        {
            assert!(Instant::now() < end, "{kind}: {heard:?}, {:?}", tv.asked());
            if let Ok(t) = told.recv_timeout(Duration::from_millis(50)) {
                heard.push(t);
            }
        }
        assert!(heard.contains(&Told::Converting(kind == "video/mp2t")));
        assert!(!heard.iter().any(|t| matches!(t, Told::Over(_))));
        let bytes = loop {
            let all = tv.state.lock().unwrap().fetched.clone();
            if let Some((_, b)) = all.into_iter().find(|(k, _)| k == kind) {
                break b;
            }
            assert!(Instant::now() < end, "{kind} is fetched");
            std::thread::sleep(Duration::from_millis(20));
        };
        if kind == "video/mp4" {
            let whole = std::fs::read(path).unwrap();
            assert!(!bytes.is_empty() && whole.starts_with(&bytes));
        } else {
            let piece = dir.0.join("piece.ts");
            std::fs::write(&piece, &bytes).unwrap();
            let seen = Command::new("ffprobe")
                .args(["-v", "error", "-show_entries"])
                .args(["stream=codec_name,width,height,pix_fmt", "-of", "csv=p=0"])
                .arg(&piece)
                .output()
                .unwrap();
            let seen = String::from_utf8_lossy(&seen.stdout).into_owned();
            assert!(
                seen.contains("h264,320,180,yuv420p") && seen.contains("aac"),
                "{seen}"
            );
        }
        drop(show);
    }
}
