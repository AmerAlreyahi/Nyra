// SPDX-License-Identifier: GPL-3.0-or-later
//! YuNet 2023mar, static 320 x 320 (BGR 0-255, zero-padded bottom/right), decoded as OpenCV's
//! `face_detect.cpp` does: `score = sqrt(cls * obj)`, NMS, top 5000.
use std::path::Path;
use std::sync::Arc;

use lucidra_media::image::Rgba;
use tract_onnx::prelude::*;

use crate::models::{self, YUNET};

const SIDE: usize = 320;
const SCORE_MIN: f32 = 0.7;
const NMS_IOU: f32 = 0.3;
const TOP_K: usize = 5000;

/// One detection in thumbnail pixels, with the 5 landmarks.
#[derive(Debug, Clone)]
pub struct Detection {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kps: [[f32; 2]; 5],
    pub score: f32,
}

pub struct Yunet {
    plan: Arc<TypedSimplePlan>,
    names: Vec<String>,
}

impl Yunet {
    pub fn load(models: &Path) -> Result<Yunet, String> {
        let file = models::path(models, &YUNET);
        match std::fs::metadata(&file) {
            Ok(m) if m.len() == YUNET.bytes => {}
            Ok(m) => return Err(format!("model is {} bytes, not {}", m.len(), YUNET.bytes)),
            Err(e) => return Err(format!("model missing: {e}")),
        }
        let load = || -> TractResult<Yunet> {
            let mut model = tract_onnx::onnx()
                .model_for_path(&file)?
                .with_input_fact(0, f32::fact([1usize, 3, SIDE, SIDE]).into())?;
            model.analyse(false)?;
            let names = model
                .outputs
                .iter()
                .enumerate()
                .map(|(i, &o)| {
                    model
                        .outlet_label(o)
                        .map_or_else(|| format!("out_{i}"), str::to_owned)
                })
                .collect();
            Ok(Yunet {
                plan: model.into_optimized()?.into_runnable()?,
                names,
            })
        };
        std::panic::catch_unwind(load)
            .map_err(|_| "model did not load".to_string())?
            .map_err(|e| format!("model did not load: {e}"))
    }

    pub fn detect(&self, rgba: &Rgba) -> Result<Vec<Detection>, String> {
        let plane = SIDE * SIDE;
        let mut data = vec![0.0f32; 3 * plane];
        let (w, h) = (
            (rgba.width as usize).min(SIDE),
            (rgba.height as usize).min(SIDE),
        );
        for y in 0..h {
            for x in 0..w {
                let p = &rgba.pixels[(y * rgba.width as usize + x) * 4..][..3];
                let i = y * SIDE + x;
                data[i] = f32::from(p[2]);
                data[plane + i] = f32::from(p[1]);
                data[2 * plane + i] = f32::from(p[0]);
            }
        }
        let t = Tensor::from_shape(&[1, 3, SIDE, SIDE], &data).map_err(|e| e.to_string())?;
        let out = self.plan.run(tvec!(t.into())).map_err(|e| e.to_string())?;
        let get = |name: String| -> Result<Vec<f32>, String> {
            let i = self
                .names
                .iter()
                .position(|n| *n == name)
                .ok_or_else(|| format!("no output {name}"))?;
            out[i]
                .to_plain_array_view::<f32>()
                .map(|v| v.iter().copied().collect())
                .map_err(|e| e.to_string())
        };
        let mut dets = Vec::new();
        for stride in [8usize, 16, 32] {
            let (cls, obj) = (get(format!("cls_{stride}"))?, get(format!("obj_{stride}"))?);
            let (bbox, kps) = (
                get(format!("bbox_{stride}"))?,
                get(format!("kps_{stride}"))?,
            );
            let n = SIDE / stride;
            let s = stride as f32;
            if cls.len() < n * n
                || obj.len() < n * n
                || bbox.len() < n * n * 4
                || kps.len() < n * n * 10
            {
                return Err("unexpected detector output".into());
            }
            for r in 0..n {
                for c in 0..n {
                    let i = r * n + c;
                    let score = (cls[i].clamp(0.0, 1.0) * obj[i].clamp(0.0, 1.0)).sqrt();
                    if score < SCORE_MIN {
                        continue;
                    }
                    let cx = (c as f32 + bbox[i * 4]) * s;
                    let cy = (r as f32 + bbox[i * 4 + 1]) * s;
                    let (bw, bh) = (bbox[i * 4 + 2].exp() * s, bbox[i * 4 + 3].exp() * s);
                    let mut pts = [[0.0f32; 2]; 5];
                    for (k, pt) in pts.iter_mut().enumerate() {
                        *pt = [
                            (kps[i * 10 + 2 * k] + c as f32) * s,
                            (kps[i * 10 + 2 * k + 1] + r as f32) * s,
                        ];
                    }
                    dets.push(Detection {
                        x: cx - bw / 2.0,
                        y: cy - bh / 2.0,
                        w: bw,
                        h: bh,
                        kps: pts,
                        score,
                    });
                }
            }
        }
        Ok(nms(dets))
    }
}

/// Greedy non-maximum suppression, best score first.
pub fn nms(mut dets: Vec<Detection>) -> Vec<Detection> {
    dets.sort_by(|a, b| b.score.total_cmp(&a.score));
    dets.truncate(TOP_K);
    let mut kept: Vec<Detection> = Vec::new();
    for d in dets {
        if kept.iter().all(|k| iou(&d, k) <= NMS_IOU) {
            kept.push(d);
        }
    }
    kept
}

fn iou(a: &Detection, b: &Detection) -> f32 {
    let w = ((a.x + a.w).min(b.x + b.w) - a.x.max(b.x)).max(0.0);
    let h = ((a.y + a.h).min(b.y + b.h) - a.y.max(b.y)).max(0.0);
    let inter = w * h;
    let union = a.w.max(0.0) * a.h.max(0.0) + b.w.max(0.0) * b.h.max(0.0) - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}
