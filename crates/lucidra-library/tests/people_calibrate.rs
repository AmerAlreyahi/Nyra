// SPDX-License-Identifier: GPL-3.0-or-later
//! Calibration of the grouping's two starting values on embeddings of Labeled Faces in the Wild
//! made offline (the file is never committed; LFW is for research use): the seed size (the
//! smallest face that may start a person) and the match margin between named people.
//! Run: `LFW_EMB=<file> cargo test --release -p lucidra-library --test people_calibrate -- --ignored --nocapture`.
//! File: records of `i32 label, i32 picture, i32 side, f32 px, f32 score, 128 x f32` (little endian).
use std::collections::{HashMap, HashSet};

use lucidra_library::people::embed::{DIM, encode_f16_le};
use lucidra_library::people::{
    AssignedF16, Config, Extras, FaceId, PersonId, PersonRef, Unassigned, assign_with,
};

struct Rec {
    label: i32,
    pic: i32,
    #[allow(dead_code)] // (read for completeness: which size of the picture this record is)
    side: i32,
    px: f32,
    score: f32,
    emb: [f32; DIM],
}

fn load(path: &str) -> Vec<Rec> {
    let b = std::fs::read(path).expect("LFW_EMB file");
    let rec = 20 + DIM * 4;
    b.chunks_exact(rec)
        .map(|c| {
            let f = |o: usize| f32::from_le_bytes(c[o..o + 4].try_into().unwrap());
            let mut emb = [0f32; DIM];
            for (i, e) in emb.iter_mut().enumerate() {
                *e = f(20 + i * 4);
            }
            Rec {
                label: i32::from_le_bytes(c[0..4].try_into().unwrap()),
                pic: i32::from_le_bytes(c[4..8].try_into().unwrap()),
                side: i32::from_le_bytes(c[8..12].try_into().unwrap()),
                px: f(12),
                score: f(16),
                emb,
            }
        })
        .collect()
}

/// A deterministic pick of one size per picture (a library holds each photo once): the picture
/// number decides which of its sizes (250, 120, 80, 60 px) is the one kept.
fn one_size_each(all: &[Rec]) -> Vec<&Rec> {
    let mut by_pic: std::collections::BTreeMap<i32, Vec<&Rec>> = Default::default();
    for r in all {
        by_pic.entry(r.pic).or_default().push(r);
    }
    by_pic
        .into_values()
        .filter_map(|v| v.get(v[0].pic as usize % 4).or_else(|| v.first()).copied())
        .collect()
}

fn pairs_prf(truth: &[i32], got: &[Option<usize>]) -> (f64, f64, usize) {
    // pairwise precision and recall over faces that were assigned
    let idx: Vec<usize> = (0..truth.len()).filter(|&i| got[i].is_some()).collect();
    let (mut tp, mut fp, mut fnn) = (0u64, 0u64, 0u64);
    for (a, &i) in idx.iter().enumerate() {
        for &j in &idx[a + 1..] {
            let (same, grouped) = (truth[i] == truth[j], got[i] == got[j]);
            match (same, grouped) {
                (true, true) => tp += 1,
                (false, true) => fp += 1,
                (true, false) => fnn += 1,
                _ => {}
            }
        }
    }
    let p = tp as f64 / (tp + fp).max(1) as f64;
    let r = tp as f64 / (tp + fnn).max(1) as f64;
    (p, r, idx.len())
}

fn enc(e: &[f32; DIM]) -> [u16; DIM] {
    let b = encode_f16_le(e);
    let mut w = [0u16; DIM];
    for (i, c) in b.chunks_exact(2).enumerate() {
        w[i] = u16::from_le_bytes([c[0], c[1]]);
    }
    w
}

