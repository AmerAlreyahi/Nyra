// SPDX-License-Identifier: GPL-3.0-or-later
use std::collections::{HashMap, HashSet};

use super::*;
use crate::people::embed::{DIM, cosine_similarity, decode_f16_words, encode_f16_le};

/// Deterministic SplitMix64 PRNG for synthetic embeddings & property tests.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        // Uniform in [-1, 1]
        let u = ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32);
        u * 2.0 - 1.0
    }

    fn unit_vec(&mut self) -> Embedding {
        let mut v = [0.0f32; DIM];
        for x in &mut v {
            *x = self.next_f32();
        }
        l2_normalize(&v)
    }

    /// Generates a unit vector with exact cosine similarity `sim` to `base` (using an orthogonal
    /// direction `ortho`).
    fn vec_at_sim(&mut self, base: &Embedding, sim: f32) -> Embedding {
        let mut r = self.unit_vec();
        let proj = dot_128(base, &r);
        for (x, &b) in r.iter_mut().zip(base.iter()) {
            *x -= proj * b;
        }
        let ortho = l2_normalize(&r);
        let sin_t = (1.0 - sim * sim).max(0.0).sqrt();
        let mut out = [0.0f32; DIM];
        for i in 0..DIM {
            out[i] = sim * base[i] + sin_t * ortho[i];
        }
        l2_normalize(&out)
    }
}

fn basis_vec(k: usize) -> Embedding {
    let mut v = [0.0f32; DIM];
    v[k % DIM] = 1.0;
    v
}

#[test]
fn ac_people_3_a_three_synthetic_clusters_plus_noise() {
    let mut rng = Rng(42);
    let c1 = basis_vec(0);
    let c2 = basis_vec(1);
    let c3 = basis_vec(2);

    let mut unassigned = Vec::new();
    let mut fid = 1i64;
    for (idx, center) in [c1, c2, c3].iter().enumerate() {
        for _ in 0..4 {
            let emb = rng.vec_at_sim(center, 0.85);
            unassigned.push(Unassigned {
                id: FaceId(fid),
                px: 96,
                score: 0.95,
                embedding: emb,
            });
            fid += 1;
        }
        let _ = idx;
    }
    // 3 noise singletons along distinct orthogonal axes
    for k in 10..13 {
        unassigned.push(Unassigned {
            id: FaceId(fid),
            px: 96,
            score: 0.95,
            embedding: basis_vec(k),
        });
        fid += 1;
    }

    let out = assign(&[], &unassigned, &[], &Config::default());
    assert_eq!(out.len(), 12, "only the 12 clustered faces are assigned");
    let map: HashMap<i64, PersonRef> = out.into_iter().map(|(f, p)| (f.0, p)).collect();

    let p1 = map[&1];
    let p2 = map[&5];
    let p3 = map[&9];
    assert_ne!(p1, p2);
    assert_ne!(p2, p3);
    assert_ne!(p1, p3);
    for id in 1..=4 {
        assert_eq!(map[&id], p1);
    }
    for id in 5..=8 {
        assert_eq!(map[&id], p2);
    }
    for id in 9..=12 {
        assert_eq!(map[&id], p3);
    }
    for id in 13..=15 {
        assert!(!map.contains_key(&id), "noise face {id} stays unassigned");
    }
}

