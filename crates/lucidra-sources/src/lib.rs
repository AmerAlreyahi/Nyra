// SPDX-License-Identifier: GPL-3.0-or-later
//! Servers of the user's own (ADR 0031, docs/specs/immich.md). Off until one is connected; every call here
//! blocks and belongs on a worker thread.
pub mod account;
pub mod address;
pub mod cast;
pub mod cd_names;
pub mod cert;
#[cfg(any(test, feature = "testing"))]
pub mod fake;
pub mod immich;
pub mod keys;
pub mod open;
pub mod pieces;
pub mod send;
pub mod subsonic;
pub mod tube;
mod web;
