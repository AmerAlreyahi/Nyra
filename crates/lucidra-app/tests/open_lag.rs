// SPDX-License-Identifier: GPL-3.0-or-later
//! AC-OL-6 (docs/specs/open-lag.md): opening a photo does not stutter. The guard that keeps the
//! open grow smooth: a photo opened from the grid with its ±2 neighbours (five screen levels of
//! 2880 × 1800) decoding while the 340 ms grow runs, drawn headless on the GPU (lavapipe where
//! there is none) through the app's own `update` and the real renderer's image uploads. Every grow
//! frame is compared with the same page at rest.
//!
//! Before the fix the five uploads landed inside the grow and every frame waited for them (8.7 ms
//! frames became 35 ms, for 175 ms, on lavapipe). The levels' arrival is forced into the grow
//! here (decoding is not timed), so the test does not depend on the machine's decode speed.
//!
//! The yardstick is the same grow with no level landing in it (a control run), not the page at
//! rest: a frame that scales the page re-rasterises its text each time, which costs more than a
//! still one (+6 % in a release build, about 2x in the unoptimised build `cargo test` makes), and
//! that is a separate matter (the study's item 5). The page at rest is printed for reference.
//! `LUCIDRA_REQUIRE_GPU=1` turns "no adapter" from a skip into a failure (CI).
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use iced::Size;
use iced::advanced::Renderer as _;
use iced::futures::StreamExt;
use iced::futures::stream::BoxStream;
use iced_runtime::Action;
use lucidra_app::app::{Message, State};
use lucidra_app::library::{From, Msg, Thumb};
use lucidra_app::viewer::{self, Done, Stage};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, handle};
use lucidra_kit::testing::{Direction, ThemeId, gpu};

mod common;
use common::catalog;

const SIZE: Size = Size::new(1440.0, 900.0);
const FRAME: Duration = Duration::from_millis(16);
/// The five levels: the photo and its ±2 neighbours, at a 1440 × 900 window on a 2× display.
const LEVEL: (u32, u32) = (2880, 1800);

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn percentile(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[((s.len() - 1) as f64 * p).round() as usize]
}

/// A photo-sized picture (a gradient, so it is not one flat colour).
fn pixels(seed: u8) -> Vec<u8> {
    let (w, h) = (LEVEL.0 as usize, LEVEL.1 as usize);
    let mut px = vec![255u8; w * h * 4];
    for (i, p) in px.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        p[0] = (i % w / 12) as u8 ^ seed;
        p[1] = (i / w / 7) as u8;
        p[2] = seed.wrapping_mul(40);
    }
    px
}

/// The app, a renderer, and the tasks the app has asked for that are not finished: the frame loop
/// of `iced`'s runtime, reduced to what an open needs (messages out, image uploads to the real
/// renderer, their answers back).
struct Rig<'r> {
    r: &'r mut iced::Renderer,
    s: State,
    now: Instant,
    flight: Vec<BoxStream<'static, Action<Message>>>,
    kept: gpu::Kept,
    uploads: usize,
}

impl Rig<'_> {
    fn run(&mut self, task: iced::Task<Message>) {
        if let Some(stream) = iced_runtime::task::into_stream(task) {
            self.flight.push(stream);
        }
    }

    fn send(&mut self, msg: Message) {
        let task = self.s.update(msg);
        self.run(task);
    }

    /// Everything the tasks can do right now: messages are answered, uploads handed to the
    /// renderer (its worker thread does them; the answer comes back on a later frame).
    fn drain(&mut self) {
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            let mut progressed = false;
            let mut k = 0;
            while k < self.flight.len() {
                match self.flight[k].poll_next_unpin(&mut cx) {
                    Poll::Ready(Some(Action::Output(msg))) => {
                        progressed = true;
                        self.send(msg);
                    }
                    Poll::Ready(Some(Action::Image(iced_runtime::image::Action::Allocate(
                        handle,
                        reply,
                    )))) => {
                        progressed = true;
                        self.uploads += 1;
                        self.r.allocate_image(&handle, move |done| {
                            let _ = reply.send(done);
                        });
                    }
                    Poll::Ready(Some(_)) => progressed = true,
                    Poll::Ready(None) => {
                        progressed = true;
                        drop(self.flight.swap_remove(k));
                        continue;
                    }
                    Poll::Pending => {}
                }
                k += 1;
            }
            if !progressed {
                break;
            }
        }
    }

    /// One frame of the screen: the clock ticks (as `window::frames` would), the tasks run, the
    /// page is drawn. Returns the draw's time in ms (it includes the wait for the GPU).
    fn frame(&mut self) -> f64 {
        self.now += FRAME;
        self.send(Message::Tick(self.now));
        self.drain();
        let s = &self.s;
        ms(gpu::frame_kept(
            self.r,
            &mut self.kept,
            || lucidra_app::view::view(s),
            SIZE,
            1.0,
            ThemeId::Sapphire,
            Direction::Ltr,
        )
        .3)
    }
}

/// What the five decodes would send, for the photo opened and its ±2 neighbours: a fresh handle
/// each time (the renderer keeps what it has uploaded, so a reused one would cost nothing).
fn levels(s: &State, base: &[Vec<u8>]) -> Vec<Done> {
    let at = s.viewer.index;
    let files = &s.viewer.files;
    (at.saturating_sub(2)..(at + 3).min(files.len()))
        .map(|i| {
            let px = base[i % base.len()].clone();
            s.viewer
                .decoded_level(&files[i], Stage::Screen, (LEVEL.0, LEVEL.1, px))
                .expect("the window's slot exists")
        })
        .collect()
}

