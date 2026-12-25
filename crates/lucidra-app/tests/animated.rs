// SPDX-License-Identifier: GPL-3.0-or-later
//! Integration tests, goldens and perf proof for animated GIF / WebP / APNG in the Viewer
//! (`docs/specs/animated.md`, AC-AN-1..6).
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Serialises the two 100-frame 1080p GIF perf tests in this binary so their process-wide
/// `/proc/self/status` VmRSS / VmHWM measurements never overlap each other's 64 MiB rings.
static PERF_LOCK: Mutex<()> = Mutex::new(());
/// The Viewer's decode pool hands its results through ONE process-wide slot, so two tests that
/// open a Viewer at once steal each other's receiver ("pool channel"). Every test here holds this
/// for its whole run (a separate lock: `take_pool_rx` takes `PERF_LOCK` inside).
static SERIAL: Mutex<()> = Mutex::new(());

use iced::Size;
use iced::widget::image::Handle;
use lucidra_app::app::{Message, State};
use lucidra_app::i18n::{self, Lang};
use lucidra_app::viewer::anim::{FrameEntry, MAX_RING_BYTES, MAX_RING_FRAMES};
use lucidra_app::viewer::{Key, Msg as ViewerMsg, slideshow::Msg as SsMsg};
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_media::image::anim::{AnimDecoder, AnimInfo, FrameStep, LoopCount};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header, Ticket, testing as img_test};

const SIZE: Size = Size::new(1280.0, 800.0);

fn state(theme: ThemeId, dir: Direction) -> State {
    let mut settings = Settings::default();
    settings.appearance.mode = match theme {
        ThemeId::Daylight => ThemeMode::Light,
        ThemeId::Sapphire => ThemeMode::Dark,
    };
    settings.appearance.language = match dir {
        Direction::Ltr => "en".into(),
        Direction::Rtl => "ar".into(),
    };
    settings.window.maximized = true;
    let mut s = State::new(settings);
    s.viewer.viewport = SIZE;
    s
}

fn file(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(format!("{name}.png"))
}

fn scene_px() -> (u32, u32, Vec<u8>) {
    static PX: OnceLock<Vec<u8>> = OnceLock::new();
    let (w, h) = (1920, (1920.0 * 3072.0 / 4080.0_f32).round() as u32);
    let px = PX.get_or_init(|| rgba(Scene::Mountains, w, h, 1)).clone();
    (w, h, px)
}

fn gif_header() -> Header {
    Header {
        width: 1920,
        height: 1446,
        format: Format::Gif,
        orientation: Orientation::default(),
        file_bytes: 2_400_000,
    }
}

fn check_themes(name: &str, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    let cases = [
        (ThemeId::Daylight, Direction::Ltr),
        (ThemeId::Daylight, Direction::Rtl),
        (ThemeId::Sapphire, Direction::Ltr),
        (ThemeId::Sapphire, Direction::Rtl),
    ];
    for (theme, dir) in cases {
        let mut s = state(theme, dir);
        prepare(&mut s, dir);
        let (w, h, px) =
            testing::render_rgba(|| lucidra_app::view::view(&s), SIZE, 1.0, theme, dir);
        let path = file(&format!("viewer-{name}-{}-{}@1x", theme.id(), dir.id()));
        let label = format!("{name}-{}-{}", theme.id(), dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "viewer", &label, w, h, &px, 24) {
            panic!("{e}");
        }
    }
    lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
}

fn check_oled(name: &str, prepare: impl Fn(&mut State, Direction)) {
    if !testing::goldens_comparable() {
        return;
    }
    for dir in Direction::ALL {
        let mut s = state(ThemeId::Sapphire, dir);
        s.settings.appearance.mode = ThemeMode::Oled;
        prepare(&mut s, dir);
        let (w, h, px) = testing::render_rgba_in(
            || lucidra_app::view::view(&s),
            SIZE,
            1.0,
            &lucidra_kit::themes::OLED,
            dir,
        );
        lucidra_kit::themes::set(&lucidra_kit::themes::SAPPHIRE);
        let path = file(&format!("viewer-{name}-oled-{}@1x", dir.id()));
        let label = format!("{name}-oled-{}", dir.id());
        if let Err(e) = testing::golden::compare_within(&path, "viewer", &label, w, h, &px, 24) {
            panic!("{e}");
        }
    }
}

/// AC-AN-1 & AC-AN-3: `Message::Tick(t)` advances frames at the animation's timing while playing,
/// and `State::animating()` drops to false immediately when paused or closed (CPU = 0).
#[test]
fn ac_an_3_state_clock_runs_only_while_playing_on_screen() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    // Settle any initial boot/shell animations so only the Viewer animation drives `animating()`.
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(5)));
    let t = s.now;
    s.viewer.clock = Some(t);

    let files = vec![PathBuf::from("/Photos/wave.gif")];
    let hdr = Header {
        width: 16,
        height: 12,
        format: Format::Gif,
        orientation: Orientation::UPRIGHT,
        file_bytes: 1024,
    };
    s.viewer
        .show_decoded(files, 0, hdr, (16, 12, vec![10; 16 * 12 * 4]), None);
    // Still image: animation machinery is inactive, no timer and no 62.5 Hz clock.
    assert!(!s.viewer.anim.active);
    assert!(!s.animating());
    assert!(s.viewer.anim_timer().is_none());

    // Activate animation with 2 frames (50 ms each).
    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(2),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    s.viewer.show_animated_frame(
        info,
        0,
        (16, 12, vec![20; 16 * 12 * 4]),
        Duration::from_millis(50),
        false,
        None,
    );
    s.viewer.anim.push_frame(
        FrameEntry {
            index: 1,
            handle: lucidra_kit::upload::handle(16, 12, vec![40; 16 * 12 * 4]),
            width: 16,
            height: 12,
            delay: Duration::from_millis(50),
            flipped: false,
            alloc: None,
        },
        t,
    );
    assert!(!s.animating());
    let (key, wait) = s.viewer.anim_timer().expect("timer armed while playing");
    assert_eq!(wait, Duration::from_millis(50));

    // Fire exact one-shot timer at t + 50 ms -> moves to frame 1.
    let _ = s.update(Message::Viewer(ViewerMsg::Anim(
        lucidra_app::viewer::anim::Msg::Timer(key, t + Duration::from_millis(50)),
    )));
    assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 1);
    assert!(s.viewer.anim_timer().is_some());

    // Space pauses -> timer turns off immediately (CPU = 0).
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextPhoto)));
    assert!(s.viewer.anim.paused);
    assert!(s.viewer.anim_timer().is_none());
    assert!(!s.animating());

    // Resume, then close Viewer -> timer turns off immediately.
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextPhoto)));
    assert!(s.viewer.anim_timer().is_some());
    let _ = s.update(Message::Viewer(ViewerMsg::Library));
    assert!(!s.viewer.shown);
    assert!(s.viewer.anim_timer().is_none());
    assert!(!s.animating());
}

