// Ported from OpenCircle (https://github.com/AmerAlreyahi/OpenCircle), src/shared/kit/testing/mod.rs. MIT License, Copyright (c) 2026 Amer Zuher Alreyahi — see LICENSES/MIT-OpenCircle.txt. Lucidra modifications: GPL-3.0-or-later.
//! The UI's test harness (cargo feature `testing`): headless renders (`shot`),
//! golden images (`golden`), the kit's gallery sheets (`gallery`), and the
//! public entry point other crates use to draw any view to a PNG
//! ([`render_png`], [`render_rgba`]).
//!
//! Everything here draws with iced's CPU renderer (tiny-skia), the fallback
//! half of `iced::Renderer` (ADR 0001): no GPU and no window are needed, so it
//! runs in CI and in GPU-less cloud sessions. With this feature on (and not on
//! Windows), the font system holds the bundled faces only (Inter, Noto Sans
//! Arabic, JetBrains Mono, the icon font), so a render does not depend on the
//! machine's fonts.
//!
//! ```no_run
//! use iced::Size;
//! use lucidra_kit::testing::{Direction, ThemeId, render_png};
//! use lucidra_kit::{text, tokens::Role};
//!
//! render_png(
//!     || -> iced::Element<'_, ()> { text::text(Role::ROW_TITLE, "Hello").into() },
//!     Size::new(320.0, 120.0),
//!     2.0,
//!     ThemeId::Sapphire,
//!     Direction::Rtl,
//!     std::path::Path::new("design/screens/hello/sapphire-rtl@2x.png"),
//! )
//! .unwrap();
//! ```
pub mod golden;
pub mod gpu;
pub mod mock;
pub mod shot;

#[cfg(test)]
mod gallery;

use std::path::Path;

use iced::{Element, Size};

use super::themes::{self, DAYLIGHT, SAPPHIRE, Theme};

/// Right to left for as long as the guard lives (a view and its size are built
/// in it). OpenCircle also switched its app language here; the kit has none.
#[must_use]
pub struct Arabic(#[allow(dead_code)] super::dir::Scope);

pub fn arabic() -> Arabic {
    Arabic(super::dir::scope(true))
}

/// The two app themes screens are designed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeId {
    /// The light theme.
    Daylight,
    /// The dark theme (the kit's default).
    Sapphire,
}

impl ThemeId {
    pub const ALL: [ThemeId; 2] = [ThemeId::Daylight, ThemeId::Sapphire];

    /// The kit theme.
    pub fn theme(self) -> &'static Theme {
        match self {
            ThemeId::Daylight => &DAYLIGHT,
            ThemeId::Sapphire => &SAPPHIRE,
        }
    }

    /// `daylight` / `sapphire` (file names).
    pub fn id(self) -> &'static str {
        self.theme().id
    }
}

/// The layout direction a view is built in (`dir::scope`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    /// Left to right (English).
    Ltr,
    /// Right to left (Arabic): rows mirror, text aligns to the right.
    Rtl,
}

impl Direction {
    pub const ALL: [Direction; 2] = [Direction::Ltr, Direction::Rtl];

    /// `ltr` / `rtl` (file names).
    pub fn id(self) -> &'static str {
        match self {
            Direction::Ltr => "ltr",
            Direction::Rtl => "rtl",
        }
    }

    pub fn is_rtl(self) -> bool {
        self == Direction::Rtl
    }
}

/// `view` drawn headlessly: built in `theme` and `direction` (both set on this
/// thread only while `view` runs, then restored), laid out at `logical_size`
/// and rasterised at `scale` over the theme's window colour. Returns
/// `(width, height, rgba)` in physical pixels (`logical_size * scale`, rounded).
///
/// `view` is a closure because the kit's parts read the theme and direction
/// while they are built.
pub fn render_rgba<'a, Message: 'a>(
    view: impl FnOnce() -> Element<'a, Message>,
    logical_size: Size,
    scale: f32,
    theme: ThemeId,
    direction: Direction,
) -> (u32, u32, Vec<u8>) {
    render_rgba_in(view, logical_size, scale, theme.theme(), direction)
}

