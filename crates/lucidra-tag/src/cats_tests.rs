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
    assert_eq!(bin.len(), 16 + (80 + 7) * DIM * 2);
    assert_eq!(
        hex(&Sha256::digest(bin)),
        "1b987e824af983922f8154a4098474ef3dec94f8fd6597e9d7782e5a115c835f"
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
/// under its `min_prob` is not emitted. The `cat` row sits over the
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
    let over = (0..t.ids.len())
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
        let floor = t.min_probs[i];
        assert!(probs[i] >= floor, "{id} {} < {floor}", probs[i]);
    }
    assert!(got.len() < over, "the gate dropped some: {got:?} of {over}");
    assert_eq!(got.first().map(String::as_str), Some("cat"));
}

/// AC-TAG-9: a switched-off category is never emitted.
#[test]
fn ac_tag_9_a_disabled_category_is_never_emitted() {
    // (the list is a constant: this checks the rule against every id it holds)
    for id in DISABLED {
        assert!(table().ids.iter().any(|i| i == id), "{id} is a category");
        assert!(disabled(id));
    }
    assert!(!disabled("cat"));
}

/// Row `i` of the table (categories, then background), read back through the cosines.
fn row(i: usize) -> Vec<f32> {
    (0..DIM)
        .map(|d| {
            let mut unit = vec![0.0f32; DIM];
            unit[d] = 1.0;
            table().cosines(&unit)[i]
        })
        .collect()
}

/// AC-TAG-9: a picture that looks most like a background row gets no category, and no
/// background row is ever an answer or a category id.
#[test]
fn ac_tag_9_background_rows_are_never_an_answer() {
    let t = table();
    let json: serde_json::Value = serde_json::from_str(include_str!(
        "../../../assets/models/pe-core-categories-v1.json"
    ))
    .unwrap();
    let background = json["background"].as_array().unwrap();
    assert!(!background.is_empty());
    for (k, b) in background.iter().enumerate() {
        let id = b["id"].as_str().unwrap();
        assert!(!t.ids.iter().any(|x| x == id), "{id} is not a category");
        assert!(t.score(&row(t.ids.len() + k)).is_empty(), "{id}");
    }
}

/// AC-TAG-9: a picture that looks most like a screenshot gets no scene category, even one that
/// passes its own floors.
#[test]
fn ac_tag_9_a_screenshot_gets_no_scene_category() {
    let t = table();
    let at = |id: &str| t.ids.iter().position(|x| x == id).unwrap();
    let screen = row(at(SCREENSHOT));
    let mixed = (0..t.ids.len())
        .filter(|&i| t.ids[i] != SCREENSHOT && !disabled(&t.ids[i]))
        .find_map(|i| {
            let e: Vec<f32> = screen
                .iter()
                .zip(row(i))
                .map(|(s, o)| s + 0.95 * o)
                .collect();
            let cos = t.cosines(&e);
            let p = t.probs(&cos);
            let top = (0..cos.len()).max_by(|&a, &b| cos[a].total_cmp(&cos[b]));
            let passes = cos[i] >= t.thresholds[i] && p[i] >= t.min_probs[i];
            (top == Some(at(SCREENSHOT)) && passes).then_some(e)
        })
        .expect("precondition: a scene that would pass under a screenshot");
    let got: Vec<_> = t.score(&mixed).into_iter().map(|s| s.id).collect();
    assert!(got.iter().all(|id| id == SCREENSHOT), "{got:?}");
}

/// The table, its floors, the switched-off list and the stored id move together: a change here
/// without a new `cats.N` would leave libraries sorted the old way.
#[test]
fn ac_tag_6_e_the_table_and_its_id_move_together() {
    let mut h = Sha256::new();
    h.update(include_bytes!(
        "../../../assets/models/pe-core-categories-v1.f16.bin"
    ));
    let json = include_str!("../../../assets/models/pe-core-categories-v1.json");
    h.update(json.replace('\r', ""));
    h.update(DISABLED.join(","));
    assert_eq!(
        (crate::models::CATEGORIES_ID, hex(&h.finalize()).as_str()),
        (
            "pe-core-t16-384.1/cats.2",
            "9d2678778223d845213fddf19d4ab07636ae2b025b7614962d04b38502e03eeb"
        )
    );
}

#[test]
fn a_damaged_table_is_refused() {
    let bin = include_bytes!("../../../assets/models/pe-core-categories-v1.f16.bin");
    let json = include_str!("../../../assets/models/pe-core-categories-v1.json");
    assert!(parse(&bin[..bin.len() - 2], json).is_none());
    assert!(parse(b"XXXXXXXX", json).is_none());
    assert!(parse(bin, "{}").is_none());
}
