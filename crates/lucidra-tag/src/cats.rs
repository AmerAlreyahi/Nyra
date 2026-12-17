// SPDX-License-Identifier: GPL-3.0-or-later
//! The 80 model categories (ADR 0022 §4): the bundled prompt table (`assets/models`, built by
//! `scripts/models/category_prompts.py`, 82 KB, compiled in) and the scoring of one image.
use std::sync::OnceLock;

use crate::wire::Scored;

/// The embedding size of the image tower and of every table row.
pub const DIM: usize = 512;
/// A photo gets at most this many model categories.
pub const TOP: usize = 3;

static BIN: &[u8] = include_bytes!("../../../assets/models/pe-core-categories-v1.f16.bin");
static JSON: &str = include_str!("../../../assets/models/pe-core-categories-v1.json");

/// Categories that failed the quality gate (AC-TAG-9: precision under 0.70 with at least 10
/// samples on the evaluation set): never emitted, never shown, never searched. Empty means every
/// category passed; a new entry is a `cats.2` decision recorded in docs/perf.md "Categories
/// quality".
pub const DISABLED: &[&str] = &[];

/// Whether category `id` is switched off.
pub fn disabled(id: &str) -> bool {
    DISABLED.contains(&id)
}

/// The table: category ids, thresholds, and the L2-normalised rows.
pub struct Table {
    pub ids: Vec<String>,
    pub thresholds: Vec<f32>,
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
    if count != cats.len() || dim != DIM || bin.len() != 16 + count * dim * 2 {
        return None;
    }
    let mut ids = Vec::with_capacity(count);
    let mut thresholds = Vec::with_capacity(count);
    for c in cats {
        ids.push(c.get("id")?.as_str()?.to_string());
        thresholds.push(c.get("threshold")?.as_f64()? as f32);
    }
    let rows = bin[16..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f16(u16::from_le_bytes(*b)))
        .collect();
    Some(Table {
        ids,
        thresholds,
        rows,
    })
}

impl Table {
    fn row(&self, i: usize) -> &[f32] {
        &self.rows[i * DIM..(i + 1) * DIM]
    }

    /// The cosine of `embedding` with every row (the embedding is normalised here).
    pub fn cosines(&self, embedding: &[f32]) -> Vec<f32> {
        let norm = embedding.iter().map(|x| x * x).sum::<f32>().sqrt();
        let inv = if norm > 0.0 { 1.0 / norm } else { 0.0 };
        (0..self.ids.len())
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

    /// The categories of an image: those at or over their own threshold, best first, at most
    /// [`TOP`]; a switched-off category never.
    pub fn score(&self, embedding: &[f32]) -> Vec<Scored> {
        let mut kept: Vec<Scored> = self
            .cosines(embedding)
            .into_iter()
            .enumerate()
            .filter(|&(i, s)| s >= self.thresholds[i] && !disabled(&self.ids[i]))
            .map(|(i, score)| Scored {
                id: self.ids[i].clone(),
                score,
            })
            .collect();
        kept.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
        kept.truncate(TOP);
        kept
    }
}
