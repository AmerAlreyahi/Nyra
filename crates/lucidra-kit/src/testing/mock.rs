// SPDX-License-Identifier: GPL-3.0-or-later
//! Generated placeholder media for design renders and goldens (`docs/design/screens.md`, "Mock
//! data rules": no third-party photos or album art in the repo). Each `Scene` is painted
//! procedurally (gradients, simple shapes, value noise) at any size, the same for the same
//! `seed`, as straight RGBA for `iced::widget::image::Handle::from_rgba`.
//!
//! ```no_run
//! use lucidra_kit::testing::mock::{self, Scene};
//! let handle = mock::handle(Scene::Mountains, 1600, 1000, 7);
//! let photo = iced::widget::image(handle).content_fit(iced::ContentFit::Cover);
//! # let _: iced::Element<'_, ()> = photo.into();
//! ```
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use iced::Color;
use iced::widget::image::Handle;

/// What a placeholder photo shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scene {
    /// A sun low over the sea: warm sky, reflections (landscape).
    Sunset,
    /// High-key sky, layered ridges, snow, a meadow (bright: checks card edges over white).
    Mountains,
    /// Night skyline: stars, a moon, lit windows (low-key).
    CityNight,
    /// A head-and-shoulders silhouette on soft bokeh (portrait aspect).
    Portrait,
    /// Desert dunes under a warm sky (made for ultrawide and panoramas).
    Dunes,
    /// Sky, turquoise sea and sand at noon (bright daylight: the Player's V1 frame).
    Beach,
    /// Geometric shapes on a two-hue gradient (album art, square crops).
    Abstract,
}

impl Scene {
    pub const ALL: [Scene; 7] = [
        Scene::Sunset,
        Scene::Mountains,
        Scene::CityNight,
        Scene::Portrait,
        Scene::Dunes,
        Scene::Beach,
        Scene::Abstract,
    ];

    /// A scene by `seed` (a grid's varied tiles).
    pub fn pick(seed: u64) -> Scene {
        Scene::ALL[(hash(seed ^ 0x5eed) % Scene::ALL.len() as u64) as usize]
    }

    /// The scene's dominant colour (a placeholder before the thumbnail arrives).
    pub fn dominant(self, seed: u64) -> Color {
        let [r, g, b] = tint(
            match self {
                Scene::Sunset => [0.78, 0.42, 0.38],
                Scene::Mountains => [0.66, 0.76, 0.86],
                Scene::CityNight => [0.07, 0.08, 0.17],
                Scene::Portrait => [0.55, 0.47, 0.50],
                Scene::Dunes => [0.86, 0.62, 0.42],
                Scene::Beach => [0.55, 0.78, 0.86],
                Scene::Abstract => {
                    let (a, _) = abstract_hues(seed);
                    a
                }
            },
            seed,
        );
        Color::from_rgb(r, g, b)
    }
}