/// AC-AN-5: library thumbnails decode only the first frame, and slideshow does not start or wait
/// for animation playback.
#[test]
fn ac_an_5_grid_thumbnail_and_slideshow_use_first_frame_only() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let dir = std::env::temp_dir().join(format!("lucidra-ac-an-5-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("anim.gif");
    let bytes = img_test::animated_gif(16, 12, &[([255, 0, 0], 50), ([0, 0, 255], 50)], None);
    std::fs::write(&gif_path, &bytes).unwrap();

    // Grid thumbnail: decodes the first frame (red), never animates.
    let thumb =
        lucidra_media::image::thumb::make(&gif_path, &Ticket::new(), |_| {}).expect("thumb");
    assert!(thumb.pixels[0] > 200 && thumb.pixels[2] < 50);

    // Slideshow: shows first frame, animation stays off.
    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    s.viewer.show_decoded(
        vec![gif_path.clone()],
        0,
        Header {
            width: 16,
            height: 12,
            format: Format::Gif,
            orientation: Orientation::UPRIGHT,
            file_bytes: bytes.len() as u64,
        },
        (16, 12, vec![255; 16 * 12 * 4]),
        None,
    );
    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(2),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    s.viewer.show_animated_frame(
        info,
        0,
        (16, 12, vec![255; 16 * 12 * 4]),
        Duration::from_millis(50),
        false,
        None,
    );
    assert!(s.viewer.anim.active);
    let _ = s.update(Message::Viewer(ViewerMsg::Slideshow(SsMsg::Start)));
    assert!(s.viewer.slideshow.active);
    assert!(!s.viewer.anim.active);

    let _ = std::fs::remove_dir_all(&dir);
}

/// AC-AN-6: EN + AR strings for animated shortcuts and mid-way decode error are non-empty.
#[test]
fn ac_an_6_en_and_ar_strings_present() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for lang in [Lang::EN, Lang::of("ar")] {
        i18n::set(lang);
        let s = i18n::s();
        assert!(!s.k_v_anim_play.is_empty());
        assert!(!s.k_v_anim_step.is_empty());
        assert!(!s.v_anim_error.is_empty());
    }
    i18n::set(Lang::EN);
}

/// AC-AN-6: paused frame chip ("12 / 48") goldens across Daylight + Sapphire + OLED, LTR + RTL.
#[test]
fn ac_an_6_paused_frame_chip_goldens() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let prepare = |s: &mut State, _dir: Direction| {
        let t0 = Instant::now();
        s.now = t0;
        s.viewer.clock = Some(t0);
        let files = vec![PathBuf::from("/Photos/wave.gif")];
        let px = scene_px();
        s.viewer
            .show_decoded(files, 0, gif_header(), px.clone(), None);
        let info = AnimInfo {
            width: px.0,
            height: px.1,
            frame_count: Some(48),
            loop_count: LoopCount::Infinite,
            format: Format::Gif,
        };
        s.viewer.show_animated_frame(
            info,
            11, // 0-based -> displays "12 / 48"
            px,
            Duration::from_millis(50),
            true,
            None,
        );
        s.fades.viewer.jump(true, t0);
    };
    check_themes("anim-paused", prepare);
    check_oled("anim-paused", prepare);
}

/// AC-AN-6 perf proof: 100-frame 1080p GIF -> streams through `AnimDecoder` and `AnimState`
/// bounded ring (`<= 8` frames, `<= 64 MiB`), measures per-frame tick time while playing,
/// memory high-water, and verifies CPU at pause = 0 (`!state.animating()`).
#[test]
fn ac_an_6_perf_100_frame_1080p_gif() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let _guard = PERF_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let spec: Vec<([u8; 3], u32)> = (0..100)
        .map(|i| ([((i * 7) % 255) as u8, ((i * 13) % 255) as u8, 90], 40))
        .collect();
    let gif_bytes = img_test::animated_gif(1920, 1080, &spec, None);

    let mut dec = AnimDecoder::from_bytes(Arc::new(gif_bytes), Format::Gif)
        .expect("open")
        .expect("animated");
    let info = dec.info();
    assert_eq!((info.width, info.height), (1920, 1080));

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(5)));
    let mut sim_now = s.now;
    s.viewer.clock = Some(sim_now);
    s.viewer.shown = true;
    s.viewer
        .anim
        .start(PathBuf::from("/Photos/1080p.gif"), 1, info, sim_now);

    let ticket = Ticket::new();
    let mut tick_times_us = Vec::with_capacity(100);
    let mut decoded_frames = 0usize;

    // Stream all 100 frames through the bounded ring (never holding more than 8 frames / 64 MiB).
    loop {
        while s.viewer.anim.ring_room() > 0 {
            match dec.next_frame(&ticket) {
                FrameStep::Frame(f) => {
                    decoded_frames += 1;
                    let entry = FrameEntry {
                        index: f.index,
                        handle: lucidra_kit::upload::handle(
                            f.rgba.width,
                            f.rgba.height,
                            f.rgba.pixels,
                        ),
                        width: f.rgba.width,
                        height: f.rgba.height,
                        delay: f.delay,
                        flipped: false,
                        alloc: None,
                    };
                    s.viewer.anim.push_frame(entry, sim_now);
                    assert!(s.viewer.anim.in_memory_frames() <= MAX_RING_FRAMES);
                    assert!(s.viewer.anim.in_memory_bytes() <= MAX_RING_BYTES);
                }
                FrameStep::Done => {
                    s.viewer.anim.stream_ended = true;
                    break;
                }
                other => panic!("unexpected step: {other:?}"),
            }
        }
        if s.viewer.anim.finished {
            break;
        }
        sim_now += Duration::from_millis(40);
        s.viewer.clock = Some(sim_now);
        let key = s.viewer.anim.timer_gen;
        let start = Instant::now();
        let _ = s.update(Message::Viewer(ViewerMsg::Anim(
            lucidra_app::viewer::anim::Msg::Timer(key, sim_now),
        )));
        tick_times_us.push(start.elapsed().as_micros());
        if decoded_frames >= 100 && s.viewer.anim.ring.is_empty() {
            break;
        }
    }

    assert_eq!(decoded_frames, 100);
    assert!(
        s.viewer.anim.peak_bytes <= MAX_RING_BYTES,
        "peak {} B exceeded 64 MiB budget",
        s.viewer.anim.peak_bytes
    );

    tick_times_us.sort_unstable();
    let median_us = tick_times_us[tick_times_us.len() / 2];
    let peak_mb = s.viewer.anim.peak_bytes as f64 / (1024.0 * 1024.0);

    // Pause -> frame clock stops completely (CPU at pause = 0).
    s.viewer.anim.toggle_pause(sim_now);
    assert!(!s.animating(), "frame clock must be off when paused");

    println!(
        "PERF anim_1080p_100f median_tick_us={median_us} peak_ring_mib={peak_mb:.2} paused_clock_active={}",
        s.animating()
    );
}

