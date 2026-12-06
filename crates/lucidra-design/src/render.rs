// SPDX-License-Identifier: GPL-3.0-or-later
//! Drawing screens to PNGs: every variant, contact sheets per group, logo exports.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use iced::widget::container;
use iced::{Element, Fill, Size};
use lucidra_kit::testing::{self, Direction, ThemeId};
use lucidra_kit::text as kit_text;
use lucidra_kit::themes::c;
use lucidra_kit::tokens::Role;

use super::Screen;
use super::brand::{Accent, Logo};

/// The scales every screen is drawn at.
pub const SCALES: [f32; 2] = [1.0, 2.0];

/// One PNG to draw.
#[derive(Clone, Copy)]
pub struct Variant {
    pub theme: ThemeId,
    pub dir: Direction,
    pub scale: f32,
}

impl Variant {
    /// Daylight / Sapphire x LTR / RTL x 1x / 2x.
    pub fn all() -> Vec<Variant> {
        let mut out = Vec::new();
        for theme in ThemeId::ALL {
            for dir in Direction::ALL {
                for scale in SCALES {
                    out.push(Variant { theme, dir, scale });
                }
            }
        }
        out
    }

    /// `sapphire-rtl@2x.png` (PLAN.md §15.3).
    pub fn file(&self) -> String {
        format!(
            "{}-{}@{}x.png",
            self.theme.id(),
            self.dir.id(),
            self.scale as u32
        )
    }
}

/// `screen` drawn in `theme` with `accent`, in `dir`, at `scale`: `(width, height, rgba)`.
pub fn rgba(
    screen: &Screen,
    accent: Accent,
    theme: ThemeId,
    dir: Direction,
    scale: f32,
) -> (u32, u32, Vec<u8>) {
    // the Player's always-dark chrome takes the accent's Sapphire in both themes (spec §9.4)
    lucidra_kit::media::set_chrome(accent.theme(ThemeId::Sapphire));
    testing::render_rgba_in(screen.view, screen.size, scale, accent.theme(theme), dir)
}

/// Every variant of every screen in `screens` written under `out/<group>-<name>/`, on
/// `threads` threads. Returns the files written.
pub fn screens(
    screens: &[Screen],
    accent: Accent,
    out: &Path,
    threads: usize,
) -> std::io::Result<Vec<PathBuf>> {
    let jobs: Vec<(Screen, Variant)> = screens
        .iter()
        .flat_map(|s| Variant::all().into_iter().map(move |v| (*s, v)))
        .collect();
    let next = AtomicUsize::new(0);
    let written = Mutex::new(Vec::new());
    let failed = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..threads.max(1) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((screen, v)) = jobs.get(i) else {
                        break;
                    };
                    let (w, h, px) = rgba(screen, accent, v.theme, v.dir, v.scale);
                    let path = out.join(screen.id()).join(v.file());
                    let result = std::fs::create_dir_all(path.parent().unwrap())
                        .and_then(|()| testing::write_png(&path, w, h, &px));
                    match result {
                        Ok(()) => {
                            eprintln!("  {}", path.display());
                            written.lock().unwrap().push(path);
                        }
                        Err(e) => *failed.lock().unwrap() = Some(e),
                    }
                }
            });
        }
    });
    if let Some(e) = failed.into_inner().unwrap() {
        return Err(e);
    }
    let mut written = written.into_inner().unwrap();
    written.sort();
    Ok(written)
}