/// `scene` painted at `width` x `height` for `seed`: straight (not premultiplied) RGBA8.
pub fn rgba(scene: Scene, width: u32, height: u32, seed: u64) -> Vec<u8> {
    let (w, h) = (width.max(1), height.max(1));
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    let p = Params::new(scene, w, h, seed);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let c = tint(p.paint(u, v), seed);
            // a little film grain keeps big gradients from banding
            let grain = (hash2(x as u64, y as u64 ^ seed) & 0xff) as f32 / 255.0 - 0.5;
            for ch in c {
                out.push(((ch + grain * 0.012).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push(255);
        }
    }
    out
}

/// `rgba` as an image handle, made once per (scene, size, seed) and shared after that
/// (a screen renders 8 times; handles are cheap clones).
pub fn handle(scene: Scene, width: u32, height: u32, seed: u64) -> Handle {
    type Key = (Scene, u32, u32, u64);
    static CACHE: OnceLock<Mutex<HashMap<Key, Handle>>> = OnceLock::new();
    let key = (scene, width.max(1), height.max(1), seed);
    let cache = CACHE.get_or_init(Default::default);
    if let Some(h) = cache.lock().unwrap().get(&key) {
        return h.clone();
    }
    let made = Handle::from_rgba(key.1, key.2, rgba(scene, key.1, key.2, seed));
    cache.lock().unwrap().insert(key, made.clone());
    made
}

// --- painting ---

type Rgb = [f32; 3];

struct Params {
    scene: Scene,
    /// width / height
    aspect: f32,
    seed: u64,
    /// per-seed jitters in [0, 1)
    j: [f32; 6],
}

impl Params {
    fn new(scene: Scene, w: u32, h: u32, seed: u64) -> Params {
        let mut j = [0.0; 6];
        for (i, v) in j.iter_mut().enumerate() {
            *v = unit(hash(seed.wrapping_mul(31).wrapping_add(i as u64 + 1)));
        }
        Params {
            scene,
            aspect: w as f32 / h as f32,
            seed,
            j,
        }
    }

    fn paint(&self, u: f32, v: f32) -> Rgb {
        match self.scene {
            Scene::Sunset => self.sunset(u, v),
            Scene::Mountains => self.mountains(u, v),
            Scene::CityNight => self.city(u, v),
            Scene::Portrait => self.portrait(u, v),
            Scene::Dunes => self.dunes(u, v),
            Scene::Beach => self.beach(u, v),
            Scene::Abstract => self.abstract_art(u, v),
        }
    }

    /// x in units of the height (circles stay round at any aspect).
    fn x(&self, u: f32) -> f32 {
        u * self.aspect
    }

    fn sunset(&self, u: f32, v: f32) -> Rgb {
        let horizon = 0.58 + 0.08 * self.j[0];
        let sun = (
            self.x(0.25 + 0.5 * self.j[1]),
            horizon - 0.07 - 0.05 * self.j[2],
        );
        let d = dist((self.x(u), v), sun);
        let glow = (-d * 5.0).exp();
        if v < horizon {
            let t = v / horizon;
            let sky = ramp(
                t,
                &[
                    (0.0, [0.10, 0.11, 0.32]),
                    (0.55, [0.56, 0.27, 0.46]),
                    (0.85, [0.96, 0.52, 0.36]),
                    (1.0, [1.0, 0.74, 0.42]),
                ],
            );
            let disc = 1.0 - smooth(0.055, 0.06, d);
            let headland =
                horizon - 0.05 * (1.0 - smooth(0.0, 0.3, u)) * (1.0 + fbm(u * 6.0, self.seed));
            let c = add(sky, scale([1.0, 0.65, 0.35], glow * 0.55));
            let c = mix(c, [1.0, 0.93, 0.75], disc);
            mix(
                c,
                [0.10, 0.06, 0.12],
                smooth(headland - 0.002, headland + 0.002, v),
            )
        } else {
            let t = (v - horizon) / (1.0 - horizon);
            let sea = mix([0.46, 0.25, 0.33], [0.07, 0.07, 0.17], t.powf(0.7));
            let near = (-(self.x(u) - sun.0).abs() * (7.0 - 4.0 * t)).exp();
            let ripple = 0.5 + 0.5 * (v * 420.0 + 6.0 * noise(u * 30.0, self.seed)).sin();
            add(
                sea,
                scale([1.0, 0.68, 0.38], near * ripple * (1.0 - t * 0.6) * 0.8),
            )
        }
    }

    fn mountains(&self, u: f32, v: f32) -> Rgb {
        let sky = mix(
            [0.50, 0.68, 0.90],
            [0.97, 0.98, 1.0],
            (v / 0.55).clamp(0.0, 1.0).powf(1.3),
        );
        // (base, height, peaks across the frame, colour): far to near
        let layers: [(f32, f32, f32, Rgb); 4] = [
            (0.56, 0.34, 3.0, [0.66, 0.73, 0.84]),
            (0.64, 0.22, 4.0, [0.46, 0.54, 0.66]),
            (0.76, 0.12, 5.0, [0.29, 0.36, 0.43]),
            (0.86, 0.03, 3.0, [0.31, 0.47, 0.25]),
        ];
        let x = self.x(u);
        let mut c = sky;
        for (i, (base, amp, peaks, col)) in layers.into_iter().enumerate() {
            let s = self.seed.wrapping_add(i as u64 * 977);
            // a row of triangular peaks of seeded heights and widths, roughened by noise
            let t = x / self.aspect.max(1.0) * peaks + self.j[i] * 3.0;
            let mut height: f32 = 0.0;
            for k in [t.floor() - 1.0, t.floor(), t.floor() + 1.0] {
                let kk = hash2(k as i64 as u64, s);
                let centre = k + 0.5 + 0.3 * (nth(kk, 1) - 0.5);
                let half = 0.55 + 0.5 * nth(kk, 2);
                let tall = 0.45 + 0.55 * nth(kk, 3);
                height = height.max(tall * (1.0 - (t - centre).abs() / half).max(0.0));
            }
            height += 0.08 * (fbm(t * 4.0, s ^ 3) - 0.5);
            let ridge = base - amp * height;
            if v > ridge {
                let depth = ((v - ridge) / (1.0 - ridge)).clamp(0.0, 1.0);
                let facet = fbm(t * 9.0, s ^ 9);
                let mut l = mix(col, scale(col, 0.72), depth * 0.5 + facet * 0.25);
                if i < 2 {
                    let snowline = base - amp * (0.62 + 0.08 * fbm(t * 6.0, s ^ 4));
                    l = mix(
                        l,
                        [0.96, 0.97, 1.0],
                        1.0 - smooth(snowline - 0.004, snowline + 0.004, v),
                    );
                }
                c = mix(c, l, smooth(0.0, 0.002, v - ridge));
            }
        }
        c
    }

    fn city(&self, u: f32, v: f32) -> Rgb {
        let mut c = ramp(
            v,
            &[
                (0.0, [0.02, 0.03, 0.09]),
                (0.6, [0.08, 0.07, 0.20]),
                (0.85, [0.28, 0.14, 0.30]),
            ],
        );
        let x = self.x(u);
        let (cx, cy) = ((x * 220.0) as u64, (v * 220.0) as u64);
        let star = hash2(cx, cy ^ self.seed);
        if star.is_multiple_of(263) && v < 0.5 {
            c = add(c, scale([0.9, 0.9, 1.0], 0.3 + nth(star, 1) * 0.5));
        }
        let moon = (self.x(0.15 + 0.7 * self.j[0]), 0.14 + 0.08 * self.j[1]);
        let d = dist((x, v), moon);
        c = add(c, scale([0.6, 0.6, 0.8], (-d * 14.0).exp() * 0.35));
        c = mix(c, [0.95, 0.94, 0.86], 1.0 - smooth(0.040, 0.044, d));
        // two rows of buildings: far (dim, short) then near (tall, lit windows)
        for (layer, (cols, low, high, shade)) in
            [(22.0, 0.50, 0.72, 0.09), (11.0, 0.36, 0.80, 0.05)]
                .into_iter()
                .enumerate()
        {
            let across = x * cols / self.aspect.max(1.0) * self.aspect.clamp(0.6, 1.0);
            let col = across.floor();
            let k = hash2(col as u64, self.seed ^ (layer as u64 + 1));
            let top = high - (high - low) * nth(k, 1);
            let inset = across.fract();
            if v > top && (0.06..0.94).contains(&inset) {
                let s = shade * (0.8 + 0.4 * nth(k, 2));
                c = [s, s * 1.1, s * 1.8];
                if layer == 1 {
                    let (fx, fy) = ((inset * 5.0).fract(), ((v - top) * 60.0).fract());
                    let w = hash2(
                        (inset * 5.0) as u64 + col as u64 * 7,
                        ((v - top) * 60.0) as u64 ^ k,
                    );
                    if w % 7 < 3 && (0.3..0.7).contains(&fx) && (0.35..0.75).contains(&fy) {
                        c = mix([1.0, 0.78, 0.42], [0.85, 0.9, 1.0], nth(w, 3) * 0.5);
                    }
                }
            }
        }
        c
    }

    fn portrait(&self, u: f32, v: f32) -> Rgb {
        let (a, b) = ([0.30, 0.36, 0.46], [0.62, 0.48, 0.44]);
        let mut c = mix(a, b, (u * 0.5 + v * 0.5).clamp(0.0, 1.0));
        for i in 0..9u64 {
            let k = hash(self.seed ^ (i * 7919));
            let p = (self.x(nth(k, 1)), nth(k, 2));
            let r = 0.05 + 0.10 * nth(k, 3);
            let d = dist((self.x(u), v), p);
            let bokeh = (1.0 - smooth(r * 0.8, r, d)) * 0.22;
            c = mix(c, [1.0, 0.86, 0.66], bokeh);
        }
        let cx = self.x(0.5);
        let x = self.x(u);
        // shoulders, then neck, then head, then hair
        let body = ellipse((x, v), (cx, 1.02), (0.34, 0.33));
        let neck = ellipse((x, v), (cx, 0.66), (0.065, 0.12));
        let head = ellipse((x, v), (cx, 0.43), (0.14, 0.19));
        let hair = ellipse((x, v), (cx, 0.37), (0.155, 0.17)).min(1.0);
        let skin = mix(
            [0.88, 0.68, 0.55],
            [0.62, 0.44, 0.36],
            smooth(-0.1, 0.15, x - cx),
        );
        let cloth = tint([0.18, 0.24, 0.36], self.seed ^ 3);
        c = mix(c, cloth, edge(body));
        c = mix(c, scale(skin, 0.9), edge(neck));
        c = mix(
            c,
            [0.16, 0.11, 0.09],
            edge(hair) * smooth(0.40, 0.33, v + 0.02 * (x - cx)),
        );
        mix(c, skin, edge(head) * smooth(0.30, 0.36, v))
    }

    fn dunes(&self, u: f32, v: f32) -> Rgb {
        let mut c = mix(
            [0.50, 0.66, 0.86],
            [0.98, 0.82, 0.62],
            (v / 0.5).clamp(0.0, 1.0),
        );
        let sun = (self.x(0.7 + 0.2 * self.j[0]), 0.30);
        c = add(
            c,
            scale(
                [1.0, 0.8, 0.5],
                (-dist((self.x(u), v), sun) * 6.0).exp() * 0.35,
            ),
        );
        for i in 0..4u32 {
            let fi = i as f32;
            let s = self.seed.wrapping_add(u64::from(i) * 31);
            let ph = self.j[i as usize] * std::f32::consts::TAU;
            let x = self.x(u);
            let crest = 0.46 + fi * 0.13
                - 0.07 * (x * (1.6 + fi * 0.7) + ph).sin()
                - 0.03 * (x * (4.1 + fi) + ph * 2.0).sin()
                - 0.02 * fbm(x * 3.0, s);
            if v > crest {
                let slope = (x * (1.6 + fi * 0.7) + ph).cos();
                let base = mix([0.93, 0.62, 0.36], [0.62, 0.30, 0.16], fi / 3.0);
                let lit = 0.78 + 0.22 * smooth(-0.35, 0.35, slope);
                let depth = ((v - crest) * 3.0).clamp(0.0, 1.0);
                c = scale(base, lit * (1.0 - 0.15 * depth));
            }
        }
        c
    }

    fn beach(&self, u: f32, v: f32) -> Rgb {
        let sea_top = 0.45 + 0.05 * self.j[0];
        let x = self.x(u);
        let shore =
            0.72 + 0.04 * (x * 3.0 + self.j[1] * 6.0).sin() + 0.02 * fbm(x * 4.0, self.seed);
        if v < sea_top {
            let sky = mix(
                [0.36, 0.62, 0.92],
                [0.86, 0.94, 1.0],
                (v / sea_top).powf(1.5),
            );
            let cloud =
                smooth(0.55, 0.78, fbm2(x * 2.5, v * 7.0, self.seed ^ 5)) * (1.0 - v / sea_top);
            mix(sky, [1.0, 1.0, 1.0], cloud * 0.9)
        } else if v < shore {
            let t = (v - sea_top) / (shore - sea_top);
            let sea = mix([0.06, 0.38, 0.62], [0.24, 0.80, 0.78], t);
            let foam = 1.0 - smooth(0.0, 0.012, shore - v);
            let glint = smooth(0.82, 0.95, noise(x * 60.0, (v * 200.0) as u64 ^ self.seed));
            mix(
                add(sea, scale([1.0, 1.0, 1.0], glint * 0.35)),
                [0.97, 0.98, 0.98],
                foam,
            )
        } else {
            let t = (v - shore) / (1.0 - shore);
            let wet = 1.0 - smooth(0.0, 0.06, v - shore);
            mix(
                mix([0.95, 0.86, 0.68], [0.88, 0.74, 0.54], t),
                [0.70, 0.62, 0.50],
                wet * 0.6,
            )
        }
    }

    fn abstract_art(&self, u: f32, v: f32) -> Rgb {
        let (a, b) = abstract_hues(self.seed);
        let mut c = mix(a, b, ((u + v) * 0.5).clamp(0.0, 1.0));
        let x = self.x(u);
        for i in 0..5u64 {
            let k = hash(self.seed ^ (i * 104_729));
            let p = (self.x(0.15 + 0.7 * nth(k, 1)), 0.15 + 0.7 * nth(k, 2));
            let r = 0.10 + 0.16 * nth(k, 3);
            let col = mix(
                if i % 2 == 0 { b } else { a },
                [1.0, 0.97, 0.92],
                0.35 + 0.3 * nth(k, 4),
            );
            let cover = match k % 3 {
                0 => 1.0 - smooth(r - 0.003, r + 0.003, dist((x, v), p)),
                1 => {
                    let (dx, dy) = ((x - p.0).abs(), (v - p.1).abs());
                    let (rx, ry) = (dx * 0.707 + dy * 0.707, (dx - dy).abs() * 0.707);
                    1.0 - smooth(r * 0.8 - 0.003, r * 0.8 + 0.003, rx.max(ry))
                }
                _ => {
                    let ty = (v - (p.1 - r)) / (2.0 * r);
                    let half = ty * r;
                    let inside = ty > 0.0 && ty < 1.0 && (x - p.0).abs() < half;
                    if inside { 1.0 } else { 0.0 }
                }
            };
            c = mix(c, col, cover * 0.85);
        }
        c
    }
}

fn abstract_hues(seed: u64) -> (Rgb, Rgb) {
    const PAIRS: [(Rgb, Rgb); 5] = [
        ([0.42, 0.25, 0.88], [0.98, 0.55, 0.45]),
        ([0.05, 0.45, 0.42], [0.95, 0.80, 0.40]),
        ([0.15, 0.20, 0.45], [0.40, 0.80, 0.90]),
        ([0.75, 0.25, 0.35], [0.98, 0.75, 0.55]),
        ([0.20, 0.30, 0.25], [0.85, 0.88, 0.70]),
    ];
    PAIRS[(hash(seed.wrapping_mul(7919) ^ 0xab) % 5) as usize]
}

/// A small seeded tint so two photos of a scene differ.
fn tint(c: Rgb, seed: u64) -> Rgb {
    let k = hash(seed ^ 0x7177);
    let t = [nth(k, 1), nth(k, 2), nth(k, 3)];
    [
        c[0] * (0.94 + 0.12 * t[0]),
        c[1] * (0.94 + 0.12 * t[1]),
        c[2] * (0.94 + 0.12 * t[2]),
    ]
}

/// Inside-ness of an ellipse test value (`ellipse` < 1 inside), anti-aliased.
fn edge(e: f32) -> f32 {
    1.0 - smooth(0.97, 1.03, e)
}

fn ellipse(p: (f32, f32), c: (f32, f32), r: (f32, f32)) -> f32 {
    let (dx, dy) = ((p.0 - c.0) / r.0, (p.1 - c.1) / r.1);
    (dx * dx + dy * dy).sqrt()
}

fn dist(a: (f32, f32), b: (f32, f32)) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

fn smooth(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn add(a: Rgb, b: Rgb) -> Rgb {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn scale(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

/// A piecewise-linear colour ramp over sorted stops.
fn ramp(t: f32, stops: &[(f32, Rgb)]) -> Rgb {
    let mut prev = stops[0];
    for &s in stops {
        if t <= s.0 {
            let span = (s.0 - prev.0).max(1e-6);
            return mix(prev.1, s.1, ((t - prev.0) / span).clamp(0.0, 1.0));
        }
        prev = s;
    }
    prev.1
}

/// splitmix64.
fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn hash2(a: u64, b: u64) -> u64 {
    hash(a.wrapping_mul(0x0010_0000_01b3).wrapping_add(hash(b)))
}

/// [0, 1).
fn unit(k: u64) -> f32 {
    (k >> 40) as f32 / (1u64 << 24) as f32
}

/// The `n`th independent [0, 1) value drawn from `k`.
fn nth(k: u64, n: u64) -> f32 {
    unit(hash(k ^ n.wrapping_mul(0x9e37_79b9)))
}

/// 2-D value noise in [0, 1].
fn noise2(x: f32, y: f32, seed: u64) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let at = |a: f32, b: f32| unit(hash2(a as i64 as u64, hash2(b as i64 as u64, seed)));
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let top = at(i, j) + (at(i + 1.0, j) - at(i, j)) * sx;
    let bottom = at(i, j + 1.0) + (at(i + 1.0, j + 1.0) - at(i, j + 1.0)) * sx;
    top + (bottom - top) * sy
}

/// Four octaves of `noise2`, in about [0, 1].
fn fbm2(x: f32, y: f32, seed: u64) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..4u64 {
        sum += amp * noise2(x * freq, y * freq, seed.wrapping_add(o * 131));
        norm += amp;
        amp *= 0.5;
        freq *= 2.1;
    }
    sum / norm
}

/// 1-D value noise in [0, 1].
fn noise(x: f32, seed: u64) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = unit(hash2(i as i64 as u64, seed));
    let b = unit(hash2((i as i64 + 1) as u64, seed));
    a + (b - a) * f * f * (3.0 - 2.0 * f)
}

/// Four octaves of `noise`, in about [0, 1].
fn fbm(x: f32, seed: u64) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 0.5, 1.0, 0.0);
    for o in 0..4u64 {
        sum += amp * noise(x * freq, seed.wrapping_add(o * 131));
        norm += amp;
        amp *= 0.5;
        freq *= 2.1;
    }
    sum / norm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_paints_the_same_photo() {
        for scene in Scene::ALL {
            let a = rgba(scene, 48, 32, 3);
            assert_eq!(a, rgba(scene, 48, 32, 3), "{scene:?}");
            assert_ne!(a, rgba(scene, 48, 32, 4), "{scene:?}");
            assert_eq!(a.len(), 48 * 32 * 4);
        }
    }
}