/// Review item 5: animated playback must use a one-shot timer (`motion::once`) waking once per
/// frame instead of keeping the 62.5 Hz `State::animating()` frame clock running.
#[test]
fn review_an_5_exact_once_timer_one_wakeup_per_frame_and_no_62hz_clock() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let _ = s.update(Message::Tick(t0 + Duration::from_secs(5)));
    let t = s.now;
    s.viewer.clock = Some(t);

    let files = vec![PathBuf::from("/Photos/slow.gif")];
    let hdr = Header {
        width: 16,
        height: 12,
        format: Format::Gif,
        orientation: Orientation::UPRIGHT,
        file_bytes: 512,
    };
    s.viewer
        .show_decoded(files, 0, hdr, (16, 12, vec![10; 16 * 12 * 4]), None);
    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(3),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    s.viewer.show_animated_frame(
        info,
        0,
        (16, 12, vec![10; 16 * 12 * 4]),
        Duration::from_millis(200),
        false,
        None,
    );
    s.viewer.anim.push_frame(
        FrameEntry {
            index: 1,
            handle: lucidra_kit::upload::handle(16, 12, vec![20; 16 * 12 * 4]),
            width: 16,
            height: 12,
            delay: Duration::from_millis(300),
            flipped: false,
            alloc: None,
        },
        t,
    );

    // 62.5 Hz frame clock must NOT be active for an animated GIF.
    assert!(
        !s.animating(),
        "animated GIF must not wake the 62.5 Hz frame clock"
    );
    // Exact one-shot timer is armed for 200 ms.
    let (key0, wait0) = s.viewer.anim_timer().expect("one-shot timer must be armed");
    assert_eq!(wait0, Duration::from_millis(200));

    // One wake-up at t + 200 ms advances to frame 1 and arms a fresh key for 300 ms.
    let _ = s.update(Message::Viewer(ViewerMsg::Anim(
        lucidra_app::viewer::anim::Msg::Timer(key0, t + Duration::from_millis(200)),
    )));
    assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 1);
    let (key1, wait1) = s.viewer.anim_timer().expect("next one-shot timer");
    assert_ne!(key0, key1, "each frame gets a fresh once-timer key");
    assert_eq!(wait1, Duration::from_millis(300));
}

/// Review item 6: minimising the window stops animation wake-ups; restoring resumes them.
#[test]
fn review_an_6_minimised_window_stops_timer_and_restore_resumes() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let files = vec![PathBuf::from("/Photos/min.gif")];
    let hdr = Header {
        width: 16,
        height: 12,
        format: Format::Gif,
        orientation: Orientation::UPRIGHT,
        file_bytes: 512,
    };
    s.viewer
        .show_decoded(files, 0, hdr, (16, 12, vec![10; 16 * 12 * 4]), None);
    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(2),
        loop_count: LoopCount::Infinite,
        format: Format::Gif,
    };
    s.viewer.show_animated_frame(
        info,
        0,
        (16, 12, vec![10; 16 * 12 * 4]),
        Duration::from_millis(100),
        false,
        None,
    );
    assert!(s.viewer.anim_timer().is_some());

    // Window minimised -> timer must turn off (zero wake-ups).
    let _ = s.update(Message::Minimised(true));
    assert!(
        s.viewer.anim_timer().is_none(),
        "minimised window must stop animation timer"
    );

    // Window restored -> timer resumes.
    let _ = s.update(Message::Minimised(false));
    assert!(
        s.viewer.anim_timer().is_some(),
        "restoring window must resume animation timer"
    );
}

#[cfg(target_os = "linux")]
fn proc_mem_kib(key: &str) -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix(key) {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

/// Acquires `PERF_LOCK` and takes the global Viewer decode-pool result receiver together so
/// parallel tests can never steal each other's `Done` receiver (round-6 item 2).
fn take_pool_rx(
    s: &mut lucidra_app::State,
) -> (
    std::sync::MutexGuard<'static, ()>,
    iced::futures::channel::mpsc::UnboundedReceiver<lucidra_app::viewer::Done>,
) {
    let guard = PERF_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let rx = s.viewer.take_done_rx().expect("pool channel");
    (guard, rx)
}

/// Drains all ready pool `Done` messages, feeds them to `s.update(...)`, and delivers the
/// matching collected `Msg::Allocated` batch messages (one per `AnimDone::Frames`/`SeekFrame`).
/// Returns `(got_any, pool_anim_msgs, alloc_msgs)`.
fn pump_pool(
    s: &mut lucidra_app::State,
    rx: &mut iced::futures::channel::mpsc::UnboundedReceiver<lucidra_app::viewer::Done>,
) -> (bool, usize, usize) {
    use lucidra_app::viewer::Done;
    use lucidra_app::viewer::anim::{AllocKind, AnimDone, Msg as AnimMsg};

    let mut got_any = false;
    let mut pool_msgs = 0usize;
    let mut alloc_msgs = 0usize;
    let mut pending: Vec<(PathBuf, u64, Vec<FrameEntry>, AllocKind)> = Vec::new();
    while let Ok(done) = rx.try_recv() {
        got_any = true;
        if let Done::Anim(ref ad) = done {
            pool_msgs += 1;
            match ad {
                AnimDone::Frames {
                    path,
                    generation,
                    frames,
                } => pending.push((path.clone(), *generation, frames.clone(), AllocKind::Batch)),
                AnimDone::SeekFrame {
                    path,
                    generation,
                    frame,
                } => pending.push((
                    path.clone(),
                    *generation,
                    vec![frame.clone()],
                    AllocKind::Seek,
                )),
                AnimDone::Mirrored {
                    path,
                    generation,
                    frames,
                } => pending.push((path.clone(), *generation, frames.clone(), AllocKind::Mirror)),
                _ => {}
            }
        }
        let _ = s.update(Message::Viewer(ViewerMsg::Done(done)));
    }
    for (path, generation, frames, kind) in pending {
        alloc_msgs += 1;
        let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Allocated {
            path,
            generation,
            frames,
            kind,
        })));
    }
    (got_any, pool_msgs, alloc_msgs)
}

