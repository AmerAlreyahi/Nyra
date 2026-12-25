// SPDX-License-Identifier: GPL-3.0-or-later
//! A film on the graphics card brings nothing along that it does not use. A program of its own: it looks
//! at what is loaded in the process.
#![cfg(windows)]
mod support;

use std::time::{Duration, Instant};

use lucidra_player::mpv::{self, video::VideoMpv};
use lucidra_player::{VideoEngine, VideoOptions};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::core::HSTRING;

/// 2026-12-24: every film loaded NVIDIA's CUDA and Direct3D 9 (35 MB, 100 ms), only to see whether they
/// were of use, and compiled the same drawing programs again (50 ms).
#[test]
fn a_film_loads_no_other_graphics_system_and_keeps_its_shaders() {
    if std::env::var_os("LUCIDRA_ANGLE").is_none() || mpv::library().is_err() {
        eprintln!("SKIP (no ANGLE or no libmpv here)");
        return;
    }
    let dir = support::temp_dir("film-light");
    let file = dir.join("clip.y4m");
    support::y4m_clip(&file, 320, 180, 25, 1.0);
    let shaders = dir.join("shaders");
    let options = VideoOptions {
        audio_out: Some("null".into()),
        card: true,
        shaders: Some(shaders.clone()),
        ..VideoOptions::default()
    };
    let engine = VideoMpv::new(&options, |_| {}).expect("an engine");
    engine.frames().set_target(320, 180);
    engine.load(&file, 0.0, true);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < deadline, "no frame");
        std::thread::sleep(Duration::from_millis(20));
        match engine.frames().take(0) {
            Some(f) if f.card.is_some() => break,
            Some(f) if !f.data.is_empty() => {
                eprintln!("SKIP (this PC's graphics cannot: the software way was taken)");
                return;
            }
            _ => {}
        }
    }
    for name in ["nvcuda.dll", "dxva2.dll", "d3d9.dll"] {
        // SAFETY: a NUL-ended name; the module is only looked up.
        let loaded = unsafe { GetModuleHandleW(&HSTRING::from(name)) }.is_ok();
        assert!(!loaded, "{name} was loaded for a film");
    }
    drop(engine);
    let kept = std::fs::read_dir(&shaders).map_or(0, Iterator::count);
    assert!(kept > 0, "the shaders were not kept");
    let _ = std::fs::remove_dir_all(&dir);
}
