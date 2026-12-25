// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure incremental face clustering (`docs/specs/people.md`, `docs/research/2026-12-17-sface-thresholds.md`).
//!
//! Uses Immich-style two-pass core-point incremental grouping calibrated for SFace fp32:
//! - Pass 1 (core faces): faces with `>= MIN_FACES - 1` other neighbours (`>= MIN_FACES`
//!   including self) within cosine distance `<= MAX_DISTANCE` (similarity `>= MATCH_SIM`) join
//!   the most similar assigned neighbour's person, or seed a new unnamed person when
//!   `px >= SEED_PX && score >= SEED_SCORE`.
//! - Pass 2 (deferred faces): remaining faces attach to the most similar face assigned before or
//!   during Pass 1 (within `MAX_DISTANCE`), never chaining through Pass-2 faces and never
//!   merging existing people.
//!
//! ## Threshold reconciliation (`people.md` vs `2026-12-17-sface-thresholds.md`)
//! `docs/specs/people.md` initially wrote `MATCH_SIM = 0.42` (`max_distance = 0.58`) from the
//! 5-portrait tract spike. Full LFW calibration (`docs/research/2026-12-17-sface-thresholds.md`)
//! showed that `max_distance >= 0.50` collapses into multi-identity snowballs (`5.98%–38.7%` impure
//! clusters), whereas **`max_distance = 0.44` (`MATCH_SIM = 0.56`)** with **`MIN_FACES = 3`** is
//! the exact F1 inflection point (`99.96%` full-LFW / `99.69%` mixed-scale pairwise precision,
//! `1.52%` impure clusters, `0.27%` stranger leak). We therefore use `MAX_DISTANCE = 0.44` /
//! `MATCH_SIM = 0.56` and `MIN_FACES = 3` (including self, i.e. `>= 2` other neighbours) as the
//! engine defaults.

use std::cmp::Ordering;
use std::collections::HashSet;

use super::embed::{
    Embedding, EmbeddingF16, decode_words_normalized, dot_128, dot_128_x4, l2_normalize,
};

/// Maximum cosine distance (`1.0 - similarity <= MAX_DISTANCE`).
pub const MAX_DISTANCE: f32 = 0.44;
/// Minimum cosine similarity (`1.0 - MAX_DISTANCE`).
pub const MATCH_SIM: f32 = 0.56;
/// Core neighbourhood size including self (requires `>= MIN_FACES - 1 = 2` other neighbours);
/// also the minimum size for an unnamed person to appear in the People grid.
pub const MIN_FACES: usize = 3;
/// Minimum face box short side (px in the cached thumbnail) stored in `faces`.
pub const MIN_FACE_PX: i32 = 24;
/// Minimum face size (px) required to seed a new unnamed person (smaller faces can still join).
pub const SEED_PX: i32 = 64;
/// Minimum detection score required to seed a new unnamed person.
pub const SEED_SCORE: f32 = 0.85;

/// Database primary key of a face (`faces.id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceId(pub i64);

/// Database primary key of a person (`people.id`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PersonId(pub i64);

/// Clustering target returned by [`assign`] for an unassigned face.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PersonRef {
    /// An existing person in the catalog.
    Existing(PersonId),
    /// A newly seeded unnamed person (`0, 1, 2, ...` within one [`assign`] call).
    New(u32),
}

/// Clustering parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    pub match_sim: f32,
    pub min_faces: usize,
    pub seed_px: i32,
    pub seed_score: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            match_sim: MATCH_SIM,
            min_faces: MIN_FACES,
            seed_px: SEED_PX,
            seed_score: SEED_SCORE,
        }
    }
}

/// Read-only view of an already-assigned face (`&[Assigned]` cannot be mutated by [`assign`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Assigned {
    pub id: FaceId,
    pub person_id: PersonId,
    pub embedding: Embedding,
}

