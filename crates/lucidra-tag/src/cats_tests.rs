// SPDX-License-Identifier: GPL-3.0-or-later
use sha2::{Digest, Sha256};

use super::cats::*;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The bundled table is the one the research built (a changed file must be a decision).
#[test]
fn the_bundled_table_is_the_one_that_was_built() {
    let bin = include_bytes!("../../../assets/models/pe-core-categories-v1.f16.bin");
    assert_eq!(bin.len(), 81_936);
    assert_eq!(
        hex(&Sha256::digest(bin)),
        "0720cd7e8c5d8d70cc6f663e662ccfa57ac0d9935421a3153f5d3edc27e6529b"
    );
    let t = table();
    assert_eq!(t.ids.len(), 80);
    assert_eq!(t.ids[11], "cat");
}

/// AC-TAG-8a: a vector equal to the `cat` row gets `cat` first; a vector below every threshold
/// gets nothing; at most three come back, best first.
#[test]
fn ac_tag_8_a_scoring_uses_cosine_threshold_and_the_top_three() {
    let t = table();
    // the `cat` row, recovered from the table itself (an embedding equal to it)
    let ci = t.ids.iter().position(|i| i == "cat").unwrap();
    let mut e = vec![0.0; DIM];
    // a unit vector along each axis has cosine = that row's component: build the row by probing
    for (d, slot) in e.iter_mut().enumerate() {
        let mut unit = vec![0.0f32; DIM];
        unit[d] = 1.0;
        *slot = t.cosines(&unit)[ci];
    }
    let got = t.score(&e);
    assert_eq!(got.first().map(|s| s.id.as_str()), Some("cat"));
    assert!(got.len() <= TOP);
    assert!(got[0].score > 0.99, "{:?}", got[0]);
    assert!(got.windows(2).all(|w| w[0].score >= w[1].score));
    // nothing close to any row: no category
    let flat = vec![1.0f32; DIM];
    let scores = t.cosines(&flat);
    assert!(
        scores.iter().zip(&t.thresholds).all(|(s, th)| s < th),
        "a flat vector must sit under every threshold"
    );
    assert!(t.score(&flat).is_empty());
    assert!(t.score(&vec![0.0; DIM]).is_empty());
}

/// AC-TAG-9 (gating): a category over its own cosine threshold but with a softmax probability
/// under `recommended_gating.softmax_min_prob` is not emitted. The `cat` row sits over the
/// thresholds of its near neighbours, yet only `cat` carries the probability mass.
#[test]
fn ac_tag_9_softmax_gate_drops_categories_with_a_low_probability() {
    let t = table();
    let ci = t.ids.iter().position(|i| i == "cat").unwrap();
    let mut e = vec![0.0; DIM];
    for (d, slot) in e.iter_mut().enumerate() {
        let mut unit = vec![0.0f32; DIM];
        unit[d] = 1.0;
        *slot = t.cosines(&unit)[ci];
    }
    let cos = t.cosines(&e);
    let over = (0..cos.len())
        .filter(|&i| cos[i] >= t.thresholds[i])
        .count();
    assert!(
        over > 1,
        "precondition: neighbours over their threshold ({over})"
    );
    let probs = t.probs(&cos);
    assert!((probs.iter().sum::<f32>() - 1.0).abs() < 1e-4);
    let got: Vec<_> = t.score(&e).into_iter().map(|s| s.id).collect();
    for id in &got {
        let i = t.ids.iter().position(|x| x == id).unwrap();
        assert!(probs[i] >= t.min_prob, "{id} {} < {}", probs[i], t.min_prob);
    }
    assert!(got.len() < over, "the gate dropped some: {got:?} of {over}");
    assert_eq!(got.first().map(String::as_str), Some("cat"));
}

/// AC-TAG-9: a switched-off category is never emitted.
#[test]
fn ac_tag_9_a_disabled_category_is_never_emitted() {
    // (the list is a constant: this checks the rule against every id it holds, now none)
    for id in DISABLED {
        assert!(table().ids.iter().any(|i| i == id), "{id} is a category");
        assert!(disabled(id));
    }
    assert!(!disabled("cat"));
}

#[test]
fn a_damaged_table_is_refused() {
    let bin = include_bytes!("../../../assets/models/pe-core-categories-v1.f16.bin");
    let json = include_str!("../../../assets/models/pe-core-categories-v1.json");
    assert!(parse(&bin[..bin.len() - 2], json).is_none());
    assert!(parse(b"XXXXXXXX", json).is_none());
    assert!(parse(bin, "{}").is_none());
}
