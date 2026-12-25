// SPDX-License-Identifier: GPL-3.0-or-later
//! The 80 model categories (ADR 0022 §4): the bundled prompt table (`assets/models`, 89 KB,
//! compiled in) and the scoring of one image. After the category rows the table holds
//! "background" rows (abstract art, logos, illustrations…): they compete in the softmax so that
//! a picture of nothing in the list is not forced into the nearest scene, and are never an answer.
//! Every row's prompts are in the JSON. A change to the table, the floors or [`DISABLED`] is a new
//! [`crate::models::CATEGORIES_ID`] (guard in `cats_tests.rs`).
use std::sync::OnceLock;

use crate::wire::Scored;

/// The embedding size of the image tower and of every table row.
pub const DIM: usize = 512;
/// A photo gets at most this many model categories.
pub const TOP: usize = 3;
/// The category that is not a scene: a picture of a screen.
pub const SCREENSHOT: &str = "screenshot";

static BIN: &[u8] = include_bytes!("../../../assets/models/pe-core-categories-v1.f16.bin");
static JSON: &str = include_str!("../../../assets/models/pe-core-categories-v1.json");

/// Categories that failed the quality gate (precision under 0.70 on the held-out half of the
/// evaluation set, docs/perf.md "Categories quality"): never emitted, never shown, never searched.
pub const DISABLED: &[&str] = &[
    "animal",
    "beach",
    "castle",
    "city",
    "cooking",
    "couple",
    "crowd",
    "dessert",
    "family",
    "group_photo",
    "museum",
    "office",
    "party",
    "sea",
    "selfie",
    "snow",
    "sport",
    "street",
];

/// Whether category `id` is switched off.
pub fn disabled(id: &str) -> bool {
    DISABLED.contains(&id)
}

/// The table: category ids, thresholds, and the L2-normalised rows.
pub struct Table {
    pub ids: Vec<String>,
    pub thresholds: Vec<f32>,
    /// The least softmax probability each category needs.
    pub min_probs: Vec<f32>,
    pub temperature: f32,
    /// One row per category, then the background rows.
    rows: Vec<f32>,
}

/// The bundled table (parsed once).
pub fn table() -> &'static Table {
    static T: OnceLock<Table> = OnceLock::new();
    T.get_or_init(|| parse(BIN, JSON).expect("the bundled category table is valid"))
}

fn f16(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 => sign * f32::INFINITY,
        e => sign * (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    }
}

/// Reads a table from its two files (`None`: not the format).
pub fn parse(bin: &[u8], json: &str) -> Option<Table> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let cats = v.get("categories")?.as_array()?;
    if bin.get(..8)? != b"NYRACAT1" {
        return None;
    }
    let count = u32::from_le_bytes(bin.get(8..12)?.try_into().ok()?) as usize;
    let dim = u32::from_le_bytes(bin.get(12..16)?.try_into().ok()?) as usize;
    let background = v.get("background")?.as_array()?.len();
    let all = cats.len() + background;
    if count != all || dim != DIM || bin.len() != 16 + all * dim * 2 {
        return None;
    }
    let mut ids = Vec::with_capacity(count);
    let mut thresholds = Vec::with_capacity(count);
    let mut min_probs = Vec::with_capacity(count);
    for c in cats {
        min_probs.push(c.get("min_prob")?.as_f64()? as f32);
        ids.push(c.get("id")?.as_str()?.to_string());
        thresholds.push(c.get("threshold")?.as_f64()? as f32);
    }
    let temperature = v
        .get("recommended_gating")?
        .get("softmax_temperature")?
        .as_f64()? as f32;
    let rows = bin[16..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f16(u16::from_le_bytes(*b)))
        .collect();
    Some(Table {
        ids,
        thresholds,
        min_probs,
        temperature,
        rows,
    })
}

impl Table {
    fn row(&self, i: usize) -> &[f32] {
        &self.rows[i * DIM..(i + 1) * DIM]
    }

    /// The cosine of `embedding` with every row, background rows last (the embedding is
    /// normalised here).
    pub fn cosines(&self, embedding: &[f32]) -> Vec<f32> {
        let norm = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
        let inv = if norm > 0.0 { 1.0 / norm } else { 0.0 };
        (0..self.rows.len() / DIM)
            .map(|i| {
                self.row(i)
                    .iter()
                    .zip(embedding)
                    .map(|(r, e)| r * e)
                    .sum::<f32>()
                    * inv
            })
            .collect()
    }

    /// `softmax(temperature * cosine)` over every row.
    pub fn probs(&self, cosines: &[f32]) -> Vec<f32> {
        let max = cosines.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let e: Vec<f32> = cosines
            .iter()
            .map(|c| (self.temperature * (c - max)).exp())
            .collect();
        let sum: f32 = e.iter().sum();
        e.into_iter().map(|x| x / sum).collect()
    }

    /// The categories of an image: those at or over their own cosine threshold and probability
    /// floor, best first, at most [`TOP`]; a switched-off category never. A picture whose best
    /// row is a background one gets none; one that looks most like a screenshot gets only that
    /// (what is on a screen is not a scene).
    pub fn score(&self, embedding: &[f32]) -> Vec<Scored> {
        let cos = self.cosines(embedding);
        let probs = self.probs(&cos);
        let top = (0..cos.len()).max_by(|&a, &b| cos[a].total_cmp(&cos[b]));
        if top.is_some_and(|i| i >= self.ids.len()) {
            return Vec::new();
        }
        let screen = top.is_some_and(|i| self.ids[i] == SCREENSHOT);
        let mut kept: Vec<Scored> = (self.ids.iter().enumerate())
            .filter(|&(i, id)| {
                cos[i] >= self.thresholds[i]
                    && probs[i] >= self.min_probs[i]
                    && !disabled(id)
                    && (!screen || id == SCREENSHOT)
            })
            .map(|(i, id)| Scored {
                id: id.clone(),
                score: cos[i],
            })
            .collect();
        kept.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
        kept.truncate(TOP);
        kept
    }
}
