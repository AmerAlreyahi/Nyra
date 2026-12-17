// SPDX-License-Identifier: GPL-3.0-or-later
//! 100k-face brute-force clustering budget test (`docs/specs/people.md` Budgets):
//! `<= 2 s for 1,000 new faces against 100k stored (brute force f16 -> f32)`.
//!
//! Run in release mode:
//! `cargo test --release -p lucidra-library --test people_perf -- --ignored --nocapture`

use std::time::Instant;

use lucidra_library::people::{
    AssignedF16, Config, DIM, Embedding, FaceId, PersonId, Unassigned, assign_f16,
    embed::{decode_f16_words, encode_f16_le, l2_normalize},
};

fn pseudo_unit(seed: u64) -> Embedding {
    let mut s = seed.wrapping_add(1);
    let mut v = [0.0f32; DIM];
    for x in &mut v {
        s = s
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        *x = (((s >> 33) as f32) / ((1u32 << 31) as f32)) * 2.0 - 1.0;
    }
    l2_normalize(&v)
}

#[test]
#[ignore = "a release-mode budget measurement: run with --release --ignored --nocapture"]
fn ac_people_budget_100k_faces_1000_new_query() {
    let base_vecs: Vec<[u16; DIM]> = (0..500)
        .map(|p| decode_f16_words(&encode_f16_le(&pseudo_unit(p))).unwrap())
        .collect();

    let mut assigned = Vec::with_capacity(100_000);
    for i in 0..100_000usize {
        assigned.push(AssignedF16 {
            id: FaceId((i + 1) as i64),
            person_id: PersonId(((i % 500) + 1) as i64),
            embedding: base_vecs[i % 500],
        });
    }

    let unassigned: Vec<Unassigned> = (0..1_000usize)
        .map(|i| Unassigned {
            id: FaceId((100_001 + i) as i64),
            px: 48,
            score: 0.95,
            embedding: pseudo_unit((i % 500) as u64),
        })
        .collect();

    let started = Instant::now();
    let out = assign_f16(&assigned, &unassigned, &[], &Config::default());
    let elapsed = started.elapsed();
    eprintln!(
        "1,000 new faces vs 100,000 stored f16 faces: {:?} ({} assigned)",
        elapsed,
        out.len()
    );
    assert_eq!(out.len(), 1_000);
    assert!(
        elapsed.as_secs_f64() <= 2.0,
        "100k budget exceeded: {elapsed:?} > 2.0s"
    );
}