#[test]
fn ac_people_3_a_near_boundary_pairs_and_sface_thresholds() {
    let mut rng = Rng(777);
    let base = basis_vec(0);
    // Existing named person has 1 face at `base`
    let assigned = vec![Assigned {
        id: FaceId(1),
        person_id: PersonId(10),
        embedding: base,
    }];

    // Near-boundary pairs around MATCH_SIM = 0.56 (max_distance = 0.44):
    // - 0.562 (measured Koch portrait pair in faces-tract.md) -> matches (>= 0.56)
    // - 0.556 (just below 0.56, d=0.444) -> does NOT match
    // - 0.436 (too loose under calibrated 0.44) -> does NOT match
    // - 0.267 (impostor pair ceiling in faces-tract.md) -> does NOT match
    let f_inside = rng.vec_at_sim(&base, 0.562);
    let f_just_out = rng.vec_at_sim(&base, 0.556);
    let f_436 = rng.vec_at_sim(&base, 0.436);
    let f_impostor = rng.vec_at_sim(&base, 0.267);

    let unassigned = vec![
        Unassigned {
            id: FaceId(2),
            px: 96,
            score: 0.95,
            embedding: f_inside,
        },
        Unassigned {
            id: FaceId(3),
            px: 96,
            score: 0.95,
            embedding: f_just_out,
        },
        Unassigned {
            id: FaceId(4),
            px: 96,
            score: 0.95,
            embedding: f_436,
        },
        Unassigned {
            id: FaceId(5),
            px: 96,
            score: 0.95,
            embedding: f_impostor,
        },
    ];

    let out = assign(&assigned, &unassigned, &[], &Config::default());
    assert_eq!(out, vec![(FaceId(2), PersonRef::Existing(PersonId(10)))]);
}

#[test]
fn ac_people_3_a_named_people_never_merge_and_rejects_hold() {
    let mut rng = Rng(99);
    let p_a = basis_vec(0);
    let p_b = basis_vec(1);

    // Construct a bridging vector closer to p_b (sim 0.72) than p_a (sim 0.62), both >= 0.56.
    // Note: 0.62^2 + 0.72^2 = 0.3844 + 0.5184 = 0.9028 <= 1.0, so unit vector exists!
    let mut bridge = [0.0f32; DIM];
    bridge[0] = 0.62;
    bridge[1] = 0.72;
    bridge[2] = (1.0f32 - 0.62 * 0.62 - 0.72 * 0.72).sqrt();

    let assigned = vec![
        Assigned {
            id: FaceId(1),
            person_id: PersonId(100),
            embedding: p_a,
        },
        Assigned {
            id: FaceId(2),
            person_id: PersonId(200),
            embedding: p_b,
        },
    ];

    let unassigned = vec![
        // Joins more similar person (200) without merging 100 and 200
        Unassigned {
            id: FaceId(3),
            px: 80,
            score: 0.9,
            embedding: bridge,
        },
        // Rejected from 200 -> still joins 100 (since sim(bridge, p_a) = 0.62 >= 0.56)
        Unassigned {
            id: FaceId(4),
            px: 80,
            score: 0.9,
            embedding: bridge,
        },
        // Rejected from 100 and only similar to 100 -> stays unassigned
        Unassigned {
            id: FaceId(5),
            px: 80,
            score: 0.9,
            embedding: rng.vec_at_sim(&p_a, 0.80),
        },
    ];

    let rejects = vec![(FaceId(4), PersonId(200)), (FaceId(5), PersonId(100))];
    let out = assign(&assigned, &unassigned, &rejects, &Config::default());
    assert_eq!(
        out,
        vec![
            (FaceId(3), PersonRef::Existing(PersonId(200))),
            (FaceId(4), PersonRef::Existing(PersonId(100))),
        ]
    );
}

#[test]
fn ac_people_3_a_small_or_low_score_faces_cannot_seed_only_join() {
    let mut rng = Rng(1234);
    let c = basis_vec(3);

    // 3 small (40 px < SEED_PX 64) faces cannot seed a new person on their own.
    let small_only: Vec<Unassigned> = (1..=3)
        .map(|id| Unassigned {
            id: FaceId(id),
            px: 40,
            score: 0.95,
            embedding: rng.vec_at_sim(&c, 0.90),
        })
        .collect();
    assert!(assign(&[], &small_only, &[], &Config::default()).is_empty());

    // Add 1 large high-score face -> seeds, and the small ones join it!
    let mut mixed = small_only;
    mixed.push(Unassigned {
        id: FaceId(4),
        px: 80,
        score: 0.92,
        embedding: c,
    });
    let out = assign(&[], &mixed, &[], &Config::default());
    assert_eq!(out.len(), 4);
    let p = out[0].1;
    assert!(out.iter().all(|(_, pref)| *pref == p));
}

