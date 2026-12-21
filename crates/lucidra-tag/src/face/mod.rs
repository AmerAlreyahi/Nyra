// SPDX-License-Identifier: GPL-3.0-or-later
//! Faces in the helper (ADR 0022 §4, docs/specs/people.md "The pipeline"): YuNet finds them in the
//! cached 320 thumbnail, a 5-point similarity aligns each to SFace's 112 x 112 template, SFace
//! embeds it. One thread; the models load on the first picture with faces wanted.
mod align;
mod sface;
mod yunet;

use std::path::Path;

use lucidra_media::image::Rgba;

use crate::wire::Face;

pub use align::similarity;

/// A face whose short side in the thumbnail is under this many pixels is dropped, never stored
/// (owner rule; `lucidra_library::people::MIN_FACE_PX` is the same number, guarded by a test).
pub const MIN_FACE_PX: u32 = 24;

/// Both models.
pub struct Faces {
    yunet: yunet::Yunet,
    sface: sface::Sface,
}

impl Faces {
    /// Loads the faces pack from `models` (sizes checked; a damaged file is an error).
    pub fn load(models: &Path) -> Result<Faces, String> {
        Ok(Faces {
            yunet: yunet::Yunet::load(models)?,
            sface: sface::Sface::load(models)?,
        })
    }

    /// The faces of an upright thumbnail, in the detector's order (best first).
    ///
    /// Detection reads the 320 thumbnail; `big` (a larger cached rendition of the same picture)
    /// is where each face is aligned and embedded from, and its `px` is the face's real size
    /// there (study 2026-12-22: a person is only started by a face big enough to be sure of).
    pub fn find(&self, rgba: &Rgba, big: Option<&Rgba>) -> Result<Vec<Face>, String> {
        let (w, h) = (rgba.width as f32, rgba.height as f32);
        let src = big.filter(|b| b.width > 0 && b.height > 0).unwrap_or(rgba);
        let (kx, ky) = (src.width as f32 / w, src.height as f32 / h);
        let mut out = Vec::new();
        for d in self.yunet.detect(rgba)? {
            let px = d.w.min(d.h).floor().max(0.0) as u32;
            if px < MIN_FACE_PX {
                continue;
            }
            let mut kps = d.kps;
            for k in &mut kps {
                *k = [k[0] * kx, k[1] * ky];
            }
            let crop = align::crop_112(src, &kps);
            let real = (d.w * kx).min(d.h * ky).floor().max(0.0) as u32;
            out.push(Face {
                x: (d.x / w).clamp(0.0, 1.0),
                y: (d.y / h).clamp(0.0, 1.0),
                w: (d.w / w).clamp(0.0, 1.0),
                h: (d.h / h).clamp(0.0, 1.0),
                px: real,
                score: d.score,
                embedding: self.sface.embed(&crop)?,
            });
        }
        Ok(out)
    }
}

/// A made-up answer from the picture's first pixels (the test hooks' fake model): the same
/// picture gives the same faces; a flat picture none.
#[cfg(feature = "testing")]
pub fn fake(pixels: &[u8]) -> Vec<Face> {
    let n = pixels
        .iter()
        .take(256)
        .map(|&b| usize::from(b))
        .sum::<usize>();
    if n % 4 == 0 {
        return Vec::new();
    }
    let mut e = vec![0.0f32; crate::wire::FACE_DIM];
    e[n % crate::wire::FACE_DIM] = 1.0;
    vec![Face {
        x: 0.25,
        y: 0.25,
        w: 0.5,
        h: 0.5,
        px: 100,
        score: 0.9,
        embedding: e,
    }]
}
