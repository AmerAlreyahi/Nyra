// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/logo.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The app's logo: the owner's arched window, in its own colours (not the theme's accent).
//! Bundled once as PNGs at the sizes drawn; no SVG at run time.
use iced::widget::image::Handle;

/// The owner's logo (the arched window on transparency), optimised to the sizes drawn
/// (`packaging/icons/make-icons.py` writes them from the 2048 px original).
const SIZES: [(u32, &[u8]); 4] = [
    (32, include_bytes!("../assets/logo/logo-32.png")),
    (64, include_bytes!("../assets/logo/logo-64.png")),
    (128, include_bytes!("../assets/logo/logo-128.png")),
    (256, include_bytes!("../assets/logo/logo-256.png")),
];
/// Pixels wanted per logical pixel (the renderer scales down, so it stays sharp at 2x).
const SCALE: u32 = 2;

thread_local! {
    /// The decoded handle of each bundled size, made once (so the renderer's image cache
    /// keeps its pixels between frames).
    static HANDLES: Vec<Handle> = SIZES.iter().map(|(_, png)| png_handle(png)).collect();
}

/// The logo `px` logical pixels square: the smallest bundled size with `SCALE` pixels per
/// logical pixel (the largest when none is). Its colours are fixed: they do not follow the accent.
pub fn logo(px: u32) -> Handle {
    let want = px.saturating_mul(SCALE);
    let i = SIZES
        .iter()
        .position(|(s, _)| *s >= want)
        .unwrap_or(SIZES.len() - 1);
    HANDLES.with(|h| h[i].clone())
}

/// A bundled RGBA PNG as an image (decode it once: keep the handle).
pub fn png_handle(bytes: &[u8]) -> Handle {
    let (w, h, rgba) = decode(bytes);
    crate::upload::handle(w, h, rgba)
}

fn decode(bytes: &[u8]) -> (u32, u32, Vec<u8>) {
    try_decode(bytes).expect("a bundled PNG decodes")
}

/// The one PNG decoder: RGBA pixels, or None for anything that is not a plain RGBA PNG.
pub fn try_decode(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut rgba = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut rgba).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    rgba.truncate(info.buffer_size());
    Some((info.width, info.height, rgba))
}

#[cfg(test)]
#[path = "logo_tests.rs"]
mod tests;
