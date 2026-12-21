// SPDX-License-Identifier: GPL-3.0-or-later
//! SFace 2021dec fp32 (the graph normalises its RGB 0-255 input): a 112 x 112 crop in, a
//! 128-D L2-normalised embedding out.
use std::path::Path;
use std::sync::Arc;

use tract_onnx::prelude::*;

use crate::models::{self, SFACE};

pub struct Sface {
    plan: Arc<TypedSimplePlan>,
}

impl Sface {
    pub fn load(models: &Path) -> Result<Sface, String> {
        let file = models::path(models, &SFACE);
        match std::fs::metadata(&file) {
            Ok(m) if m.len() == SFACE.bytes => {}
            Ok(m) => return Err(format!("model is {} bytes, not {}", m.len(), SFACE.bytes)),
            Err(e) => return Err(format!("model missing: {e}")),
        }
        let load = || -> TractResult<Arc<TypedSimplePlan>> {
            let mut model = tract_onnx::onnx()
                .model_for_path(&file)?
                .with_input_fact(0, f32::fact([1usize, 3, 112, 112]).into())?;
            model.analyse(false)?;
            model.into_optimized()?.into_runnable()
        };
        std::panic::catch_unwind(load)
            .map_err(|_| "model did not load".to_string())?
            .map(|plan| Sface { plan })
            .map_err(|e| format!("model did not load: {e}"))
    }

    pub fn embed(&self, crop: &[f32]) -> Result<Vec<f32>, String> {
        let t = Tensor::from_shape(&[1, 3, 112, 112], crop).map_err(|e| e.to_string())?;
        let out = self.plan.run(tvec!(t.into())).map_err(|e| e.to_string())?;
        let mut v: Vec<f32> = out[0]
            .to_plain_array_view::<f32>()
            .map_err(|e| e.to_string())?
            .iter()
            .copied()
            .collect();
        let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if v.len() != crate::wire::FACE_DIM || n <= 0.0 {
            return Err("unexpected embedding".into());
        }
        v.iter_mut().for_each(|x| *x /= n);
        Ok(v)
    }
}
