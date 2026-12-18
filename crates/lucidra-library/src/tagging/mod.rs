// SPDX-License-Identifier: GPL-3.0-or-later
//! On-device tagging in the library (ADR 0022, docs/specs/tagging.md TAG-HELPER): which items are
//! pending ([`pending`]), the one writer of results ([`store`]), the driver that feeds the helper
//! process one thumbnail at a time ([`driver`]) and the hold it waits at ([`hold`]).
pub mod driver;
pub mod hold;
pub mod pending;
pub mod store;
