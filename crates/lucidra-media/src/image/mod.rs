// SPDX-License-Identifier: GPL-3.0-or-later
//! Images for the Viewer (docs/specs/image-viewer.md, ADR 0011): formats, the folder in natural
//! order, the decoders and their levels, EXIF orientation and facts, the decode pool and a
//! byte-budget LRU. No iced here (dependency rule): the app turns [`decode::Rgba`] into textures.
pub mod budget;
pub mod cache;
pub mod decode;
pub mod folder;
pub mod format;
pub mod meta;
pub mod natural;
pub mod orient;
pub mod pool;
pub mod probe;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod thumb;

use std::path::Path;

pub use decode::{Error, Header, Rgba};
pub use format::Format;
pub use meta::Meta;
pub use pool::{Pool, Ticket};

/// One result of [`open`], in the order they come.
#[derive(Debug)]
pub enum Step {
    /// The shown size and format: enough for a placeholder at the final aspect.
    Header(Header),
    /// The embedded EXIF preview (only when the file has one of the right aspect).
    Preview(Rgba),
    /// The EXIF facts (the info panel).
    Meta(Meta),
    /// The screen level.
    Screen(Rgba),
    /// The full level ([`full`]).
    Full(Rgba),
}

/// Opens `path` for display in a `room` px stage (device px): header → preview → facts →
/// screen level, each handed to `on` as soon as it is ready. Stops between steps once `ticket`
/// is cancelled (nothing more is sent). Blocking: run it on the pool.
pub fn open(
    path: &Path,
    room: (u32, u32),
    ticket: &Ticket,
    mut on: impl FnMut(Result<Step, Error>),
) {
    let live = || !ticket.cancelled();
    let src = match decode::read(path) {
        Ok(src) => src,
        Err(e) => return on(Err(e)),
    };
    let header = match decode::header(&src) {
        Ok(h) => h,
        Err(e) => return on(Err(e)),
    };
    if !live() {
        return;
    }
    on(Ok(Step::Header(header)));
    if let Some(preview) = decode::preview(&src, &header)
        && live()
    {
        on(Ok(Step::Preview(preview)));
    }
    if !live() {
        return;
    }
    on(Ok(Step::Meta(Meta::of(&src))));
    if !live() {
        return;
    }
    let screen = decode::screen(&src, &header, room);
    if live() {
        on(screen.map(Step::Screen));
    }
}

/// The full level of `path` (asked for when the zoom needs more pixels than the screen level).
pub fn full(path: &Path, ticket: &Ticket, mut on: impl FnMut(Result<Step, Error>)) {
    let result = decode::read(path).and_then(|src| {
        let header = decode::header(&src)?;
        decode::full(&src, &header)
    });
    if !ticket.cancelled() {
        on(result.map(Step::Full));
    }
}
