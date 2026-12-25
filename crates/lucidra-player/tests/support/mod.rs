// SPDX-License-Identifier: GPL-3.0-or-later
//! Tiny generated fixtures (never committed media, AGENTS.md): sine tones as WAV, films as Y4M, and
//! the shared test guards for the real-libmpv tests.
#![allow(dead_code)]
use std::path::{Path, PathBuf};

pub fn serial() -> std::sync::MutexGuard<'static, ()> {
    static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
    SERIAL.lock().unwrap_or_else(|e| e.into_inner())
}

/// `true` where grabs can run; else the visible skip (or the failure, in CI).
pub fn mpv_here() -> bool {
    match lucidra_player::mpv::library() {
        Ok(_) => true,
        Err(e) => {
            if std::env::var_os("LUCIDRA_REQUIRE_MPV").is_some_and(|v| v == "1") {
                panic!("LUCIDRA_REQUIRE_MPV=1 but libmpv did not load: {e}");
            }
            eprintln!("SKIP grab test (no libmpv here): {e}");
            false
        }
    }
}

pub fn need_ffmpeg() -> bool {
    let ok = ffmpeg();
    if !ok {
        eprintln!("SKIP grab test (no ffmpeg on PATH)");
    }
    ok
}

pub struct Dir(pub PathBuf);
impl Dir {
    pub fn new(name: &str) -> Dir {
        Dir(temp_dir(name))
    }
    pub fn scratch(&self) -> PathBuf {
        self.0.join("scratch")
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fresh, empty folder for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("lucidra-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Writes a 16-bit mono 44.1 kHz sine of `hz` lasting `secs` as a WAV file.
pub fn wav_tone(path: &Path, secs: f32, hz: f32) {
    const RATE: u32 = 44_100;
    let n = (secs * RATE as f32) as u32;
    let data_len = n * 2;
    let mut b = Vec::with_capacity(44 + data_len as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); // PCM
    b.extend_from_slice(&1u16.to_le_bytes()); // mono
    b.extend_from_slice(&RATE.to_le_bytes());
    b.extend_from_slice(&(RATE * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for i in 0..n {
        let t = i as f32 / RATE as f32;
        let v = (t * hz * std::f32::consts::TAU).sin() * 0.2 * i16::MAX as f32;
        b.extend_from_slice(&(v as i16).to_le_bytes());
    }
    std::fs::write(path, b).unwrap();
}

/// Writes a `secs`-long `w × h` YUV4MPEG2 clip at `fps` (4:2:0, a moving gradient): a video any
/// FFmpeg demuxes, written without an encoder (the video tests' input).
pub fn y4m_clip(path: &Path, w: u32, h: u32, fps: u32, secs: f32) {
    y4m_planes(
        path,
        w,
        h,
        fps,
        secs,
        |f, x, y| (x + y + f * 4) as u8,
        |f| (f * 8) as u8,
    );
}

/// A `y4m_clip` whose luma is `luma(frame, x, y)` and whose chroma is grey: a film whose picture
/// says which frame it is (the frame-grab tests).
pub fn y4m_luma(
    path: &Path,
    w: u32,
    h: u32,
    fps: u32,
    secs: f32,
    luma: impl Fn(u32, u32, u32) -> u8,
) {
    y4m_planes(path, w, h, fps, secs, luma, |_| 128);
}

fn y4m_planes(
    path: &Path,
    w: u32,
    h: u32,
    fps: u32,
    secs: f32,
    luma: impl Fn(u32, u32, u32) -> u8,
    blue: impl Fn(u32) -> u8,
) {
    let frames = (secs * fps as f32).round() as u32;
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut b = format!("YUV4MPEG2 W{w} H{h} F{fps}:1 Ip A1:1 C420jpeg\n").into_bytes();
    for f in 0..frames {
        b.extend_from_slice(b"FRAME\n");
        for y in 0..h {
            for x in 0..w {
                b.push(luma(f, x, y));
            }
        }
        b.extend(std::iter::repeat_n(blue(f), (cw * ch) as usize));
        b.extend(std::iter::repeat_n(128u8, (cw * ch) as usize));
    }
    std::fs::write(path, b).unwrap();
}

/// Writes a one-cue SubRip file.
pub fn srt(path: &Path, text: &str) {
    std::fs::write(path, format!("1\n00:00:00,000 --> 00:00:05,000\n{text}\n")).unwrap();
}

/// `ffmpeg` on PATH (the tests that need an encoded file skip without it).
pub fn ffmpeg() -> bool {
    std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// A 160 × 90 landscape MP4 flagged as an iPhone flags a portrait film (a display matrix of
/// -90 degrees, which mpv reports as `rotate` 90): it is stored sideways and shows upright.
/// `false` when ffmpeg could not make it.
pub fn rotated_film(path: &Path) -> bool {
    let plain = path.with_extension("plain.mp4");
    let run = |args: &[&std::ffi::OsStr]| {
        std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(args)
            .status()
            .is_ok_and(|s| s.success())
    };
    let os = |s: &'static str| std::ffi::OsStr::new(s);
    run(&[
        os("-f"),
        os("lavfi"),
        os("-i"),
        os("testsrc2=s=160x90:r=5:d=2"),
        os("-c:v"),
        os("mpeg4"),
        os("-pix_fmt"),
        os("yuv420p"),
        plain.as_os_str(),
    ]) && (
        // (ffmpeg 5+: a display matrix input option; older ones: the `rotate` tag the mov
        // muxer turns into one, which mpv reads the other way round: 270 is its 90)
        run(&[
            os("-display_rotation:v:0"),
            os("-90"),
            os("-i"),
            plain.as_os_str(),
            os("-c"),
            os("copy"),
            path.as_os_str(),
        ]) || run(&[
            os("-i"),
            plain.as_os_str(),
            os("-c"),
            os("copy"),
            os("-metadata:s:v:0"),
            os("rotate=270"),
            path.as_os_str(),
        ])
    )
}

/// A 5 s 320 × 180 H.264 MP4 with ONE keyframe, whose colour changes every second (red, green,
/// blue, yellow, white): its picture says which second it is from, and a keyframe seek gets it
/// wrong. `false` when ffmpeg could not make it.
pub fn colour_seconds_film(path: &Path) -> bool {
    let mut c = std::process::Command::new("ffmpeg");
    c.args(["-v", "error", "-y"]);
    for colour in ["red", "lime", "blue", "yellow", "white"] {
        c.args(["-f", "lavfi", "-i"])
            .arg(format!("color=c={colour}:s=320x180:r=30:d=1"));
    }
    c.args(["-filter_complex", "concat=n=5:v=1:a=0"])
        .args(["-c:v", "libx264", "-g", "9999", "-sc_threshold", "0"])
        .args(["-pix_fmt", "yuv420p"])
        .arg(path)
        .status()
        .is_ok_and(|s| s.success())
}

/// A local HTTP listener that counts the connections made to it (the network-beacon tests):
/// its URL and a counter read after the test's wait.
pub fn listener() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/tracker.mp4", l.local_addr().unwrap());
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            if c.is_ok() {
                h.fetch_add(1, Ordering::SeqCst);
            }
        }
    });
    (url, hits)
}

/// A server's file, held here.
#[allow(dead_code)]
#[derive(Debug)]
pub struct Held(pub Vec<u8>, pub std::time::Duration);

#[allow(dead_code)]
impl Held {
    pub fn new(bytes: &[u8]) -> Held {
        Held(bytes.to_vec(), std::time::Duration::ZERO)
    }
}

impl lucidra_player::Pieces for Held {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_from(&self, at: u64) -> Box<dyn std::io::Read + Send> {
        std::thread::sleep(self.1);
        Box::new(std::io::Cursor::new(self.0[at as usize..].to_vec()))
    }
}
