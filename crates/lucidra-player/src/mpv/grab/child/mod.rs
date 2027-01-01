// SPDX-License-Identifier: GPL-3.0-or-later
//! Frame grabs in a helper process (ADR 0018, amending ADR 0012 §6 and ADR 0013 §5).
//!
//! libmpv, FFmpeg and a hostile film run in a child of the app (`nyra --grab-helper`), never in
//! the app: libmpv stays out of the app's address space until a film needs a thumbnail (idle
//! memory, PLAN.md §2), and a hung drive or a crashing decoder costs only the child, which the app
//! kills and replaces. The process plumbing is `lucidra_core::helper` (shared with RAW, ADR 0017).
//!
//! * [`frames`] / [`frames_within`]: the app's side, the same contract as the in-process grab
//!   ([`super::frames`], which only the child and the tests run).
//! * [`serve`]: the child's side.
//! * `codec`: the request and reply layout.
//!
//! A pool of [`HUBS`] children grabs in parallel (the in-process grab ran on the three thumbnail
//! threads); each picture comes back as a part frame as soon as it is made, and the app's verdict
//! ("enough") is a Cancel.
mod client;
mod codec;
mod serve;

pub(in crate::mpv) use client::ENV;
pub use client::{frame_at, frames, frames_within, helper_pids, set_executable, shutdown};
pub use serve::serve;
