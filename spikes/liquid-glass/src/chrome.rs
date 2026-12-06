//! Lucidra-style chrome laid out in points on a 1440 × 900 logical window: the viewer's
//! floating toolbar pill, a round play button and the 380-wide info panel (docs/design §10.2).
//! Shared by the headless renderer and the iced demo.

use crate::glass::material::{Appearance, Color, Material, Shadow, Tone};
use crate::glass::renderer::{Corner, GlassRect};

pub const W: f32 = 1440.0;
pub const H: f32 = 900.0;

/// Sapphire `text`.
pub const TEXT: [u8; 3] = [0xf0, 0xf7, 0xff];
/// Secondary labels (stronger than `text_muted`, which fails AA for text).
pub const TEXT_DIM: f32 = 0.68;
/// Sapphire accent A.
pub const ACCENT: u32 = 0xb197ff;
/// `fixed::ON_ACCENT`.
pub const ON_ACCENT: [u8; 3] = [0x02, 0x06, 0x17];
/// `fixed::GLASS`, the current flat panel: rgba(8, 12, 24, 0.72).
pub const FLAT: [f32; 4] = [8.0 / 255.0, 12.0 / 255.0, 24.0 / 255.0, 0.72];
/// Sapphire `rim`: rgba(155, 205, 255, 0.17).
pub const RIM: [f32; 4] = [155.0 / 255.0, 205.0 / 255.0, 1.0, 0.17];

pub struct Layout {
    pub toolbar: (f32, f32, f32, f32),
    pub play: (f32, f32, f32, f32),
    pub panel: (f32, f32, f32, f32),
}

pub fn layout() -> Layout {
    let (tw, th) = (560.0, 56.0);
    let tx = (W - tw) / 2.0;
    let ty = H - 16.0 - th;
    Layout {
        toolbar: (tx, ty, tw, th),
        play: (tx - 12.0 - 44.0, ty + 6.0, 44.0, 44.0),
        panel: (W - 12.0 - 380.0, 12.0, 380.0, H - 24.0),
    }
}

/// Lucidra's dark chrome glass: liquid-rust's `regular` preset, kept dark (labels are white in
/// Lucidra's dark media chrome, so the glass must not flip light over bright media), more frost
/// (owner, 2026-12-06: "a little more blur, similar to macOS Liquid Glass": 8 → 13 pt) and a deeper
/// dark face so white text stays legible over snow and sky. No drop shadow (Lucidra draws none).
pub fn lucidra_glass() -> Material {
    Material {
        frost: 13.0,
        dark_tone: Tone {
            lift: 0.02,
            luminance: 0.2,
            luminance_mix: 0.5,
            lighten: 0.0,
            darken_to: 0.1,
            darken: 0.5,
        },
        shadow: Shadow {
            offset_y: 0.0,
            blur: 0.0,
            opacity: 0.0,
        },
        ..Material::regular()
    }
}

/// Primary action: stained glass in the accent colour.
pub fn lucidra_tinted() -> Material {
    Material::tinted(Color::hex(ACCENT).with_alpha(0.85))
}

/// Dark scheme; small glass does not flip with content (white labels would vanish).
pub fn appearance() -> Appearance {
    Appearance {
        dark: true,
        adapt_to_content: false,
        ..Appearance::default()
    }
}

pub fn glass_shapes() -> Vec<GlassRect> {
    let l = layout();
    let g = lucidra_glass();
    let r = |(x, y, w, h): (f32, f32, f32, f32), corner, material| GlassRect {
        x,
        y,
        w,
        h,
        corner,
        material,
    };
    vec![
        r(l.panel, Corner::Smooth(18.0), g),
        r(l.toolbar, Corner::Capsule, g),
        r(l.play, Corner::Capsule, lucidra_tinted()),
    ]
}

/// `n` equal glass tiles (200 × 120) spread over the window, for the scaling measurement.
pub fn tiles(n: usize) -> Vec<GlassRect> {
    let g = lucidra_glass();
    let cols = 6;
    (0..n)
        .map(|i| {
            let (c, row) = ((i % cols) as f32, (i / cols) as f32);
            GlassRect {
                x: 24.0 + c * 232.0,
                y: 24.0 + row * 150.0,
                w: 200.0,
                h: 120.0,
                corner: Corner::Smooth(18.0),
                material: g,
            }
        })
        .collect()
}

/// Things drawn on top of the glass (or flat panel), in points.
#[derive(Clone, Debug)]
pub enum Item {
    /// Lucide glyph centred at (x, y).
    Icon {
        ch: char,
        x: f32,
        y: f32,
        size: f32,
        rgb: [u8; 3],
        alpha: f32,
    },
    /// Text with its top-left at (x, y) (line box), Inter.
    Text {
        s: String,
        x: f32,
        y: f32,
        size: f32,
        rgb: [u8; 3],
        alpha: f32,
    },
    /// 1 pt line.
    Line {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        alpha: f32,
    },
}