#[test]
#[ignore = "needs LFW_EMB"]
fn ac_people_3_d_calibrate_seed_size_and_margin() {
    let all = load(&std::env::var("LFW_EMB").expect("LFW_EMB"));
    let faces = one_size_each(&all);
    println!(
        "faces: {} of {} records, {} identities",
        faces.len(),
        all.len(),
        faces.iter().map(|r| r.label).collect::<HashSet<_>>().len()
    );
    let px: Vec<f32> = {
        let mut v: Vec<f32> = faces.iter().map(|r| r.px).collect();
        v.sort_by(f32::total_cmp);
        v
    };
    println!(
        "face px: p10 {:.0} p50 {:.0} p90 {:.0}",
        px[px.len() / 10],
        px[px.len() / 2],
        px[px.len() * 9 / 10]
    );
    // A. seed size: all faces unassigned, the plain rule
    println!("\nA. SEED_PX (nothing named)  precision  recall  faces grouped  people");
    for seed in [0, 24, 32, 48, 64, 80, 96, 128] {
        let un: Vec<Unassigned> = faces
            .iter()
            .enumerate()
            .filter(|(_, r)| r.px >= 24.0)
            .map(|(i, r)| Unassigned {
                id: FaceId(i as i64 + 1),
                px: r.px as i32,
                score: r.score,
                embedding: r.emb,
            })
            .collect();
        let truth: Vec<i32> = un
            .iter()
            .map(|u| faces[u.id.0 as usize - 1].label)
            .collect();
        let cfg = Config {
            seed_px: seed,
            ..Config::default()
        };
        let out = assign_with(&[], &un, &[], &cfg, &Extras::default());
        let mut got = vec![None; un.len()];
        let pos: HashMap<i64, usize> = un.iter().enumerate().map(|(i, u)| (u.id.0, i)).collect();
        let mut new = HashSet::new();
        for (f, p) in out {
            if let PersonRef::New(n) = p {
                got[pos[&f.0]] = Some(n as usize);
                new.insert(n);
            }
        }
        let (p, r, n) = pairs_prf(&truth, &got);
        println!(
            "  {seed:>3} px                  {p:.4}     {r:.4}   {n:>6}        {}",
            new.len()
        );
    }
    // B. margin between named people
    let mut by: HashMap<i32, Vec<usize>> = HashMap::new();
    for (i, r) in faces.iter().enumerate() {
        by.entry(r.label).or_default().push(i);
    }
    let named_ids: Vec<i32> = {
        let mut v: Vec<i32> = by
            .iter()
            .filter(|(_, v)| v.len() >= 12)
            .map(|(k, _)| *k)
            .collect();
        v.sort();
        v
    };
    let named_idx: HashMap<i32, i64> = named_ids
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, i as i64 + 1))
        .collect();
    let mut assigned = Vec::new();
    let mut rest = Vec::new();
    for (k, v) in &by {
        for (n, &i) in v.iter().enumerate() {
            match named_idx.get(k) {
                Some(&p) if n < 4 => assigned.push(AssignedF16 {
                    id: FaceId(i as i64 + 1),
                    person_id: PersonId(p),
                    embedding: enc(&faces[i].emb),
                }),
                _ => rest.push(i),
            }
        }
    }
    rest.sort_unstable();
    println!(
        "\nB. margin: {} named people, {} faces named, {} to place",
        named_ids.len(),
        assigned.len(),
        rest.len()
    );
    println!("  margin  placed right  placed wrong  left unassigned  wrong share of placed");
    let named: HashSet<PersonId> = named_idx.values().map(|&p| PersonId(p)).collect();
    for margin in [0.0f32, 0.01, 0.02, 0.03, 0.05, 0.08, 0.12] {
        let un: Vec<Unassigned> = rest
            .iter()
            .filter(|&&i| faces[i].px >= 24.0)
            .map(|&i| Unassigned {
                id: FaceId(i as i64 + 1),
                px: faces[i].px as i32,
                score: faces[i].score,
                embedding: faces[i].emb,
            })
            .collect();
        let ex = Extras {
            named: named.clone(),
            margin,
            no_seed: HashSet::new(),
        };
        let cfg = Config {
            min_faces: 1,
            ..Config::default()
        };
        let out = assign_with(&assigned, &un, &[], &cfg, &ex);
        let (mut right, mut wrong) = (0, 0);
        for (f, p) in &out {
            let truth = faces[f.0 as usize - 1].label;
            if let PersonRef::Existing(PersonId(pid)) = p {
                if named_idx.get(&truth) == Some(pid) {
                    right += 1
                } else {
                    wrong += 1
                }
            }
        }
        let placed = right + wrong;
        println!(
            "  {margin:.2}    {right:>8}      {wrong:>8}      {:>8}          {:.4}",
            un.len() - out.len(),
            wrong as f64 / placed.max(1) as f64
        );
    }
}
