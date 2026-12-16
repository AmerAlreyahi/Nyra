//! CPU drawing for the headless renderer: labels/icons on top of the glass, the flat-panel
//! comparison, PNG output and the contrast check.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};

use crate::chrome::{self, Item};
use crate::glass::renderer::{Corner, GlassRect};

pub static INTER: &[u8] = include_bytes!("../../../crates/lucidra-kit/assets/fonts/Inter.ttf");
pub static LUCIDE: &[u8] =
    include_bytes!("../../../crates/lucidra-kit/assets/lucide/lucide-subset.ttf");

/// sRGB-encoded RGBA8 image.
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Image {
    fn blend(&mut self, x: i64, y: i64, rgb: [f32; 3], a: f32) {
        if x < 0 || y < 0 || x >= i64::from(self.w) || y >= i64::from(self.h) || a <= 0.0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        for (d, s) in self.px[i..i + 3].iter_mut().zip(rgb) {
            let v = f32::from(*d) / 255.0;
            *d = ((v * (1.0 - a) + s * a) * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
        }
    }

    pub fn save_png(&self, path: &std::path::Path) -> std::io::Result<()> {
        let file = std::io::BufWriter::new(std::fs::File::create(path)?);
        let mut enc = png::Encoder::new(file, self.w, self.h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Best);
        let mut w = enc.write_header().map_err(std::io::Error::other)?;
        w.write_image_data(&self.px)
            .map_err(std::io::Error::other)?;
        Ok(())
    }

    pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Image {
        let mut px = Vec::with_capacity((w * h * 4) as usize);
        for row in y..y + h {
            let s = ((row * self.w + x) * 4) as usize;
            px.extend_from_slice(&self.px[s..s + (w * 4) as usize]);
        }
        Image { w, h, px }
    }
}

fn rgbf(c: [u8; 3]) -> [f32; 3] {
    [
        f32::from(c[0]) / 255.0,
        f32::from(c[1]) / 255.0,
        f32::from(c[2]) / 255.0,
    ]
}

/// Signed distance to a rounded box with circular corners (used for the flat panels).
fn sd_rrect(px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hw - r);
    let qy = (py - cy).abs() - (hh - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Lucidra's current flat chrome: `fixed::GLASS` fill plus the 1 px Sapphire rim.
pub fn draw_flat(img: &mut Image, shapes: &[GlassRect], scale: f32) {
    for g in shapes {
        let (x, y, w, h) = (g.x * scale, g.y * scale, g.w * scale, g.h * scale);
        let r = match g.corner {
            Corner::Capsule => w.min(h) / 2.0,
            Corner::Smooth(r) => r * scale,
        };
        let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0, h / 2.0);
        let rim_w = scale.max(1.0);
        for py in (y.floor() as i64 - 1)..(y + h).ceil() as i64 + 1 {
            for px in (x.floor() as i64 - 1)..(x + w).ceil() as i64 + 1 {
                let d = sd_rrect(px as f32 + 0.5, py as f32 + 0.5, cx, cy, hw, hh, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                // The primary button is an accent fill today (see design/screens/player-controls).
                match g.material.tint {
                    Some(t) => img.blend(px, py, [t.r, t.g, t.b], cov),
                    None => img.blend(
                        px,
                        py,
                        [chrome::FLAT[0], chrome::FLAT[1], chrome::FLAT[2]],
                        chrome::FLAT[3] * cov,
                    ),
                }
                let ring =
                    ((0.5 - d).clamp(0.0, 1.0) - (0.5 - (d + rim_w)).clamp(0.0, 1.0)).max(0.0);
                img.blend(
                    px,
                    py,
                    [chrome::RIM[0], chrome::RIM[1], chrome::RIM[2]],
                    chrome::RIM[3] * ring,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_glyphs(
    img: &mut Image,
    font: &FontRef<'_>,
    s: &str,
    x: f32,
    y_top: f32,
    size_px: f32,
    rgb: [f32; 3],
    alpha: f32,
    center: Option<(f32, f32)>,
) {
    let sf = font.as_scaled(PxScale::from(size_px));
    let mut pen = x;
    let baseline = y_top + sf.ascent();
    let mut prev = None;
    for ch in s.chars() {
        let id = sf.glyph_id(ch);
        if let Some(p) = prev {
            pen += sf.kern(p, id);
        }
        let mut glyph = id.with_scale_and_position(sf.scale(), ab_glyph::point(pen, baseline));
        pen += sf.h_advance(id);
        prev = Some(id);
        if let Some((cx, cy)) = center {
            // Icon: centre the outline's pixel bounds on (cx, cy).
            if let Some(o) = font.outline_glyph(glyph.clone()) {
                let b = o.px_bounds();
                glyph.position.x += cx - (b.min.x + b.max.x) / 2.0;
                glyph.position.y += cy - (b.min.y + b.max.y) / 2.0;
            }
        }
        if let Some(o) = font.outline_glyph(glyph) {
            let b = o.px_bounds();
            o.draw(|gx, gy, c| {
                img.blend(
                    b.min.x as i64 + i64::from(gx),
                    b.min.y as i64 + i64::from(gy),
                    rgb,
                    c * alpha,
                )
            });
        }
    }
}

/// Labels, icons and dividers on top of the chrome.
pub fn draw_overlay(img: &mut Image, items: &[Item], scale: f32) {
    let inter = FontRef::try_from_slice(INTER).expect("Inter");
    let lucide = FontRef::try_from_slice(LUCIDE).expect("Lucide");
    for it in items {
        match it {
            Item::Icon {
                ch,
                x,
                y,
                size,
                rgb,
                alpha,
            } => {
                draw_glyphs(
                    img,
                    &lucide,
                    &ch.to_string(),
                    0.0,
                    0.0,
                    size * scale,
                    rgbf(*rgb),
                    *alpha,
                    Some((x * scale, y * scale)),
                );
            }
            Item::Text {
                s,
                x,
                y,
                size,
                rgb,
                alpha,
            } => draw_glyphs(
                img,
                &inter,
                s,
                x * scale,
                y * scale,
                size * scale,
                rgbf(*rgb),
                *alpha,
                None,
            ),
            Item::Line {
                x0,
                y0,
                x1,
                y1,
                alpha,
            } => {
                let (x0, y0, x1, y1) = (x0 * scale, y0 * scale, x1 * scale, y1 * scale);
                let t = scale.max(1.0);
                let (xa, xb) = (x0.min(x1), x0.max(x1).max(x0.min(x1) + t));
                let (ya, yb) = (y0.min(y1), y0.max(y1).max(y0.min(y1) + t));
                for py in ya.floor() as i64..yb.ceil() as i64 {
                    for px in xa.floor() as i64..xb.ceil() as i64 {
                        img.blend(px, py, [1.0, 1.0, 1.0], *alpha);
                    }
                }
            }
        }
    }
}

fn srgb_to_lin(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance of an sRGB pixel.
fn rel_lum(p: &[u8]) -> f32 {
    0.2126 * srgb_to_lin(f32::from(p[0]) / 255.0)
        + 0.7152 * srgb_to_lin(f32::from(p[1]) / 255.0)
        + 0.0722 * srgb_to_lin(f32::from(p[2]) / 255.0)
}

#[derive(Debug, Clone, Copy)]
pub struct Contrast {
    /// Text vs the median background luminance.
    pub median: f32,
    /// Text vs the brightest 5 % of the background (worst case for white labels).
    pub worst: f32,
}

/// Contrast of Sapphire `text` against the chrome background inside `rect` (points), measured
/// on the image *before* labels are drawn.
pub fn contrast(img: &Image, rect: (f32, f32, f32, f32), scale: f32) -> Contrast {
    let (x, y, w, h) = (
        rect.0 * scale,
        rect.1 * scale,
        rect.2 * scale,
        rect.3 * scale,
    );
    let mut l: Vec<f32> = Vec::new();
    for py in y as u32..(y + h) as u32 {
        for px in x as u32..(x + w) as u32 {
            let i = ((py * img.w + px) * 4) as usize;
            l.push(rel_lum(&img.px[i..i + 3]));
        }
    }
    l.sort_by(f32::total_cmp);
    let text = rel_lum(&chrome::TEXT);
    let ratio = |b: f32| (text + 0.05) / (b + 0.05);
    Contrast {
        median: ratio(l[l.len() / 2]),
        worst: ratio(l[(l.len() * 95 / 100).min(l.len() - 1)]),
    }
}
