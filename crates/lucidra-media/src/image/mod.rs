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
pub mod raw;
pub mod raw_helper;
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
pub fn open(path: &Path, room: (u32, u32), ticket: &Ticket, on: impl FnMut(Result<Step, Error>)) {
    open_with(path, room, true, ticket, on);
}

/// Like [`open`], with `allow_raw_develop` controlling whether a RAW file without a usable
/// embedded preview (≥ 640 px) runs a full develop (AC-RAW-3, current image) or stops after
/// header + metadata (AC-RAW-5, ±2 neighbours preload previews only).
pub fn open_with(
    path: &Path,
    room: (u32, u32),
    allow_raw_develop: bool,
    ticket: &Ticket,
    mut on: impl FnMut(Result<Step, Error>),
) {
    let live = || !ticket.cancelled();
    if raw_helper::use_helper() {
        match decode::sniff_file(path) {
            Ok(Format::Raw) => {
                if !live() {
                    return;
                }
                match raw_helper::open(path, room, allow_raw_develop, ticket) {
                    Ok(reply) => {
                        if !live() {
                            return;
                        }
                        on(Ok(Step::Header(reply.header)));
                        if !live() {
                            return;
                        }
                        on(Ok(Step::Meta(reply.meta)));
                        if !live() {
                            return;
                        }
                        match reply.pixels {
                            Some(raw_helper::OpenPixels::Screen(px)) => on(Ok(Step::Screen(px))),
                            Some(raw_helper::OpenPixels::Full(px)) => on(Ok(Step::Full(px))),
                            None => {}
                        }
                    }
                    Err(e) => {
                        if live() {
                            on(Err(e));
                        }
                    }
                }
                return;
            }
            Ok(_) => {}
            Err(e) => return on(Err(e)),
        }
    }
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
    if src.format == Format::Raw {
        // RAW: emit EXIF metadata early, then try the embedded JPEG preview (≥ 640 px).
        on(Ok(Step::Meta(Meta::of(&src))));
        if !live() {
            return;
        }
        match decode::raw_preview(&src, &header, room) {
            Ok(Some(px)) => {
                if live() {
                    on(Ok(Step::Screen(px)));
                }
            }
            Ok(None) | Err(_) if allow_raw_develop => {
                // AC-RAW-3: no usable preview -> develop directly on the worker thread while the
                // viewer shows the loading placeholder from Step::Header.
                let developed = decode::full(&src, &header);
                if live() {
                    on(developed.map(Step::Full));
                }
            }
            Ok(None) | Err(_) => {
                // AC-RAW-5: neighbour without a usable preview — never full-develop a neighbour.
            }
        }
        return;
    }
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
    if raw_helper::use_helper() {
        match decode::sniff_file(path) {
            Ok(Format::Raw) => {
                if ticket.cancelled() {
                    return;
                }
                let result = raw_helper::full(path, ticket);
                if !ticket.cancelled() {
                    on(result.map(Step::Full));
                }
                return;
            }
            Ok(_) => {}
            Err(e) => return on(Err(e)),
        }
    }
    let result = decode::read(path).and_then(|src| {
        let header = decode::header(&src)?;
        decode::full(&src, &header)
    });
    if !ticket.cancelled() {
        on(result.map(Step::Full));
    }
}