/// Read-only `f16` view of an already-assigned face (halves RAM at 100k faces).
#[derive(Debug, Clone, PartialEq)]
pub struct AssignedF16 {
    pub id: FaceId,
    pub person_id: PersonId,
    pub embedding: EmbeddingF16,
}

/// An unassigned face awaiting clustering.
#[derive(Debug, Clone, PartialEq)]
pub struct Unassigned {
    pub id: FaceId,
    pub px: i32,
    pub score: f32,
    pub embedding: Embedding,
}

/// Abstraction over `f32` and `f16` stored face records so both share one tiled clustering path.
pub trait StoredAssigned {
    fn face_id(&self) -> FaceId;
    fn person_id(&self) -> PersonId;
    fn to_unit_f32(&self) -> Embedding;
}

impl StoredAssigned for Assigned {
    #[inline]
    fn face_id(&self) -> FaceId {
        self.id
    }

    #[inline]
    fn person_id(&self) -> PersonId {
        self.person_id
    }

    #[inline]
    fn to_unit_f32(&self) -> Embedding {
        l2_normalize(&self.embedding)
    }
}

impl StoredAssigned for AssignedF16 {
    #[inline]
    fn face_id(&self) -> FaceId {
        self.id
    }

    #[inline]
    fn person_id(&self) -> PersonId {
        self.person_id
    }

    #[inline]
    fn to_unit_f32(&self) -> Embedding {
        decode_words_normalized(&self.embedding)
    }
}

/// Incremental two-pass clustering over `unassigned` against read-only `assigned` faces.
///
/// Returns `(FaceId, PersonRef)` only for unassigned faces that received a person; never alters
/// `assigned` faces and never merges two people. Deterministic for any input permutation of
/// `assigned` and `unassigned` (`faces.id` order, deterministic tie-breaking).
pub fn assign(
    assigned: &[Assigned],
    unassigned: &[Unassigned],
    rejects: &[(FaceId, PersonId)],
    cfg: &Config,
) -> Vec<(FaceId, PersonRef)> {
    assign_impl(assigned, unassigned, rejects, cfg)
}

/// Same algorithm as [`assign`], reading `f16` stored embeddings directly (`256 B`/face in RAM).
pub fn assign_f16(
    assigned: &[AssignedF16],
    unassigned: &[Unassigned],
    rejects: &[(FaceId, PersonId)],
    cfg: &Config,
) -> Vec<(FaceId, PersonRef)> {
    assign_impl(assigned, unassigned, rejects, cfg)
}

#[derive(Clone, Copy)]
struct Candidate {
    sim: f32,
    face_id: FaceId,
    person: PersonRef,
}

fn better_candidate(cand: Candidate, cur: Option<Candidate>) -> Candidate {
    match cur {
        None => cand,
        Some(prev) => {
            let ord = cand
                .sim
                .total_cmp(&prev.sim)
                .then_with(|| prev.face_id.cmp(&cand.face_id))
                .then_with(|| prev.person.cmp(&cand.person));
            if ord == Ordering::Greater { cand } else { prev }
        }
    }
}

/// What the stored data adds to the rule (all optional; [`Extras::default`] is the plain rule).
#[derive(Debug, Clone, Default)]
pub struct Extras {
    /// People who have a name: a face two of them both accept within `margin` stays unassigned
    /// (PhotoPrism `FACE_MATCH_MARGIN`: "recoverable, where a wrong assignment is not").
    pub named: HashSet<PersonId>,
    pub margin: f32,
    /// Faces that may join a person but never start one (on a trashed or missing photo).
    pub no_seed: HashSet<FaceId>,
}

/// [`assign_f16`] with [`Extras`].
pub fn assign_with(
    assigned: &[AssignedF16],
    unassigned: &[Unassigned],
    rejects: &[(FaceId, PersonId)],
    cfg: &Config,
    extras: &Extras,
) -> Vec<(FaceId, PersonRef)> {
    assign_core(assigned, unassigned, rejects, cfg, extras)
}

