// SPDX-License-Identifier: GPL-3.0-or-later
//! On-device tagging (ADR 0022, docs/specs/tagging.md): the helper process `nyra --tag-helper`
//! and the app's side of it.
//!
//! * [`wire`]: the requests and replies (protocol 1).
//! * [`models`]: the model files, their sizes and pinned SHA-256, and the id stored with every
//!   result.
//! * [`cats`]: the 80-row category table (bundled) and its scoring.
//! * [`client`]: the app's hub: spawns the helper lazily, sends one image at a time.
//! * with `infer`: [`server`] (the helper's loop), [`pe`] (PE-Core in tract), [`thumb`] (the only
//!   file reader besides the models), [`phash`].
pub mod cats;
pub mod client;
#[cfg(feature = "infer")]
pub mod face;
pub mod models;
#[cfg(feature = "infer")]
pub mod pe;
pub mod phash;
#[cfg(feature = "infer")]
pub mod server;
#[cfg(feature = "infer")]
pub mod thumb;
pub mod wire;

#[cfg(test)]
mod cats_tests;
#[cfg(test)]
mod wire_tests;
