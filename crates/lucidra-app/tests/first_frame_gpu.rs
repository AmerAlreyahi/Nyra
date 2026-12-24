// SPDX-License-Identifier: GPL-3.0-or-later
//! Owner 2026-12-23: "why the app takes a while to open pic or video if it was closed, and i see
//! something flashes": the window stood empty for 0.9 s with the photo ready, while the driver
//! compiled the glass's shaders. The first frame has the photo and flat bars; the glass comes in
//! when its thread is done, and the frames asked for meanwhile end. (A process of its own: how the
//! pipeline is made is process-wide.)
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use iced::Size;
use lucidra_app::app::State;
use lucidra_core::settings::{Settings, ThemeMode};
use lucidra_kit::glass::{self, STATS};
use lucidra_kit::testing::mock::{Scene, rgba};
use lucidra_kit::testing::{Direction, ThemeId, gpu};
use lucidra_media::image::orient::Orientation;
use lucidra_media::image::{Format, Header};

const SIZE: Size = Size::new(1280.0, 800.0);

#[test]
fn owner_2026_12_23_the_first_frame_does_not_wait_for_the_glass() {
    let Some(mut r) = gpu::renderer() else {
        let must = std::env::var("LUCIDRA_REQUIRE_GPU").is_ok_and(|v| v == "1");
        assert!(!must, "no wgpu adapter");
        return;
    };
    glass::assume_hardware();
    glass::gpu::make_in_place(false);
    let mut settings = Settings::default();
    settings.appearance.mode = ThemeMode::Dark;
    let mut s = State::new(settings);
    s.window_size = SIZE;
    s.viewer.viewport = SIZE;
    let (w, h) = (1200, 800);
    let header = Header {
        format: Format::Jpeg,
        width: w,
        height: h,
        orientation: Orientation::UPRIGHT,
        file_bytes: 1,
    };
    let px = (w, h, rgba(Scene::Beach, w, h, 1));
    (s.viewer).show_decoded(vec![PathBuf::from("/photos/a.jpg")], 0, header, px, None);
    let mut frame = || {
        let view = || lucidra_app::view::view(&s);
        gpu::frame(&mut r, view, SIZE, 1.0, ThemeId::Sapphire, Direction::Ltr).2
    };
    assert!(!glass::coming() && glass::support().is_none());
    // (a fast driver has the glass before the first frame is drawn, a Mac's: this holds it back)
    let slow = glass::gpu::hold_pipeline();
    let first = frame();
    assert_eq!(
        STATS.draws.load(Ordering::Relaxed),
        0,
        "flat bars, no glass"
    );
    assert!(glass::coming(), "frames are wanted until it shows");
    drop(slow);
    // (the frames a window draws meanwhile)
    let end = Instant::now() + Duration::from_secs(60);
    while glass::coming() {
        assert!(Instant::now() < end, "the frames never end");
        std::thread::sleep(Duration::from_millis(10));
        let _ = frame();
    }
    assert_eq!(glass::support(), Some(true));
    assert_eq!(STATS.pipelines.load(Ordering::Relaxed), 1, "made once");
    assert!(STATS.draws.load(Ordering::Relaxed) > 0);
    // the toolbar is glass now
    std::thread::sleep(lucidra_kit::motion::CHROME_IN);
    let last = frame();
    let bar = |px: &[u8]| {
        let row = |y: usize| px[(y * 1280 + 560) * 4..(y * 1280 + 720) * 4].to_vec();
        (750..780).flat_map(row).collect::<Vec<u8>>()
    };
    assert!(bar(&first) != bar(&last), "the glass covers the flat bar");
}
