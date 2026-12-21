// SPDX-License-Identifier: GPL-3.0-or-later
//! People core engine: embeddings, incremental SFace clustering, and SQLite storage
//! (`docs/specs/people.md`, `docs/research/2026-12-17-sface-thresholds.md`).

pub mod cluster;
pub mod cmd;
pub mod embed;
pub mod store;
pub mod view;

pub use cluster::{
    Assigned, AssignedF16, Config, Extras, FaceId, MATCH_SIM, MAX_DISTANCE, MIN_FACE_PX, MIN_FACES,
    PersonId, PersonRef, SEED_PX, SEED_SCORE, Unassigned, assign, assign_f16, assign_with,
};
pub use embed::{BLOB_BYTES, DIM, Embedding, EmbeddingF16};
pub use store::{
    ClusterApplyReport, ClusterSnapshot, FaceCounts, MIGRATION, ML_JOB_FACES, MergeUndo, NewFace,
    PersonPhotos, PersonSummary, RejectUndo,
};

#[cfg(test)]
#[path = "guard_tests.rs"]
mod guard_tests;
