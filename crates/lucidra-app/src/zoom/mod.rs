// SPDX-License-Identifier: GPL-3.0-or-later
//! Timeline zoom (docs/specs/timeline-zoom.md): Ctrl + wheel, pinch and Ctrl `=` / `-` step the
//! Timeline and the Videos page through big tiles, smaller tiles, a months view and a years view.
//! One folder, one part per file: `shape` (what a level means for the grid), `groups` (the month
//! and year sections), `anchor` (what stays put under the pointer), `keys` (the shortcuts),
//! `update` (a step: layout, scroll, glide, setting) and `view` (the month and year headings).
pub mod anchor;
pub mod groups;
pub mod keys;
pub mod shape;
pub mod update;
pub mod view;

#[cfg(test)]
mod anchor_tests;
#[cfg(test)]
mod groups_tests;
#[cfg(test)]
mod keys_tests;
#[cfg(test)]
mod shape_tests;

pub use update::Msg;