/// [`render_rgba`] in any kit `Theme` (a design render with a proposed accent: a copy of
/// Daylight or Sapphire with other accent colours, `&'static`).
pub fn render_rgba_in<'a, Message: 'a>(
    view: impl FnOnce() -> Element<'a, Message>,
    logical_size: Size,
    scale: f32,
    theme: &'static Theme,
    direction: Direction,
) -> (u32, u32, Vec<u8>) {
    let before = themes::base();
    themes::set(theme);
    let _dir = super::dir::scope(direction.is_rtl());
    let (w, h) = (
        (logical_size.width * scale).round() as u32,
        (logical_size.height * scale).round() as u32,
    );
    let mut renderer = shot::renderer();
    let element = view();
    let px = shot::paint(element, &mut renderer, (w, h), scale, themes::c().bg);
    themes::set(before);
    (w, h, px)
}

/// [`render_rgba`] with the scroll area `scrolled.0` scrolled `scrolled.1` px down first (a huge
/// number: to its end).
pub fn render_rgba_scrolled<'a, Message: 'a>(
    view: impl FnOnce() -> Element<'a, Message>,
    logical_size: Size,
    scale: f32,
    theme: ThemeId,
    direction: Direction,
    scrolled: (&'static str, f32),
) -> (u32, u32, Vec<u8>) {
    let before = themes::base();
    themes::set(theme.theme());
    let _dir = super::dir::scope(direction.is_rtl());
    let (w, h) = (
        (logical_size.width * scale).round() as u32,
        (logical_size.height * scale).round() as u32,
    );
    let mut renderer = shot::renderer();
    let element = view();
    let px = shot::paint_scrolled(
        element,
        &mut renderer,
        (w, h),
        scale,
        themes::c().bg,
        Some(scrolled),
    );
    themes::set(before);
    (w, h, px)
}

/// [`render_rgba`] written to `path` as an 8-bit RGBA PNG (parent folders made).
pub fn render_png<'a, Message: 'a>(
    view: impl FnOnce() -> Element<'a, Message>,
    logical_size: Size,
    scale: f32,
    theme: ThemeId,
    direction: Direction,
    path: &Path,
) -> std::io::Result<()> {
    let (w, h, px) = render_rgba(view, logical_size, scale, theme, direction);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_png(path, w, h, &px)
}

/// True where the bundled Inter is the UI font, i.e. where renders are
/// comparable with committed goldens (Linux and macOS CI; not Windows, whose UI
/// font is Segoe UI).
pub fn goldens_comparable() -> bool {
    golden::enabled()
}

/// RGBA `rgba` (`width` x `height`) as an 8-bit PNG file.
pub fn write_png(path: &Path, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    std::fs::write(path, encode_png(width, height, rgba)?)
}

/// RGBA as 8-bit PNG bytes.
pub fn encode_png(width: u32, height: u32, rgba: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // committed goldens: smaller files are worth the encode time
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
    writer
        .write_image_data(rgba)
        .map_err(std::io::Error::other)?;
    writer.finish().map_err(std::io::Error::other)?;
    Ok(out)
}

/// A PNG's `(width, height, rgba)`; any colour type is expanded to 8-bit RGBA.
pub fn decode_png(bytes: &[u8]) -> std::io::Result<(u32, u32, Vec<u8>)> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(std::io::Error::other)?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| std::io::Error::other("PNG too large"))?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).map_err(std::io::Error::other)?;
    buf.truncate(info.buffer_size());
    let rgba = match info.color_type {
        png::ColorType::Rgba => buf,
        png::ColorType::Rgb => buf
            .chunks(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => buf
            .chunks(2)
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Grayscale => buf.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return Err(std::io::Error::other("indexed PNG not expanded")),
    };
    Ok((info.width, info.height, rgba))
}
