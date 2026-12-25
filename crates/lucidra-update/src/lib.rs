// SPDX-License-Identifier: GPL-3.0-or-later
//! The automatic updater's core (ADR 0026, spec `docs/specs/updates.md`): the signed feed, the
//! download, the check of every byte against Nyra's built-in public keys, and the apply step of
//! each installer kind. Blocking and thread-free: the caller (`lucidra-app`) runs [`Updater::run`]
//! on a short-lived thread of its own; nothing here starts a timer or keeps a thread alive.
//!
//! Nothing is installed that is not signed with a key in [`keys`]; any failure deletes the staged
//! file and leaves the installed files as they were.
pub mod apply;
pub(crate) mod atomic_file;
pub mod channel;
pub mod download;
pub mod error;
pub mod feed;
pub mod keys;
pub mod manifest;
pub mod net;
pub mod policy;
pub mod state;
pub mod updater;
pub mod verify;
pub mod version;

#[cfg(test)]
mod guards_tests;
#[cfg(test)]
mod test_support;

pub use channel::Channel;
pub use error::Error;
pub use policy::Trigger;
pub use updater::{Config, Status, Updater};

/// Where releases live: the feed and every asset hang off this (GitHub Releases, no API).
pub const RELEASES: &str = "https://github.com/AmerAlreyahi/Nyra/releases";
/// The only request header Nyra sets of its own (no version, no id).
pub const USER_AGENT: &str = "Nyra";