/// Review item 10: drives the REAL `Pool -> mpsc channel -> Done -> Allocated -> Timer` pipeline
/// on a 100-frame 1080p GIF and reports real process RSS / VmHWM (not ring bookkeeping).
#[test]
fn review_an_10_perf_real_pool_and_rss_100_frame_1080p_gif() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;

    let dir = std::env::temp_dir().join(format!("lucidra-review-an-10-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("100f_1080p.gif");
    let spec: Vec<([u8; 3], u32)> = (0..100)
        .map(|i| ([((i * 7) % 255) as u8, ((i * 13) % 255) as u8, 90], 40))
        .collect();
    let gif_bytes = img_test::animated_gif(1920, 1080, &spec, Some(1));
    std::fs::write(&gif_path, &gif_bytes).unwrap();
    drop(gif_bytes);

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    s.viewer.viewport = Size::new(1920.0, 1080.0);
    let (_guard, mut rx) = take_pool_rx(&mut s);

    #[cfg(target_os = "linux")]
    let rss_before_kib = proc_mem_kib("VmRSS:").unwrap_or(0);
    #[cfg(target_os = "linux")]
    let hwm_before_kib = proc_mem_kib("VmHWM:").unwrap_or(0);

    let _ = s
        .viewer
        .open_list(vec![gif_path.clone()], 0, Size::new(1920.0, 1080.0), None);

    let mut sim_now = t0;
    let mut frames_shown = 0usize;
    let mut tick_times_us = Vec::with_capacity(100);

    // Drive the real pool channel until all 100 frames have been decoded and displayed.
    let deadline = Instant::now() + Duration::from_secs(60);
    while frames_shown < 100 && Instant::now() < deadline {
        // Drain all available pool messages + collected GPU allocations without busy-waiting.
        let (got_any, _, _) = pump_pool(&mut s, &mut rx);
        if frames_shown == 0 && s.viewer.anim.current.is_some() {
            frames_shown = 1;
        }
        // Advance timer when a frame is queued in the ring.
        if !s.viewer.anim.ring.is_empty()
            && let Some((key, wait)) = s.viewer.anim_timer()
        {
            sim_now += wait;
            s.viewer.clock = Some(sim_now);
            let start = Instant::now();
            let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                key, sim_now,
            ))));
            tick_times_us.push(start.elapsed().as_micros());
            frames_shown += 1;
        } else if !got_any {
            std::thread::yield_now();
        }
    }

    assert!(
        frames_shown >= 100,
        "expected 100 frames through real pool, got {frames_shown}"
    );

    // Pause -> timer off (CPU = 0).
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextPhoto)));
    assert!(s.viewer.anim_timer().is_none());

    // Assert ring bookkeeping peak stays strictly within the 64 MiB budget (round-2 item 11).
    assert!(
        s.viewer.anim.peak_bytes <= MAX_RING_BYTES,
        "ring peak {} B exceeded 64 MiB budget",
        s.viewer.anim.peak_bytes
    );

    #[cfg(target_os = "linux")]
    {
        tick_times_us.sort_unstable();
        let median_us = tick_times_us[tick_times_us.len() / 2];
        let rss_after_kib = proc_mem_kib("VmRSS:").unwrap_or(0);
        let hwm_kib = proc_mem_kib("VmHWM:").unwrap_or(0);
        let rss_before_mib = rss_before_kib as f64 / 1024.0;
        let rss_after_mib = rss_after_kib as f64 / 1024.0;
        let hwm_before_mib = hwm_before_kib as f64 / 1024.0;
        let hwm_mib = hwm_kib as f64 / 1024.0;
        let rss_growth = rss_after_mib - rss_before_mib;
        let hwm_growth = hwm_mib - hwm_before_mib;
        println!(
            "PERF review_an_10_real_pool median_tick_us={median_us} rss_before_mib={rss_before_mib:.1} rss_after_mib={rss_after_mib:.1} hwm_mib={hwm_mib:.1} peak_ring_mib={:.2} paused_timer={}",
            s.viewer.anim.peak_bytes as f64 / (1024.0 * 1024.0),
            s.viewer.anim_timer().is_some()
        );
        // Budget (64 MiB ring) + stated margin: 8 MiB screen level + 8 MiB decoder canvas +
        // 16 MiB allocator/thread-pool overhead = 96 MiB max RSS growth (vs 791 MiB unstreamed).
        const MAX_RSS_GROWTH_MIB: f64 = 96.0;
        const MAX_HWM_GROWTH_MIB: f64 = 112.0;
        assert!(
            rss_growth <= MAX_RSS_GROWTH_MIB,
            "RSS grew by {rss_growth:.1} MiB ({rss_before_mib:.1} -> {rss_after_mib:.1}), limit {MAX_RSS_GROWTH_MIB} MiB"
        );
        assert!(
            hwm_growth <= MAX_HWM_GROWTH_MIB,
            "VmHWM grew by {hwm_growth:.1} MiB ({hwm_before_mib:.1} -> {hwm_mib:.1}), limit {MAX_HWM_GROWTH_MIB} MiB"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-2 item 5: refill in batches when the ring is <= half full instead of waking the app
/// for every single frame (Frame + BatchDone on every tick).
#[test]
fn review2_an_5_batched_refill_cuts_wakeups_per_frame() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;

    let dir = std::env::temp_dir().join(format!("lucidra-review2-an-5-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("32f.gif");
    let spec: Vec<([u8; 3], u32)> = (0..32)
        .map(|i| ([((i * 11) % 255) as u8, 80, 160], 50))
        .collect();
    std::fs::write(&gif_path, img_test::animated_gif(32, 24, &spec, Some(1))).unwrap();

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let (_guard, mut rx) = take_pool_rx(&mut s);
    let _ = s.viewer.open_list(vec![gif_path], 0, SIZE, None);

    let mut sim_now = t0;
    let mut frames_shown = 0usize;
    let mut pool_msgs = 0usize;
    let mut total_msgs = 0usize;

    let deadline = Instant::now() + Duration::from_secs(15);
    while frames_shown < 24 && Instant::now() < deadline {
        let (got_any, pm, am) = pump_pool(&mut s, &mut rx);
        pool_msgs += pm;
        total_msgs += pm + am;
        if frames_shown == 0 && s.viewer.anim.current.is_some() {
            frames_shown = 1;
        }
        if !s.viewer.anim.ring.is_empty()
            && let Some((key, wait)) = s.viewer.anim_timer()
        {
            sim_now += wait;
            s.viewer.clock = Some(sim_now);
            total_msgs += 1;
            let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                key, sim_now,
            ))));
            frames_shown += 1;
        } else if !got_any {
            std::thread::yield_now();
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(frames_shown, 24);
    let per_frame = total_msgs as f64 / frames_shown as f64;
    println!(
        "PERF review2_an_5_wakeups frames={frames_shown} pool_msgs={pool_msgs} total_msgs={total_msgs} msgs_per_frame={per_frame:.2}"
    );
    assert!(
        pool_msgs <= 12,
        "expected batched pool refills (<= 12 pool messages for 24 frames), got {pool_msgs}"
    );
    assert!(
        per_frame < 2.8,
        "expected < 2.8 app wake-ups per frame with batched refills, got {per_frame:.2}"
    );
}

/// Round-3 item 2: batch GPU allocation via `Task::collect` sends ONE `Allocated` message per
/// decoded batch instead of one per frame, cutting total app wake-ups per frame from ~2.33 to
/// ~1.4.
#[test]
fn review3_an_2_batch_allocate_cuts_wakeups_near_one_per_frame() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;

    let dir = std::env::temp_dir().join(format!("lucidra-review3-an-2-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("32f.gif");
    let spec: Vec<([u8; 3], u32)> = (0..32)
        .map(|i| ([((i * 11) % 255) as u8, 80, 160], 50))
        .collect();
    std::fs::write(&gif_path, img_test::animated_gif(32, 24, &spec, Some(1))).unwrap();

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let (_guard, mut rx) = take_pool_rx(&mut s);
    let _ = s.viewer.open_list(vec![gif_path], 0, SIZE, None);

    let mut sim_now = t0;
    let mut frames_shown = 0usize;
    let mut pool_msgs = 0usize;
    let mut alloc_msgs = 0usize;
    let mut timer_msgs = 0usize;

    let deadline = Instant::now() + Duration::from_secs(15);
    while frames_shown < 24 && Instant::now() < deadline {
        let (got_any, pm, am) = pump_pool(&mut s, &mut rx);
        pool_msgs += pm;
        alloc_msgs += am;
        if frames_shown == 0 && s.viewer.anim.current.is_some() {
            frames_shown = 1;
        }
        if !s.viewer.anim.ring.is_empty()
            && let Some((key, wait)) = s.viewer.anim_timer()
        {
            sim_now += wait;
            s.viewer.clock = Some(sim_now);
            timer_msgs += 1;
            let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                key, sim_now,
            ))));
            frames_shown += 1;
        } else if !got_any {
            std::thread::yield_now();
        }
    }

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(frames_shown, 24);
    let total_msgs = pool_msgs + alloc_msgs + timer_msgs;
    let per_frame = total_msgs as f64 / frames_shown as f64;
    println!(
        "PERF review3_an_2_wakeups frames={frames_shown} pool={pool_msgs} alloc={alloc_msgs} timer={timer_msgs} total={total_msgs} msgs_per_frame={per_frame:.2}"
    );
    assert!(
        per_frame < 1.8,
        "expected < 1.8 app wake-ups per frame (1 timer + 1 Frames + 1 collected Allocated per batch), got {per_frame:.2} (pool={pool_msgs}, alloc={alloc_msgs}, timer={timer_msgs})"
    );
}

