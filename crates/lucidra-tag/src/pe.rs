// SPDX-License-Identifier: GPL-3.0-or-later
//! PE-Core-T16-384's image tower in tract (ADR 0022 §4; spike `spikes/tagging/tract-pe-core`):
//! a thumbnail in, a 512-D embedding out. One thread; the model loads on the first image.
use std::path::Path;

use image::imageops::{self, FilterType};
use lucidra_media::image::Rgba;
use tract_onnx::prelude::*;

use crate::models::{self, CATEGORIES};

/// The model's input side.
pub const SIDE: u32 = 384;

type Plan = std::sync::Arc<TypedSimplePlan>;

/// The loaded model.
pub struct Pe {
    plan: Plan,
}

impl Pe {
    /// Loads `<models>/pe-core-t16-384-v1.onnx`. The size is checked first (the hash was checked
    /// when it was downloaded); a file tract cannot parse is an error, never a panic.
    pub fn load(models: &Path) -> Result<Pe, String> {
        let file = models::path(models, &CATEGORIES);
        match std::fs::metadata(&file) {
            Ok(m) if m.len() == CATEGORIES.bytes => {}
            Ok(m) => {
                return Err(format!(
                    "model is {} bytes, not {}",
                    m.len(),
                    CATEGORIES.bytes
                ));
            }
            Err(e) => return Err(format!("model missing: {e}")),
        }
        let load = || -> TractResult<Plan> {
            let mut typed = tract_onnx::onnx().model_for_path(&file)?.with_input_fact(
                0,
                f32::fact([1usize, 3, SIDE as usize, SIDE as usize]).into(),
            )?;
            typed.analyse(false)?;
            typed.into_optimized()?.into_runnable()
        };
        // (tract returns errors for a damaged graph; a panic inside it is caught too)
        std::panic::catch_unwind(load)
            .map_err(|_| "model did not load".to_string())?
            .map(|plan| Pe { plan })
            .map_err(|e| format!("model did not load: {e}"))
    }

    /// The embedding of a picture: short side to 384 (bicubic), centre crop, `(x − 0.5) / 0.5`.
    pub fn embed(&self, rgba: &Rgba) -> Result<Vec<f32>, String> {
        self.embed_raw(&preprocess(rgba)?)
    }

    /// The embedding of an already prepared input (`3 × 384 × 384` floats, CHW).
    pub fn embed_raw(&self, input: &[f32]) -> Result<Vec<f32>, String> {
        let tensor = Tensor::from_shape(&[1, 3, SIDE as usize, SIDE as usize], input)
            .map_err(|e| e.to_string())?;
        let out = self
            .plan
            .run(tvec!(tensor.into()))
            .map_err(|e| e.to_string())?;
        let view = out[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| e.to_string())?;
        Ok(view.iter().copied().collect())
    }
}

/// CHW floats for the model.
pub fn preprocess(rgba: &Rgba) -> Result<Vec<f32>, String> {
    let (w, h) = (rgba.width, rgba.height);
    if w == 0 || h == 0 || rgba.pixels.len() < (w * h * 4) as usize {
        return Err("empty picture".into());
    }
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for p in rgba.pixels.as_chunks::<4>().0.iter().take((w * h) as usize) {
        rgb.extend_from_slice(&p[..3]);
    }
    let img = image::RgbImage::from_raw(w, h, rgb).ok_or("bad picture")?;
    let short = w.min(h);
    let (nw, nh) = (
        ((u64::from(w) * u64::from(SIDE)).div_ceil(u64::from(short))) as u32,
        ((u64::from(h) * u64::from(SIDE)).div_ceil(u64::from(short))) as u32,
    );
    let img = imageops::resize(&img, nw.max(SIDE), nh.max(SIDE), FilterType::CatmullRom);
    let (x0, y0) = ((img.width() - SIDE) / 2, (img.height() - SIDE) / 2);
    let plane = (SIDE * SIDE) as usize;
    let mut out = vec![0.0f32; 3 * plane];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let p = img.get_pixel(x0 + x, y0 + y);
            let i = (y * SIDE + x) as usize;
            for c in 0..3 {
                out[c * plane + i] = (f32::from(p[c]) / 255.0 - 0.5) / 0.5;
            }
        }
    }
    Ok(out)
}