pub const ZOOM_OUT: char = '\u{e1b6}';
pub const ZOOM_IN: char = '\u{e1b5}';
pub const ROTATE: char = '\u{e14c}';
pub const FLIP: char = '\u{e361}';
pub const HEART: char = '\u{e0f5}';
pub const INFO: char = '\u{e0fe}';
pub const COLUMNS: char = '\u{e09c}';
pub const SLIDESHOW: char = '\u{e152}';
pub const TRASH: char = '\u{e18d}';
pub const MORE: char = '\u{e0ba}';
pub const PLAY: char = '\u{e13f}';
pub const CLOSE: char = '\u{e1b1}';

pub fn overlay() -> Vec<Item> {
    let l = layout();
    let mut v = Vec::new();
    let icon = |ch, x, y| Item::Icon {
        ch,
        x,
        y,
        size: 18.0,
        rgb: TEXT,
        alpha: 1.0,
    };
    // Toolbar: [− 26% +] | [rotate flip ♥] | [info compare slideshow] | [trash more]
    let (tx, ty, tw, th) = l.toolbar;
    let cy = ty + th / 2.0;
    let mut x = tx + 30.0;
    let groups: [&[Option<char>]; 4] = [
        &[Some(ZOOM_OUT), None, Some(ZOOM_IN)],
        &[Some(ROTATE), Some(FLIP), Some(HEART)],
        &[Some(INFO), Some(COLUMNS), Some(SLIDESHOW)],
        &[Some(TRASH), Some(MORE)],
    ];
    for (gi, group) in groups.iter().enumerate() {
        if gi > 0 {
            x += 8.0;
            v.push(Item::Line {
                x0: x,
                y0: cy - 12.0,
                x1: x,
                y1: cy + 12.0,
                alpha: 0.22,
            });
            x += 9.0;
        }
        for item in group.iter() {
            match item {
                Some(ch) => {
                    v.push(icon(*ch, x + 20.0, cy));
                    x += 40.0;
                }
                None => {
                    v.push(Item::Text {
                        s: "26%".into(),
                        x: x + 8.0,
                        y: cy - 9.0,
                        size: 14.0,
                        rgb: TEXT,
                        alpha: 1.0,
                    });
                    x += 48.0;
                }
            }
        }
    }
    let _ = tw;
    // Play button (dark glyph on the accent-tinted glass).
    let (px, py, pw, ph) = l.play;
    v.push(Item::Icon {
        ch: PLAY,
        x: px + pw / 2.0 + 1.0,
        y: py + ph / 2.0,
        size: 18.0,
        rgb: ON_ACCENT,
        alpha: 1.0,
    });
    // Info panel.
    let (x0, y0, w0, _) = l.panel;
    v.push(Item::Text {
        s: "Info".into(),
        x: x0 + 24.0,
        y: y0 + 22.0,
        size: 18.0,
        rgb: TEXT,
        alpha: 1.0,
    });
    v.push(icon(CLOSE, x0 + w0 - 34.0, y0 + 34.0));
    v.push(Item::Line {
        x0: x0 + 24.0,
        y0: y0 + 64.0,
        x1: x0 + w0 - 24.0,
        y1: y0 + 64.0,
        alpha: 0.16,
    });
    let rows = [
        ("File", "IMG_2041.HEIC"),
        ("Dimensions", "4032 × 3024 · 12.2 MP"),
        ("Size", "3.1 MB"),
        ("Taken", "12 Oct 2026, 08:14"),
        ("Camera", "FUJIFILM X-T5"),
        ("Lens", "XF16-55mmF2.8 R LM WR"),
        ("Exposure", "1/500 s · f/8 · ISO 160"),
        ("Focal length", "23 mm (35 mm equiv.)"),
        ("Location", "Grindelwald, Switzerland"),
        ("Folder", "Pictures / 2026 / Alps"),
    ];
    let mut y = y0 + 84.0;
    for (k, val) in rows {
        v.push(Item::Text {
            s: k.into(),
            x: x0 + 24.0,
            y,
            size: 12.0,
            rgb: TEXT,
            alpha: TEXT_DIM,
        });
        v.push(Item::Text {
            s: val.into(),
            x: x0 + 24.0,
            y: y + 17.0,
            size: 14.0,
            rgb: TEXT,
            alpha: 1.0,
        });
        y += 52.0;
    }
    v.push(Item::Line {
        x0: x0 + 24.0,
        y0: y + 4.0,
        x1: x0 + w0 - 24.0,
        y1: y + 4.0,
        alpha: 0.16,
    });
    v.push(Item::Text {
        s: "Glass spike: refraction ported from liquid-rust.".into(),
        x: x0 + 24.0,
        y: y + 20.0,
        size: 12.0,
        rgb: TEXT,
        alpha: TEXT_DIM,
    });
    v
}

/// Rectangles (points) whose backdrop the contrast check samples: the toolbar's label band
/// and the panel's text column.
/// x, y, w, h in points.
pub type Rect = (f32, f32, f32, f32);

pub fn contrast_regions() -> Vec<(&'static str, Rect)> {
    let l = layout();
    let (tx, ty, tw, th) = l.toolbar;
    let (px, py, _, _) = l.panel;
    vec![
        ("toolbar", (tx + 24.0, ty + 14.0, tw - 48.0, th - 28.0)),
        ("panel", (px + 24.0, py + 84.0, 300.0, 520.0)),
    ]
}