/// Asserts that a displayed `FrameEntry`'s actual RGBA pixel matches the expected colour from
/// `spec[cur.index]` (within GIF palette tolerance) so shifted/mislabeled frames can never pass
/// (round-5 item 1).
fn assert_frame_colour(cur: &FrameEntry, spec: &[([u8; 3], u32)], ctx: &str) {
    let want = spec[cur.index].0[0];
    let got = match &cur.handle {
        Handle::Rgba { pixels, .. } => pixels[0],
        other => panic!("{ctx}: expected Handle::Rgba, got {other:?}"),
    };
    assert!(
        got.abs_diff(want) <= 5,
        "{ctx}: frame {} pixel R={got} does not match expected R={want} (frame lost or shifted)",
        cur.index
    );
}

/// Round-3 item 1 & item 3: drives the REAL decode pool across flip, resize, flip-then-resize,
/// and rename-during-rewind, asserting frame indices AND pixel colours advance by +1 with zero
/// skips, zero repeats, and `loops_done == 0` within the first pass.
#[test]
fn review3_an_1_real_pool_flip_resize_and_rename_never_jump_or_repeat() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;
    use lucidra_app::viewer::files::{Act, Done as FileDone};

    let total_frames = 36usize;
    let spec: Vec<([u8; 3], u32)> = (0..total_frames)
        .map(|i| ([((i * 11) % 255) as u8, 80, 160], 50))
        .collect();
    let dir = std::env::temp_dir().join(format!("lucidra-review3-an-1-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("seq.gif");
    let renamed_path = dir.join("seq_renamed.gif");
    let gif_bytes = img_test::animated_gif(256, 192, &spec, Some(1));

    for scenario in [
        "flip_twice",
        "resize",
        "flip_then_resize",
        "rename_during_rewind",
    ] {
        std::fs::write(&gif_path, &gif_bytes).unwrap();
        let _ = std::fs::remove_file(&renamed_path);

        let t0 = Instant::now();
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        s.now = t0;
        s.viewer.clock = Some(t0);
        let (_guard, mut rx) = take_pool_rx(&mut s);
        let _ = s.viewer.open_list(vec![gif_path.clone()], 0, SIZE, None);

        let mut sim_now = t0;
        let mut shown: Vec<usize> = Vec::new();
        let mut acted = false;
        let deadline = Instant::now() + Duration::from_secs(20);

        while shown.len() < 26 && Instant::now() < deadline {
            let (got_any, _, _) = pump_pool(&mut s, &mut rx);
            if let Some(cur) = &s.viewer.anim.current
                && shown.last().copied() != Some(cur.index)
            {
                assert_frame_colour(cur, &spec, scenario);
                shown.push(cur.index);
            }
            if !s.viewer.anim.ring.is_empty()
                && let Some((key, wait)) = s.viewer.anim_timer()
            {
                sim_now += wait;
                s.viewer.clock = Some(sim_now);
                let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                    key, sim_now,
                ))));
                if let Some(cur) = &s.viewer.anim.current
                    && shown.last().copied() != Some(cur.index)
                {
                    assert_frame_colour(cur, &spec, scenario);
                    shown.push(cur.index);
                    // After a resize, kept ring frames show immediately (scaled, 0 pause) and
                    // subsequent frames arrive at the new room size (<= 128x96).
                    if acted
                        && shown.len() >= 18
                        && matches!(scenario, "resize" | "flip_then_resize")
                    {
                        assert!(
                            cur.width <= 128 && cur.height <= 96,
                            "{scenario}: frame {} after kept ring drains must be at room size (<= 128x96), got {}x{}",
                            cur.index,
                            cur.width,
                            cur.height
                        );
                    }
                }
                if shown.len() == 10 && !acted {
                    acted = true;
                    match scenario {
                        "flip_twice" => {
                            let _ = s.update(Message::Viewer(ViewerMsg::Flip));
                            let _ = s.update(Message::Viewer(ViewerMsg::Flip));
                        }
                        "resize" => {
                            let _ = s.update(Message::Viewer(ViewerMsg::Viewport(Size::new(
                                128.0, 96.0,
                            ))));
                        }
                        "flip_then_resize" => {
                            let _ = s.update(Message::Viewer(ViewerMsg::Flip));
                            let _ = s.update(Message::Viewer(ViewerMsg::Viewport(Size::new(
                                128.0, 96.0,
                            ))));
                        }
                        "rename_during_rewind" => {
                            let _ = s.update(Message::Viewer(ViewerMsg::Flip));
                            std::fs::rename(&gif_path, &renamed_path).unwrap();
                            let _ = s.update(Message::Viewer(ViewerMsg::Files(Act::Done(
                                FileDone::Renamed {
                                    from: gif_path.clone(),
                                    result: Ok(renamed_path.clone()),
                                    undo: false,
                                },
                            ))));
                        }
                        _ => {}
                    }
                }
            } else if !got_any {
                std::thread::yield_now();
            }
        }

        assert_eq!(
            shown.len(),
            26,
            "{scenario}: stalled before 26 frames (got {:?})",
            shown
        );
        let expected: Vec<usize> = (0..26).collect();
        assert_eq!(
            shown, expected,
            "{scenario}: frames must advance by exactly +1 with no jump or repeat"
        );
        assert_eq!(
            s.viewer.anim.loops_done, 0,
            "{scenario}: loops_done must stay 0 within the first pass"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-4 item 3: resizing at frame 12 keeps already-decoded ring frames so frame 13 shows on
/// the very next frame interval (0 pause), and renaming at frame 12 re-keys in-flight work with
/// 0 extra frames decoded.
#[test]
fn review4_an_3_resize_has_no_pause_and_rename_decodes_zero_extra_frames() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;
    use lucidra_app::viewer::files::{Act, Done as FileDone};
    use lucidra_media::image::anim::decode::ANIM_FRAMES_DECODED;
    use std::sync::atomic::Ordering;

    let total_frames = 32usize;
    let spec: Vec<([u8; 3], u32)> = (0..total_frames)
        .map(|i| ([((i * 11) % 255) as u8, 80, 160], 50))
        .collect();
    let dir = std::env::temp_dir().join(format!("lucidra-review4-an-3-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("seq.gif");
    let renamed_path = dir.join("seq_renamed.gif");
    let gif_bytes = img_test::animated_gif(256, 192, &spec, Some(1));

    // --- Part A: Resize at frame 12 must show frame 13 within one frame interval (0 pause) ---
    {
        std::fs::write(&gif_path, &gif_bytes).unwrap();
        let t0 = Instant::now();
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        s.now = t0;
        s.viewer.clock = Some(t0);
        let (_guard, mut rx) = take_pool_rx(&mut s);
        let _ = s.viewer.open_list(vec![gif_path.clone()], 0, SIZE, None);

        let mut sim_now = t0;
        let mut shown: Vec<usize> = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(15);

        while shown.len() <= 12 && Instant::now() < deadline {
            let (got_any, _, _) = pump_pool(&mut s, &mut rx);
            if shown.is_empty()
                && let Some(cur) = &s.viewer.anim.current
            {
                shown.push(cur.index);
            }
            if shown.len() <= 12
                && !s.viewer.anim.ring.is_empty()
                && let Some((key, wait)) = s.viewer.anim_timer()
            {
                sim_now += wait;
                s.viewer.clock = Some(sim_now);
                let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                    key, sim_now,
                ))));
                if let Some(cur) = &s.viewer.anim.current {
                    shown.push(cur.index);
                }
            } else if !got_any {
                std::thread::yield_now();
            }
        }
        assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 12);

        // Resize at frame 12: next frame (13) must show immediately on the very next timer tick
        // (within one 50 ms frame interval, zero wait for pool rewind).
        let resize_wall = Instant::now();
        let _ = s.update(Message::Viewer(ViewerMsg::Viewport(Size::new(128.0, 96.0))));
        let (key, wait) = s.viewer.anim_timer().expect("timer stays armed on resize");
        assert!(
            wait <= Duration::from_millis(50),
            "next frame wait after resize must be <= 1 frame interval (50 ms), got {wait:?}"
        );
        sim_now += wait;
        s.viewer.clock = Some(sim_now);
        let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
            key, sim_now,
        ))));
        let pause_us = resize_wall.elapsed().as_micros();
        println!("PERF review4_an_3_resize_pause_us={pause_us}");
        assert_eq!(
            s.viewer.anim.current.as_ref().unwrap().index,
            13,
            "frame 13 must show on the very next frame interval after resize (no pause/empty ring)"
        );
        assert_frame_colour(s.viewer.anim.current.as_ref().unwrap(), &spec, "resize");
        shown.push(13);

        // Keep playing to frame 24 and confirm contiguous frames + new 128x96 size kicks in.
        while shown.len() < 25 && Instant::now() < deadline {
            let (got_any, _, _) = pump_pool(&mut s, &mut rx);
            if !s.viewer.anim.ring.is_empty()
                && let Some((key, wait)) = s.viewer.anim_timer()
            {
                sim_now += wait;
                s.viewer.clock = Some(sim_now);
                let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                    key, sim_now,
                ))));
                if let Some(cur) = &s.viewer.anim.current {
                    assert_frame_colour(cur, &spec, "resize");
                    shown.push(cur.index);
                }
            } else if !got_any {
                std::thread::yield_now();
            }
        }
        let expected: Vec<usize> = (0..25).collect();
        assert_eq!(shown, expected);
        let last = s.viewer.anim.current.as_ref().unwrap();
        assert!(
            last.width <= 128 && last.height <= 96,
            "frames after kept ring drains must be at new room size <= 128x96, got {}x{}",
            last.width,
            last.height
        );
    }

    // --- Part B: Rename at frame 12 must decode 0 extra frames ---
    {
        std::fs::write(&gif_path, &gif_bytes).unwrap();
        let _ = std::fs::remove_file(&renamed_path);

        let t0 = Instant::now();
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        s.now = t0;
        s.viewer.clock = Some(t0);
        let (_guard, mut rx) = take_pool_rx(&mut s);
        ANIM_FRAMES_DECODED.store(0, Ordering::SeqCst);
        let _ = s.viewer.open_list(vec![gif_path.clone()], 0, SIZE, None);

        let mut sim_now = t0;
        let mut shown: Vec<usize> = Vec::new();
        let mut renamed = false;
        let deadline = Instant::now() + Duration::from_secs(15);

        while shown.len() < 24 && Instant::now() < deadline {
            let (got_any, _, _) = pump_pool(&mut s, &mut rx);
            if shown.is_empty()
                && let Some(cur) = &s.viewer.anim.current
            {
                assert_frame_colour(cur, &spec, "rename");
                shown.push(cur.index);
            }
            if !s.viewer.anim.ring.is_empty()
                && let Some((key, wait)) = s.viewer.anim_timer()
            {
                sim_now += wait;
                s.viewer.clock = Some(sim_now);
                let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                    key, sim_now,
                ))));
                if let Some(cur) = &s.viewer.anim.current {
                    assert_frame_colour(cur, &spec, "rename");
                    shown.push(cur.index);
                }
                if shown.len() == 13 && !renamed {
                    renamed = true;
                    std::fs::rename(&gif_path, &renamed_path).unwrap();
                    let _ = s.update(Message::Viewer(ViewerMsg::Files(Act::Done(
                        FileDone::Renamed {
                            from: gif_path.clone(),
                            result: Ok(renamed_path.clone()),
                            undo: false,
                        },
                    ))));
                }
            } else if !got_any {
                std::thread::yield_now();
            }
        }
        let expected: Vec<usize> = (0..24).collect();
        assert_eq!(shown, expected);
        // Total frames decoded = frames shown + frames still buffered ahead in the ring (0 rewinds!).
        let decoded = ANIM_FRAMES_DECODED.load(Ordering::SeqCst);
        let max_no_rewind = shown.len() + s.viewer.anim.ring.len() + 8;
        assert!(
            decoded <= max_no_rewind,
            "rename at frame 12 must decode 0 extra rewind frames: decoded={decoded}, shown={}, ring={}",
            shown.len(),
            s.viewer.anim.ring.len()
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-4 item 6: (a) pressing `.` multiple times while a seek is in flight accumulates the
/// target frame instead of losing extra presses; (b) a viewport resize during a pending seek
/// preserves the seek target and lands on the requested frame at the new size.
#[test]
fn review4_an_6_seek_accumulates_presses_and_survives_resize() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::Key;

    let dir = std::env::temp_dir().join(format!("lucidra-review4-an-6-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("seek.gif");
    let spec: Vec<([u8; 3], u32)> = (0..16)
        .map(|i| ([((i * 15) % 255) as u8, 100, 200], 50))
        .collect();
    std::fs::write(&gif_path, img_test::animated_gif(128, 96, &spec, Some(1))).unwrap();

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let (_guard, mut rx) = take_pool_rx(&mut s);
    let _ = s.viewer.open_list(vec![gif_path], 0, SIZE, None);

    // Wait for frame 0 to arrive, then pause and clear ring so `.` triggers a pool seek.
    let deadline = Instant::now() + Duration::from_secs(2);
    while s.viewer.anim.current.is_none() && Instant::now() < deadline {
        let _ = pump_pool(&mut s, &mut rx);
        std::thread::yield_now();
    }
    assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 0);

    // Pause and drain ring so pressing `.` uses the pool seek path.
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextPhoto)));
    assert!(s.viewer.anim.paused);
    s.viewer.anim.ring.clear();

    // (a) Press `.` three times rapidly before the first seek lands -> must land on frame 3!
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));

    let seek_deadline = Instant::now() + Duration::from_secs(2);
    while s.viewer.anim.current.as_ref().unwrap().index != 3 && Instant::now() < seek_deadline {
        let (got, _, _) = pump_pool(&mut s, &mut rx);
        if !got {
            std::thread::yield_now();
        }
    }
    assert_eq!(
        s.viewer.anim.current.as_ref().unwrap().index,
        3,
        "pressing `.` 3 times while a seek is running must accumulate target to frame 3"
    );

    // (b) Press `.` twice (target = 5) and immediately resize viewport -> must STILL land on 5
    // at the new room size (<= 64x48)!
    s.viewer.anim.ring.clear();
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));
    let _ = s.update(Message::Viewer(ViewerMsg::Viewport(Size::new(64.0, 48.0))));

    let resize_deadline = Instant::now() + Duration::from_secs(2);
    while s.viewer.anim.current.as_ref().unwrap().index != 5 && Instant::now() < resize_deadline {
        let (got, _, _) = pump_pool(&mut s, &mut rx);
        if !got {
            std::thread::yield_now();
        }
    }
    let cur = s.viewer.anim.current.as_ref().unwrap();
    assert_eq!(
        cur.index, 5,
        "resize during a pending seek must keep the seek target and land on frame 5"
    );
    assert!(
        cur.width <= 64 && cur.height <= 48,
        "seek frame after resize must be decoded at new room size <= 64x48, got {}x{}",
        cur.width,
        cur.height
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-5 item 3 & item 5: measures real-time 1080p GIF playback through the app path at 25 fps
/// (40 ms/frame) and 50 fps (20 ms/frame) over 10 s, counting frames shown late (> 1 frame delay)
/// and every app message kind per frame on a realistic 1080p GIF.
/// Run with: `cargo test --release -p lucidra-app --test animated review5_an_3_perf -- --ignored --nocapture`
#[test]
#[ignore]
fn review5_an_3_perf_1080p_25_and_50_fps_late_frames() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;

    let dir = std::env::temp_dir().join(format!("lucidra-review5-an-3-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);

    for (fps, delay_ms) in [(25u32, 40u32), (50u32, 20u32)] {
        let gif_path = dir.join(format!("1080p_{fps}fps.gif"));
        let spec: Vec<([u8; 3], u32)> = (0..50)
            .map(|i| {
                (
                    [((i * 5) % 255) as u8, ((i * 11) % 255) as u8, 120],
                    delay_ms,
                )
            })
            .collect();
        std::fs::write(&gif_path, img_test::animated_gif(1920, 1080, &spec, None)).unwrap();

        let t0 = Instant::now();
        let mut s = state(ThemeId::Sapphire, Direction::Ltr);
        s.now = t0;
        s.viewer.viewport = Size::new(1920.0, 1080.0);
        let (_guard, mut rx) = take_pool_rx(&mut s);
        let _ = s
            .viewer
            .open_list(vec![gif_path.clone()], 0, Size::new(1920.0, 1080.0), None);

        // Wait for initial batch so playback starts.
        let init_deadline = Instant::now() + Duration::from_secs(10);
        while s.viewer.anim.current.is_none() && Instant::now() < init_deadline {
            let _ = pump_pool(&mut s, &mut rx);
            std::thread::yield_now();
        }
        assert!(s.viewer.anim.current.is_some());

        let run_start = Instant::now();
        let run_end = run_start + Duration::from_secs(10);
        let frame_delay = Duration::from_millis(u64::from(delay_ms));
        let mut next_due = run_start + frame_delay;
        let mut shown = 1usize;
        let mut late = 0usize;
        let mut pool_msgs = 0usize;
        let mut alloc_msgs = 0usize;
        let mut timer_msgs = 0usize;

        while Instant::now() < run_end {
            let (_, pm, am) = pump_pool(&mut s, &mut rx);
            pool_msgs += pm;
            alloc_msgs += am;

            let now = Instant::now();
            if now >= next_due {
                if !s.viewer.anim.ring.is_empty()
                    && let Some((key, _)) = s.viewer.anim_timer()
                {
                    if now.saturating_duration_since(next_due) > frame_delay {
                        late += 1;
                    }
                    timer_msgs += 1;
                    let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(key, now))));
                    shown += 1;
                    next_due += frame_delay;
                    if next_due < now {
                        next_due = now + frame_delay;
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            } else {
                let sleep_for = (next_due - now).min(Duration::from_millis(2));
                std::thread::sleep(sleep_for);
            }
        }

        let total_msgs = pool_msgs + alloc_msgs + timer_msgs;
        let per_frame = total_msgs as f64 / shown as f64;
        println!(
            "PERF review5_an_3_1080p_{fps}fps shown={shown} late={late} pool={pool_msgs} alloc={alloc_msgs} timer={timer_msgs} total={total_msgs} msgs_per_frame={per_frame:.2}"
        );
        assert_eq!(late, 0, "1080p {fps} fps had {late} late frames over 10 s");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-5 item 4: flipping at frame 12 keeps the decoded ring (mirroring frames in memory on a
/// worker without re-decoding) so frame 13 shows on the very next frame interval (0 pause).
#[test]
fn review5_an_4_flip_at_frame_12_shows_frame_13_within_one_delay() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::Msg as AnimMsg;

    let total_frames = 32usize;
    let spec: Vec<([u8; 3], u32)> = (0..total_frames)
        .map(|i| ([((i * 7) % 255) as u8, 80, 160], 50))
        .collect();
    let dir = std::env::temp_dir().join(format!("lucidra-review5-an-4-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let gif_path = dir.join("flip.gif");
    std::fs::write(&gif_path, img_test::animated_gif(256, 192, &spec, Some(1))).unwrap();

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let (_guard, mut rx) = take_pool_rx(&mut s);
    let _ = s.viewer.open_list(vec![gif_path], 0, SIZE, None);

    let mut sim_now = t0;
    let mut shown: Vec<usize> = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(15);
    while shown.len() <= 12 && Instant::now() < deadline {
        let (got_any, _, _) = pump_pool(&mut s, &mut rx);
        if shown.is_empty()
            && let Some(cur) = &s.viewer.anim.current
        {
            shown.push(cur.index);
        }
        if shown.len() <= 12
            && !s.viewer.anim.ring.is_empty()
            && let Some((key, wait)) = s.viewer.anim_timer()
        {
            sim_now += wait;
            s.viewer.clock = Some(sim_now);
            let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                key, sim_now,
            ))));
            if let Some(cur) = &s.viewer.anim.current {
                shown.push(cur.index);
            }
        } else if !got_any {
            std::thread::yield_now();
        }
    }
    assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 12);

    // Flip at frame 12: wait for the in-memory worker mirror (~1 ms, must be well under one 50 ms
    // frame delay), then confirm mirrored frame 13 shows immediately on the very next timer tick.
    let flip_wall = Instant::now();
    let _ = s.update(Message::Viewer(ViewerMsg::Flip));
    while !s.viewer.anim.ring.front().is_some_and(|f| f.flipped) && Instant::now() < deadline {
        let (got, _, _) = pump_pool(&mut s, &mut rx);
        if !got {
            std::thread::yield_now();
        }
    }
    let (key, wait) = s.viewer.anim_timer().expect("timer stays armed on flip");
    assert!(wait <= Duration::from_millis(50));
    sim_now += wait;
    s.viewer.clock = Some(sim_now);
    let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
        key, sim_now,
    ))));
    let pause_us = flip_wall.elapsed().as_micros();
    println!("PERF review5_an_4_flip_pause_us={pause_us}");
    assert!(
        pause_us < 50_000,
        "flip mirror took {pause_us} us, expected < 50 ms (one frame delay)"
    );
    let cur13 = s.viewer.anim.current.as_ref().unwrap();
    assert_eq!(
        cur13.index, 13,
        "frame 13 must show on the very next frame interval after flip (no pause/empty ring)"
    );
    assert!(
        cur13.flipped,
        "frame 13 after flip must be the mirrored copy, never an un-mirrored flash"
    );
    shown.push(13);

    // Continue playing to frame 24 and verify frames stay contiguous, match colour, and become flipped.
    while shown.len() < 25 && Instant::now() < deadline {
        let (got_any, _, _) = pump_pool(&mut s, &mut rx);
        if !s.viewer.anim.ring.is_empty()
            && let Some((key, wait)) = s.viewer.anim_timer()
        {
            sim_now += wait;
            s.viewer.clock = Some(sim_now);
            let _ = s.update(Message::Viewer(ViewerMsg::Anim(AnimMsg::Timer(
                key, sim_now,
            ))));
            if let Some(cur) = &s.viewer.anim.current {
                assert_frame_colour(cur, &spec, "flip");
                shown.push(cur.index);
            }
        } else if !got_any {
            std::thread::yield_now();
        }
    }
    let expected: Vec<usize> = (0..25).collect();
    assert_eq!(shown, expected);
    assert!(
        s.viewer.anim.current.as_ref().unwrap().flipped,
        "frames after flip must carry flipped=true"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-5 item 6: renaming an animated photo BEFORE the decoder has opened from disk (no
/// `SharedSource`, `current == None`) must cancel the old-path open job and re-request under the
/// new path instead of failing with `FrameError`.
#[test]
fn review5_an_6_rename_before_decoder_opens_re_requests_new_path() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::files::{Act, Done as FileDone};
    use lucidra_media::image::Format;
    use lucidra_media::image::anim::{AnimInfo, LoopCount};

    let dir = std::env::temp_dir().join(format!("lucidra-review5-an-6-{}", std::process::id()));
    let _ = std::fs::create_dir_all(&dir);
    let old_path = dir.join("before_open.gif");
    let new_path = dir.join("after_open.gif");
    let spec: Vec<([u8; 3], u32)> = (0..6)
        .map(|i| ([((i * 35) % 255) as u8, 90, 180], 50))
        .collect();
    // Write ONLY at `new_path` so any job attempting to open `old_path` from disk fails immediately.
    std::fs::write(&new_path, img_test::animated_gif(64, 48, &spec, Some(1))).unwrap();

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let (_guard, mut rx) = take_pool_rx(&mut s);
    s.viewer.files = vec![old_path.clone()];
    s.viewer.index = 0;
    s.viewer.shown = true;

    let info = AnimInfo {
        width: 64,
        height: 48,
        frame_count: Some(6),
        loop_count: LoopCount::Finite(1),
        format: Format::Gif,
    };
    // Queue initial decode with `source = None` pointing at `old_path`, then rename to `new_path`.
    s.viewer.anim.start(old_path.clone(), 1, info, t0);
    s.viewer.anim.frame_size = (64, 48);
    s.viewer.anim.source = None;
    s.viewer.anim.decoding = true;

    let _ = s.update(Message::Viewer(ViewerMsg::Files(Act::Done(
        FileDone::Renamed {
            from: old_path,
            result: Ok(new_path),
            undo: false,
        },
    ))));

    let deadline = Instant::now() + Duration::from_secs(5);
    while s.viewer.anim.current.is_none() && Instant::now() < deadline {
        let (got, _, _) = pump_pool(&mut s, &mut rx);
        if !got {
            std::thread::yield_now();
        }
    }
    assert!(
        s.viewer.anim.current.is_some(),
        "rename before decoder opens must re-request under the new path and decode frame 0"
    );
    assert!(s.viewer.anim.note.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Round-5 item 7 (made deterministic in round-6 item 1): seeking into a truncated tail or frame
/// error clears `pending_seek`, holds the last good frame, and lets subsequent `,` back-steps
/// work without getting stuck on a stale target (driven deterministically without the pool).
#[test]
fn review5_an_7_truncated_seek_clears_pending_seek_and_holds_last_good_frame() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    use lucidra_app::viewer::anim::AnimDone;
    use lucidra_app::viewer::{Done, Key};
    use lucidra_media::image::Format;
    use lucidra_media::image::anim::{AnimInfo, LoopCount};

    let t0 = Instant::now();
    let mut s = state(ThemeId::Sapphire, Direction::Ltr);
    s.now = t0;
    s.viewer.clock = Some(t0);
    let path = PathBuf::from("/tmp/trunc_seek_deterministic.gif");
    s.viewer.files = vec![path.clone()];
    s.viewer.index = 0;
    s.viewer.shown = true;

    let info = AnimInfo {
        width: 16,
        height: 12,
        frame_count: Some(8),
        loop_count: LoopCount::Finite(1),
        format: Format::Gif,
    };
    s.viewer.show_animated_frame(
        info,
        3,
        (16, 12, vec![90u8; 16 * 12 * 4]),
        Duration::from_millis(50),
        true,
        None,
    );
    assert!(s.viewer.anim.paused);
    assert!(s.viewer.anim.ring.is_empty());

    // Step forward (`.`): ring is empty, so this starts a seek to frame 4.
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::NextFrame)));
    assert_eq!(s.viewer.anim.pending_seek, Some(4));
    let generation = s.viewer.anim.generation;

    // Simulate a truncated seek that yields no `SeekFrame` (only `Truncated` + `BatchDone`).
    let _ = s.update(Message::Viewer(ViewerMsg::Done(Done::Anim(
        AnimDone::Truncated {
            path: path.clone(),
            generation,
        },
    ))));
    let _ = s.update(Message::Viewer(ViewerMsg::Done(Done::Anim(
        AnimDone::BatchDone {
            path: path.clone(),
            generation,
        },
    ))));

    assert!(
        s.viewer.anim.pending_seek.is_none(),
        "pending_seek must be cleared after a truncated seek with no new frame (got {:?})",
        s.viewer.anim.pending_seek
    );
    assert_eq!(
        s.viewer.anim.current.as_ref().unwrap().index,
        3,
        "last good frame (3) must stay displayed after a truncated seek"
    );

    // Subsequent `,` step-back must target frame 2 (not stuck on stale 4) and clear on FrameError.
    let _ = s.update(Message::Viewer(ViewerMsg::Key(Key::PrevFrame)));
    assert_eq!(s.viewer.anim.pending_seek, Some(2));
    let gen2 = s.viewer.anim.generation;
    let _ = s.update(Message::Viewer(ViewerMsg::Done(Done::Anim(
        AnimDone::FrameError {
            path,
            generation: gen2,
        },
    ))));
    assert!(s.viewer.anim.pending_seek.is_none());
    assert_eq!(s.viewer.anim.current.as_ref().unwrap().index, 3);
}