struct Run {
    grow: Vec<f64>,
    rest: Vec<f64>,
    uploads: usize,
}

/// One open on `r`: the click, the frames of the grow with the levels (when `land`) landing in
/// its first third, then the page at rest.
fn open(r: &mut iced::Renderer, base: &[Vec<u8>], land: bool) -> Run {
    lucidra_kit::fade::set_cpu(false);
    lucidra_kit::motion::set_reduced(false);
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    s.library.show(catalog(7));
    let id = s.library.catalog.clone().expect("a catalog").items[3].id;
    let cover = Thumb::Picture {
        handle: handle(Scene::Sunset, 640, 427, 4),
        w: 640,
        h: 427,
        final_: true,
        tier: 640,
    };
    s.library.thumbs.insert(id, cover, 640 * 427 * 4);
    let mut rig = Rig {
        r,
        s,
        now: Instant::now(),
        flight: Vec::new(),
        kept: gpu::Kept::default(),
        uploads: 0,
    };
    // (the library has been up: its first frames are drawn)
    for _ in 0..2 {
        rig.frame();
    }
    rig.send(Message::Library(Msg::Open(1, id, From::Timeline)));
    assert!(rig.s.viewer.shown, "the Viewer opened");
    rig.now = Instant::now();
    let landing = match land {
        true => levels(&rig.s, base),
        false => Vec::new(),
    };
    assert_eq!(landing.len(), if land { 5 } else { 0 });
    let (mut grow, mut rest) = (Vec::new(), Vec::new());
    for k in 0..44 {
        // the decodes finish 2 frames into the grow
        if k == 2 {
            for done in landing.iter().cloned() {
                rig.send(Message::Viewer(viewer::Msg::Done(done)));
            }
        }
        let took = rig.frame();
        match (rig.s.fades.hero.moving(), k < 34) {
            (true, _) => grow.push(took),
            // (after the grow and the releases: the page at rest, the last frames)
            (false, false) => rest.push(took),
            _ => {}
        }
    }
    Run {
        grow,
        rest,
        uploads: rig.uploads,
    }
}

/// AC-OL-6: no frame of the open grow is slower than the same grow without the levels by more than
/// 1.5x (p95) or 2x (the slowest). The 5 uploads do not land inside it.
#[test]
fn ac_ol_6_opening_a_photo_with_neighbours_keeps_every_grow_frame_smooth() {
    let Some(mut r) = gpu::renderer() else {
        assert!(
            std::env::var_os("LUCIDRA_REQUIRE_GPU").is_none(),
            "LUCIDRA_REQUIRE_GPU: no wgpu adapter"
        );
        eprintln!("open_lag: no wgpu adapter, skipped (AC-OL-6 runs on CI's lavapipe)");
        return;
    };
    let base: Vec<Vec<u8>> = (0..5).map(|i| pixels(i as u8 * 30)).collect();
    // (the pipelines are made and the glyphs shaped by an open that is not measured)
    let _ = open(&mut r, &base, false);
    // (best of three: a busy machine spoils a run, a stall is in every one of them)
    let mut worst = String::new();
    for attempt in 0..3 {
        let control = open(&mut r, &base, false);
        let run = open(&mut r, &base, true);
        let yard = percentile(&control.grow, 0.5);
        let (median, p95, max) = (
            percentile(&run.grow, 0.5),
            percentile(&run.grow, 0.95),
            run.grow.iter().copied().fold(0.0, f64::max),
        );
        let line = format!(
            "PERF open_lag attempt {attempt}: page at rest median {:.1} ms; grow with no level landing median {yard:.1}; grow with 5 levels ({} frames) median {median:.1} ({:.2}x) p95 {p95:.1} ({:.2}x) max {max:.1} ({:.2}x); uploads {}",
            percentile(&run.rest, 0.5),
            run.grow.len(),
            median / yard,
            p95 / yard,
            max / yard,
            run.uploads
        );
        println!("{line}");
        assert!(run.grow.len() >= 10, "the grow was drawn: {line}");
        assert_eq!(run.uploads, 5, "all five levels were uploaded: {line}");
        if p95 <= 1.5 * yard && max <= 2.0 * yard {
            return;
        }
        worst = line;
    }
    panic!(
        "a grow frame is more than 1.5x (p95) or 2x (max) the same grow without the levels, in all 3 runs: {worst}"
    );
}

/// AC-OL-4: the grow starts at the first frame drawn after the click, not at the click: a first
/// frame that comes 90 ms late is still at the start value (scale 0.94), and the grow then runs.
#[test]
fn ac_ol_4_the_open_grow_starts_at_its_first_drawn_frame() {
    common::gpu();
    let mut s = State::new(Settings::default());
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    s.library.show(catalog(7));
    let id = s.library.catalog.clone().expect("a catalog").items[3].id;
    let _ = s.update(Message::Library(Msg::Open(1, id, From::Timeline)));
    assert!(s.fades.hero.on() && s.fades.hero.moving());
    let late = Instant::now() + Duration::from_millis(90);
    let _ = s.update(Message::Tick(late));
    let enter = lucidra_kit::motion::HERO_ENTER;
    let at = s.fades.hero.shift(enter, iced::Point::ORIGIN);
    assert!(
        (at.scale - enter.scale).abs() < 1e-6,
        "first frame: {}",
        at.scale
    );
    let _ = s.update(Message::Tick(late + Duration::from_millis(100)));
    let mid = s.fades.hero.shift(enter, iced::Point::ORIGIN).scale;
    assert!(mid > enter.scale && mid < 1.0, "growing: {mid}");
}