fn assign_impl<A: StoredAssigned>(
    assigned: &[A],
    unassigned: &[Unassigned],
    rejects: &[(FaceId, PersonId)],
    cfg: &Config,
) -> Vec<(FaceId, PersonRef)> {
    assign_core(assigned, unassigned, rejects, cfg, &Extras::default())
}

/// The two best distinct named people for a face: `(similarity, person)`, best first.
type NamedTop = [Option<(f32, PersonId)>; 2];

fn note_named(top: &mut NamedTop, sim: f32, pid: PersonId) {
    match top {
        [Some((s, p)), _] if *p == pid => *s = s.max(sim),
        [_, Some((s, p))] if *p == pid => *s = s.max(sim),
        [None, _] => top[0] = Some((sim, pid)),
        [Some(_), None] => top[1] = Some((sim, pid)),
        [Some(_), Some((s1, _))] if sim > *s1 => top[1] = Some((sim, pid)),
        _ => {}
    }
    if let [Some((a, _)), Some((b, _))] = top
        && b > a
    {
        top.swap(0, 1);
    }
}

fn assign_core<A: StoredAssigned>(
    assigned: &[A],
    unassigned: &[Unassigned],
    rejects: &[(FaceId, PersonId)],
    cfg: &Config,
    extras: &Extras,
) -> Vec<(FaceId, PersonRef)> {
    if unassigned.is_empty() {
        return Vec::new();
    }

    let mut order: Vec<usize> = (0..unassigned.len()).collect();
    order.sort_by_key(|&i| unassigned[i].id);
    order.dedup_by_key(|&mut i| unassigned[i].id);

    let sorted_u: Vec<&Unassigned> = order.into_iter().map(|i| &unassigned[i]).collect();
    let u_norms: Vec<Embedding> = sorted_u
        .iter()
        .map(|u| l2_normalize(&u.embedding))
        .collect();

    let reject_set: HashSet<(FaceId, PersonId)> = rejects.iter().copied().collect();
    let is_rejected = |fid: FaceId, pid: PersonId| -> bool {
        !reject_set.is_empty() && reject_set.contains(&(fid, pid))
    };

    let m = sorted_u.len();
    let min_other = cfg.min_faces.saturating_sub(1);

    // Precompute (neighbour_count, best_candidate) against read-only `assigned` in one tiled pass:
    // decodes each stored f16 embedding exactly once into a small L2-resident tile (128 KiB),
    // evaluates 4 unassigned queries per stored face, and avoids re-scanning `assigned` in Pass 2.
    let mut assigned_neighbours: Vec<usize> = vec![0; m];
    let mut assigned_best: Vec<Option<Candidate>> = vec![None; m];
    let mut named_top: Vec<NamedTop> = vec![[None; 2]; m];
    if !assigned.is_empty() {
        const TILE: usize = 256;
        let mut tile: Vec<(FaceId, PersonId, Embedding)> = Vec::with_capacity(TILE);
        for chunk in assigned.chunks(TILE) {
            tile.clear();
            for a in chunk {
                tile.push((a.face_id(), a.person_id(), a.to_unit_f32()));
            }
            let mut i = 0;
            while i + 4 <= m {
                let q = [
                    &u_norms[i],
                    &u_norms[i + 1],
                    &u_norms[i + 2],
                    &u_norms[i + 3],
                ];
                let ids = [
                    sorted_u[i].id,
                    sorted_u[i + 1].id,
                    sorted_u[i + 2].id,
                    sorted_u[i + 3].id,
                ];
                for &(aid, pid, ref emb) in &tile {
                    let sims = dot_128_x4(q, emb);
                    for lane in 0..4 {
                        let sim = sims[lane];
                        if sim >= cfg.match_sim && !is_rejected(ids[lane], pid) {
                            let idx = i + lane;
                            assigned_neighbours[idx] += 1;
                            if extras.named.contains(&pid) {
                                note_named(&mut named_top[idx], sim, pid);
                            }
                            assigned_best[idx] = Some(better_candidate(
                                Candidate {
                                    sim,
                                    face_id: aid,
                                    person: PersonRef::Existing(pid),
                                },
                                assigned_best[idx],
                            ));
                        }
                    }
                }
                i += 4;
            }
            for idx in i..m {
                let uid = sorted_u[idx].id;
                let u_emb = &u_norms[idx];
                for &(aid, pid, ref emb) in &tile {
                    let sim = dot_128(u_emb, emb);
                    if sim >= cfg.match_sim && !is_rejected(uid, pid) {
                        assigned_neighbours[idx] += 1;
                        if extras.named.contains(&pid) {
                            note_named(&mut named_top[idx], sim, pid);
                        }
                        assigned_best[idx] = Some(better_candidate(
                            Candidate {
                                sim,
                                face_id: aid,
                                person: PersonRef::Existing(pid),
                            },
                            assigned_best[idx],
                        ));
                    }
                }
            }
        }
    }

    // two named people within the margin: not a coin toss, the face stays unassigned
    let ambiguous: Vec<bool> = named_top
        .iter()
        .map(|t| matches!(t, [Some((a, _)), Some((b, _))] if a - b <= extras.margin))
        .collect();
    let mut u_assigned: Vec<Option<PersonRef>> = vec![None; m];
    let mut pass1_assigned: Vec<usize> = Vec::new();
    let mut deferred: Vec<usize> = Vec::new();
    let mut next_new: u32 = 0;

    // Pass 1: core faces (sorted by FaceId).
    for i in 0..m {
        let u = sorted_u[i];
        let u_emb = &u_norms[i];
        let mut neighbours: usize = assigned_neighbours[i];
        let mut best: Option<Candidate> = assigned_best[i];

        for j in 0..m {
            if j == i {
                continue;
            }
            let sim = dot_128(u_emb, &u_norms[j]);
            if sim >= cfg.match_sim {
                match u_assigned[j] {
                    Some(PersonRef::Existing(pid)) if is_rejected(u.id, pid) => continue,
                    Some(pref) => {
                        neighbours += 1;
                        best = Some(better_candidate(
                            Candidate {
                                sim,
                                face_id: sorted_u[j].id,
                                person: pref,
                            },
                            best,
                        ));
                    }
                    None => {
                        neighbours += 1;
                    }
                }
            }
        }

        if ambiguous[i] {
            continue;
        }
        if neighbours >= min_other {
            if let Some(c) = best {
                u_assigned[i] = Some(c.person);
                pass1_assigned.push(i);
            } else if u.px >= cfg.seed_px
                && u.score >= cfg.seed_score
                && !extras.no_seed.contains(&u.id)
            {
                let pref = PersonRef::New(next_new);
                next_new += 1;
                u_assigned[i] = Some(pref);
                pass1_assigned.push(i);
            } else {
                deferred.push(i);
            }
        } else {
            deferred.push(i);
        }
    }

    // Pass 2: deferred non-core faces attach only to pre-existing or Pass-1 faces (no chaining).
    for i in deferred {
        if ambiguous[i] {
            continue;
        }
        let u = sorted_u[i];
        let u_emb = &u_norms[i];
        let mut best: Option<Candidate> = assigned_best[i];

        for &j in &pass1_assigned {
            if let Some(pref) = u_assigned[j] {
                if matches!(pref, PersonRef::Existing(pid) if is_rejected(u.id, pid)) {
                    continue;
                }
                let sim = dot_128(u_emb, &u_norms[j]);
                if sim >= cfg.match_sim {
                    best = Some(better_candidate(
                        Candidate {
                            sim,
                            face_id: sorted_u[j].id,
                            person: pref,
                        },
                        best,
                    ));
                }
            }
        }

        if let Some(c) = best {
            u_assigned[i] = Some(c.person);
        }
    }

    let mut out = Vec::new();
    for i in 0..m {
        if let Some(pref) = u_assigned[i] {
            out.push((sorted_u[i].id, pref));
        }
    }
    out
}

#[cfg(test)]
#[path = "cluster_tests.rs"]
mod tests;
