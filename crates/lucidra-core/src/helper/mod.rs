// SPDX-License-Identifier: GPL-3.0-or-later
//! The plumbing every helper process shares (ADR 0017 for RAW, ADR 0018 for frame grabs): work that
//! can crash, hang or eat memory (a hostile RAW file, a broken film, libmpv) runs in a child of the
//! app itself (`lucidra --<kind>-helper`), never in the app.
//!
//! * [`wire`]: length-prefixed frames over stdin/stdout, the little-endian encoder/decoder, the
//!   cancel, hello, "no cancel from here" and "part" frames.
//! * [`guard`]: the child's memory cap, the parent-death watchdog, the Windows job, the private
//!   temp directory and the parent-owned temp file a child may write.
//! * [`client`]: the app's side: a [`client::Hub`] spawns the child lazily, queues callers by
//!   priority, forwards a cancel, kills it on a timeout or a crash.
//! * [`server`]: the child's side: the request loop with cancel, idle exit and self-deadline.
//!
//! A job (RAW, frame grabs) adds only what is its own: the request and reply layout, its limits and
//! what to do with a request.
pub mod client;
pub mod guard;
pub mod server;
pub mod wire;
#[cfg(test)]
mod wire_tests;

/// The short git hash this build was made from (`unknown` outside a checkout): in every helper's
/// hello, so an app never talks to a helper left over from another build.
pub const BUILD_ID: &str = env!("LUCIDRA_BUILD_ID");