/// The contact sheet of `group`: one row per screen (its four 1x variants, halved, side by
/// side, under a label), from the PNGs already in `out`. Written to `out/_sheets/<group>.png`.
pub fn contact_sheet(group: &str, screens: &[Screen], out: &Path) -> std::io::Result<PathBuf> {
    const GAP: usize = 16;
    const LABEL_H: usize = 28;
    let order: Vec<Variant> = ThemeId::ALL
        .into_iter()
        .flat_map(|theme| {
            Direction::ALL.into_iter().map(move |dir| Variant {
                theme,
                dir,
                scale: 1.0,
            })
        })
        .collect();
    type Tile = (usize, usize, Vec<u8>);
    let mut rows: Vec<(String, Vec<Tile>)> = Vec::new();
    for s in screens.iter().filter(|s| s.group == group) {
        let mut tiles = Vec::new();
        for v in &order {
            let bytes = std::fs::read(out.join(s.id()).join(v.file()))?;
            let (w, h, px) = testing::decode_png(&bytes)?;
            tiles.push(halve(w as usize, h as usize, &px));
        }
        rows.push((s.id(), tiles));
    }
    if rows.is_empty() {
        return Err(std::io::Error::other(format!(
            "no screens in group {group}"
        )));
    }
    let width = rows
        .iter()
        .map(|(_, t)| t.iter().map(|t| t.0 + GAP).sum::<usize>() + GAP)
        .max()
        .unwrap();
    let height: usize = rows
        .iter()
        .map(|(_, t)| LABEL_H + t.iter().map(|t| t.1).max().unwrap() + GAP)
        .sum::<usize>()
        + GAP;
    let bg = [0x1a, 0x1d, 0x24, 0xff];
    let mut sheet: Vec<u8> = bg
        .iter()
        .copied()
        .cycle()
        .take(width * height * 4)
        .collect();
    let mut y = GAP;
    for (id, tiles) in &rows {
        let captions: Vec<String> = std::iter::once(id.clone())
            .chain(
                order
                    .iter()
                    .skip(1)
                    .map(|v| format!("{}-{}", v.theme.id(), v.dir.id())),
            )
            .collect();
        let mut x = GAP;
        for (i, (tw, th, px)) in tiles.iter().enumerate() {
            let caption = match i {
                0 => format!(
                    "{}   ·   {}-{}",
                    captions[0],
                    order[0].theme.id(),
                    order[0].dir.id()
                ),
                _ => captions[i].clone(),
            };
            let (lw, lh, lpx) = label(&caption, *tw as f32, LABEL_H as f32);
            blit(&mut sheet, width, x, y, lw as usize, lh as usize, &lpx);
            blit(&mut sheet, width, x, y + LABEL_H, *tw, *th, px);
            x += tw + GAP;
        }
        y += LABEL_H + tiles.iter().map(|t| t.1).max().unwrap() + GAP;
    }
    let path = out.join("_sheets").join(format!("{group}.png"));
    std::fs::create_dir_all(path.parent().unwrap())?;
    testing::write_png(&path, width as u32, height as u32, &sheet)?;
    Ok(path)
}

fn label(s: &str, width: f32, height: f32) -> (u32, u32, Vec<u8>) {
    let s = s.to_owned();
    testing::render_rgba(
        move || -> Element<'static, ()> {
            container(kit_text::text(Role::ROW_TITLE, s).color(c().text))
                .center_y(Fill)
                .width(Fill)
                .into()
        },
        Size::new(width, height),
        1.0,
        ThemeId::Sapphire,
        Direction::Ltr,
    )
}

/// A 2x2 box filter.
fn halve(w: usize, h: usize, px: &[u8]) -> (usize, usize, Vec<u8>) {
    let (hw, hh) = (w / 2, h / 2);
    let mut out = Vec::with_capacity(hw * hh * 4);
    for y in 0..hh {
        for x in 0..hw {
            for ch in 0..4 {
                let at =
                    |dx: usize, dy: usize| u32::from(px[((2 * y + dy) * w + 2 * x + dx) * 4 + ch]);
                out.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    (hw, hh, out)
}

fn blit(dst: &mut [u8], dw: usize, x: usize, y: usize, w: usize, h: usize, src: &[u8]) {
    for row in 0..h {
        let to = ((y + row) * dw + x) * 4;
        dst[to..to + w * 4].copy_from_slice(&src[row * w * 4..(row + 1) * w * 4]);
    }
}

/// Logo PNG sizes (`design/brand/logo-<x>-<size>.png`).
pub const LOGO_SIZES: [u32; 6] = [16, 32, 64, 128, 256, 512];

/// Every logo at every `LOGO_SIZES`, transparent, into `dir`.
pub fn logos(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for logo in Logo::ALL {
        for px in LOGO_SIZES {
            let rgba = super::brand::rasterise(logo, px).map_err(std::io::Error::other)?;
            let path = dir.join(format!("logo-{}-{px}.png", logo.id()));
            testing::write_png(&path, px, px, &rgba)?;
            out.push(path);
        }
    }
    Ok(out)
}