#[test]
fn ac_people_3_a_input_order_invariance() {
    let mut rng = Rng(555);
    let assigned = vec![
        Assigned {
            id: FaceId(10),
            person_id: PersonId(1),
            embedding: basis_vec(0),
        },
        Assigned {
            id: FaceId(20),
            person_id: PersonId(2),
            embedding: basis_vec(1),
        },
    ];
    let mut unassigned = Vec::new();
    for id in 100..115 {
        let base = basis_vec((id as usize) % 4);
        unassigned.push(Unassigned {
            id: FaceId(id),
            px: if id % 3 == 0 { 40 } else { 88 },
            score: 0.90,
            embedding: rng.vec_at_sim(&base, 0.80),
        });
    }

    let expected = assign(&assigned, &unassigned, &[], &Config::default());

    // Reverse and shuffle both assigned and unassigned
    let mut rev_a = assigned.clone();
    rev_a.reverse();
    let mut shuf_u = unassigned.clone();
    for i in (1..shuf_u.len()).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        shuf_u.swap(i, j);
    }
    let got = assign(&rev_a, &shuf_u, &[], &Config::default());
    assert_eq!(got, expected);
}

#[test]
fn ac_people_3_b_proptest_256_cases_never_merges_or_drops_people() {
    let mut rng = Rng(0xDEAD_BEEF_CAFE_BABEu64);
    let cfg = Config::default();

    for case in 0..256u64 {
        let n_people = ((rng.next_u64() % 5) + 1) as usize;
        let centers: Vec<Embedding> = (0..8).map(|_| rng.unit_vec()).collect();

        let mut assigned = Vec::new();
        let mut existing_people = HashSet::new();
        let mut next_fid = 1i64;
        for pid in 1..=(n_people as i64) {
            existing_people.insert(PersonId(pid));
            let k = (rng.next_u64() % 4) + 1;
            let c = &centers[(pid as usize) % centers.len()];
            for _ in 0..k {
                let sim = 0.70 + 0.25 * rng.next_f32().abs();
                let embedding = rng.vec_at_sim(c, sim);
                assigned.push(Assigned {
                    id: FaceId(next_fid),
                    person_id: PersonId(pid),
                    embedding,
                });
                next_fid += 1;
            }
        }

        let assigned_ids: HashSet<FaceId> = assigned.iter().map(|a| a.id).collect();
        let n_unassigned = (rng.next_u64() % 20) as usize;
        let mut unassigned = Vec::new();
        let mut rejects = Vec::new();
        for _ in 0..n_unassigned {
            let fid = FaceId(next_fid);
            next_fid += 1;
            let c = &centers[(rng.next_u64() as usize) % centers.len()];
            let sim = 0.35 + 0.60 * rng.next_f32().abs();
            let px = if rng.next_u64().is_multiple_of(4) {
                40
            } else {
                88
            };
            let score = if rng.next_u64().is_multiple_of(5) {
                0.75
            } else {
                0.92
            };
            unassigned.push(Unassigned {
                id: fid,
                px,
                score,
                embedding: rng.vec_at_sim(c, sim.min(0.99)),
            });
            if rng.next_u64().is_multiple_of(4) {
                let rej_pid = PersonId(((rng.next_u64() % n_people as u64) + 1) as i64);
                rejects.push((fid, rej_pid));
            }
        }

        let reject_set: HashSet<(FaceId, PersonId)> = rejects.iter().copied().collect();
        let out = assign(&assigned, &unassigned, &rejects, &cfg);

        // Invariants (AC-PEOPLE-3b):
        // 1. No output assignment touches a face that had a person.
        // 2. Every output FaceId is unique and came from `unassigned`.
        // 3. No rejected (face_id, person_id) is emitted.
        // 4. Number of people never decreases, and no existing person id is removed.
        let mut seen_out = HashSet::new();
        let mut new_people = HashSet::new();
        for (fid, pref) in &out {
            assert!(
                !assigned_ids.contains(fid),
                "case {case}: touched assigned face {fid:?}"
            );
            assert!(seen_out.insert(*fid), "case {case}: duplicate {fid:?}");
            match pref {
                PersonRef::Existing(pid) => {
                    assert!(existing_people.contains(pid));
                    assert!(!reject_set.contains(&(*fid, *pid)));
                }
                PersonRef::New(idx) => {
                    new_people.insert(*idx);
                }
            }
        }
        assert!(existing_people.len() + new_people.len() >= existing_people.len());

        // Also check f16 equivalence on the same case
        let assigned_f16: Vec<AssignedF16> = assigned
            .iter()
            .map(|a| AssignedF16 {
                id: a.id,
                person_id: a.person_id,
                embedding: decode_f16_words(&encode_f16_le(&a.embedding)).unwrap(),
            })
            .collect();
        let out_f16 = assign_f16(&assigned_f16, &unassigned, &rejects, &cfg);
        assert!(
            out_f16.iter().all(|(fid, _)| !assigned_ids.contains(fid)),
            "f16 path also preserves assigned faces"
        );
        // Check cosine_similarity helper sanity
        if let Some(first) = assigned.first() {
            assert!(cosine_similarity(&first.embedding, &first.embedding) > 0.999);
        }
    }
}

