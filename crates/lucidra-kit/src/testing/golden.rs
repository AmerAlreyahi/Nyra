// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/testing/golden.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! Golden images: a view rendered as its window draws it, compared with a PNG
//! under `tests/fixtures/<dir>/`. `LUCIDRA_UPDATE_GOLDEN=1` writes them
//! anew (then look at every one). Drawn with the bundled faces only and compared on
//! Linux (`enabled`); elsewhere nothing is compared.
use std::path::{Path, PathBuf};

use iced::{Element, Size};

use super::super::themes::{self, DAYLIGHT, SAPPHIRE, Theme};
use super::shot;

/// Lucidra (ADR 0001): compared on Linux only, where the bundled Inter is the UI
/// font and the CI runners are x86-64 (macOS draws with Inter too, but its arm64
/// rasteriser paths differ in anti-aliasing; Windows' UI font is Segoe UI).
pub fn enabled() -> bool {
    cfg!(target_os = "linux") && super::super::text::ui_font_name() == "Inter"
}

fn file(dir: &str, name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(dir)
        .join(format!("{name}.png"))
}

/// `view` at each of `scales` (logical `size`) against
/// `<dir>/<name>@<scale>x.png`: what differs, one line each.
pub fn check<'a, Message: 'a>(
    dir: &str,
    name: &str,
    size: Size,
    scales: &[f32],
    view: impl Fn() -> Element<'a, Message>,
) -> Vec<String> {
    if !enabled() {
        return Vec::new();
    }
    let mut failed = Vec::new();
    // design-fidelity sheets: also draw every view at 1x and 2x into this folder (no comparing)
    if let Some(out) = std::env::var_os("LUCIDRA_RENDER_SCALES_OUT") {
        for scale in [1.0_f32, 2.0] {
            let (_, px) = shot::redrawn(|i| (i == 0).then(&view), size, scale);
            let (w, h) = ((size.width * scale) as u32, (size.height * scale) as u32);
            let file = Path::new(&out).join(format!("{name}@{scale}x.png"));
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            let _ = super::write_png(&file, w, h, &px);
        }
    }
    for &scale in scales {
        let (_, pixels) = shot::redrawn(|i| (i == 0).then(&view), size, scale);
        let (w, h) = ((size.width * scale) as u32, (size.height * scale) as u32);
        if let Err(e) = compare(dir, &format!("{name}@{scale}x"), w, h, &pixels) {
            failed.push(e);
        }
    }
    failed
}

/// `each` once per theme (Sapphire, then Daylight), that theme set; it adds
/// what differs to `failed`. Then Sapphire again, and nothing may differ.
pub fn each_theme(mut each: impl FnMut(&'static Theme, &mut Vec<String>)) {
    let mut failed = Vec::new();
    for theme in [&SAPPHIRE, &DAYLIGHT] {
        themes::set(theme);
        each(theme, &mut failed);
    }
    themes::set(&SAPPHIRE);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// RGBA `pixels` (`w` x `h`) against `<dir>/<name>.png`. Tiny differences in
/// anti-aliasing between CPUs are fine: a channel off by more than 24 counts,
/// on more than 0.1 % of the pixels.
pub fn compare(dir: &str, name: &str, w: u32, h: u32, pixels: &[u8]) -> Result<(), String> {
    compare_at(&file(dir, name), dir, name, w, h, pixels)
}

/// [`compare`] with the golden at `file` (another crate's fixtures); `dir` and `name` only
/// name the copy CI uploads on a failure.
pub fn compare_at(
    file: &Path,
    dir: &str,
    name: &str,
    w: u32,
    h: u32,
    pixels: &[u8],
) -> Result<(), String> {
    compare_within(file, dir, name, w, h, pixels, 24)
}

/// [`compare_at`] with `slack` levels a channel may be off: 0 for the OLED goldens, where the
/// 24-level slack of the other themes would hide a grey fill (#141414) on black.
pub fn compare_within(
    file: &Path,
    dir: &str,
    name: &str,
    w: u32,
    h: u32,
    pixels: &[u8],
    slack: u8,
) -> Result<(), String> {
    if std::env::var_os("LUCIDRA_UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        super::write_png(file, w, h, pixels).unwrap();
        return Ok(());
    }
    let Ok(golden) = std::fs::read(file) else {
        return Err(format!("{name}: no golden image"));
    };
    let (gw, gh, golden) = decode(&golden);
    if (gw, gh) != (w, h) {
        return Err(format!("{name}: {w}x{h}, golden {gw}x{gh}"));
    }
    let off = (pixels.chunks(4).zip(golden.chunks(4)))
        .filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > slack))
        .count();
    match off * 1000 > (w * h) as usize {
        true => {
            // CI uploads these on a failure, to see what was drawn instead.
            if let Some(out) = std::env::var_os("LUCIDRA_GOLDEN_OUT") {
                let file = std::path::Path::new(&out)
                    .join(dir)
                    .join(format!("{name}.png"));
                let _ = std::fs::create_dir_all(file.parent().unwrap());
                let _ = super::write_png(&file, w, h, pixels);
            }
            Err(format!("{name}: {off} pixels differ"))
        }
        false => Ok(()),
    }
}

fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    super::decode_png(bytes).expect("a golden PNG decodes")
}
