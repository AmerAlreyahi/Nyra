// SPDX-License-Identifier: GPL-3.0-or-later
//! What the Storage row and card show (spec ACT, AC-ACT-6): the library's weight (from the
//! catalog, instant), Nyra's own data, and where the library lives. Disk facts are read in
//! `probe` on a thread of their own, never in `view` or `update`.
pub mod model;
pub mod probe;
pub mod update;

pub use model::{Drive, Local, Own, Place, PlaceDetail, Storage, places};
pub use probe::{DriveProbe, Probe};
pub use update::Msg;