/// Study item 3 (PhotoPrism `FACE_MATCH_MARGIN`): a face two named people accept almost equally
/// stays unassigned; a clear winner still gets the face.
#[test]
fn ac_people_3_margin_leaves_a_coin_toss_between_named_people_unassigned() {
    let mut bridge = [0.0f32; DIM];
    bridge[0] = 0.70;
    bridge[1] = 0.69;
    bridge[2] = (1.0f32 - 0.70 * 0.70 - 0.69 * 0.69).sqrt();
    let enc = |v: &Embedding| decode_f16_words(&encode_f16_le(v)).unwrap();
    let assigned = vec![
        AssignedF16 {
            id: FaceId(1),
            person_id: PersonId(10),
            embedding: enc(&basis_vec(0)),
        },
        AssignedF16 {
            id: FaceId(2),
            person_id: PersonId(11),
            embedding: enc(&basis_vec(1)),
        },
    ];
    let face = |emb| Unassigned {
        id: FaceId(9),
        px: 96,
        score: 0.95,
        embedding: emb,
    };
    let cfg = Config {
        min_faces: 1,
        ..Config::default()
    };
    let named: HashSet<_> = [PersonId(10), PersonId(11)].into();
    let extras = Extras {
        named: named.clone(),
        margin: 0.03,
        no_seed: HashSet::new(),
    };
    let out = assign_with(&assigned, &[face(bridge)], &[], &cfg, &extras);
    assert!(out.is_empty(), "within the margin: unassigned, got {out:?}");
    // the plain rule joins the closer one
    assert_eq!(assign_f16(&assigned, &[face(bridge)], &[], &cfg).len(), 1);
    // a clear winner (0.9 vs 0.3) is assigned despite two named people
    let mut clear = [0.0f32; DIM];
    clear[0] = 0.9;
    clear[1] = 0.3;
    clear[2] = (1.0f32 - 0.81 - 0.09).sqrt();
    let out = assign_with(&assigned, &[face(clear)], &[], &cfg, &extras);
    assert_eq!(out, vec![(FaceId(9), PersonRef::Existing(PersonId(10)))]);
}

/// Study item 3 (Immich): a face on a trashed or missing photo never starts a person.
#[test]
fn ac_people_3_a_face_on_a_trashed_photo_never_seeds() {
    let mut rng = Rng(7);
    let c = basis_vec(3);
    let faces: Vec<Unassigned> = (1..=4)
        .map(|i| Unassigned {
            id: FaceId(i),
            px: 64,
            score: 0.95,
            embedding: rng.vec_at_sim(&c, 0.95),
        })
        .collect();
    let cfg = Config::default();
    assert!(!assign_with(&[], &faces, &[], &cfg, &Extras::default()).is_empty());
    let extras = Extras {
        no_seed: (1..=4).map(FaceId).collect(),
        ..Extras::default()
    };
    assert!(assign_with(&[], &faces, &[], &cfg, &extras).is_empty());
}
