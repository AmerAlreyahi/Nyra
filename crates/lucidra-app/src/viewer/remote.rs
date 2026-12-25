// SPDX-License-Identifier: GPL-3.0-or-later
//! A server's photo in the Viewer (AC-IMM-8, AC-IMM-10): which copy of it is opened, and what the server says
//! of the photo itself (the copy on screen is smaller, and has no data of its own). On the pool's threads.
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use lucidra_core::remote;
use lucidra_media::image::{Error, Format, Header, Meta, Rgba, Step, Ticket};
use lucidra_sources::immich::{Facts, Size};
use lucidra_sources::open;

/// The server's word on a photo; empty when it could not be asked (the copy's own numbers stand then).
pub struct Known {
    facts: Facts,
    format: Option<Format>,
}

impl Known {
    /// The photo's true size, so that the zoom's percentages are its own and going past the copy asks for
    /// the original.
    pub fn header(&self, copy: Header) -> Header {
        let f = &self.facts;
        match f.width > 0 && f.height > 0 {
            true => Header {
                width: f.width,
                height: f.height,
                file_bytes: f.size,
                format: self.format.unwrap_or(copy.format),
                ..copy
            },
            false => copy,
        }
    }

    pub fn meta(&self, copy: Meta) -> Meta {
        let f = &self.facts;
        Meta {
            taken: f.taken.clone().or(copy.taken),
            camera: f.camera.clone().or(copy.camera),
            lens: f.lens.clone().or(copy.lens),
            f_number: f.f_number.or(copy.f_number),
            exposure: f.exposure.or(copy.exposure),
            iso: f.iso.or(copy.iso),
            focal_mm: f.focal_mm.or(copy.focal_mm),
            gps: f.gps.or(copy.gps),
        }
    }
}

/// The server's preview is this long at least; a stage much larger wants the original.
const PREVIEW: u32 = 1440;

/// `None`: not a server's. Else the copy to open for a stage of `room`, and what is known of the photo.
/// `soon` gets the preview first when the stage is larger than it and the original is fetched as well.
pub fn of(
    path: &Path,
    room: (u32, u32),
    ticket: &Ticket,
    soon: &mut dyn FnMut(Rgba),
) -> Option<Result<(PathBuf, Known), Error>> {
    let at = remote::parse(path)?;
    let format = Format::of_path(path);
    // (what moves has only its first picture in a preview)
    let moves = matches!(format, Some(Format::Gif));
    // (in a kind every computer reads)
    let large = room.0.max(room.1) > PREVIEW * 3 / 2
        && matches!(format, Some(Format::Jpeg | Format::Png | Format::WebP));
    let preview = match moves {
        true => copy(path, Size::Original, ticket),
        // (the server has no preview of a file it can't read, a new camera's: Nyra may)
        false => match copy(path, Size::Preview, ticket) {
            Err(Error::Missing) => copy(path, Size::Original, ticket),
            got => got,
        },
    };
    let mut shown = match preview {
        Ok(copy) => copy,
        Err(e) => return Some(Err(e)),
    };
    let facts = open::server(&at.source)
        .filter(|_| !ticket.cancelled())
        .and_then(|s| s.photos()?.facts(&at.item).ok());
    if large {
        lucidra_media::image::open_with(&shown, room, false, ticket, |step| {
            if let Ok(Step::Screen(px)) = step {
                soon(px);
            }
        });
        // (it did not come: the preview is what there is)
        if let Ok(whole) = copy(path, Size::Original, ticket) {
            shown = whole;
        }
    }
    Some(Ok((
        shown,
        Known {
            facts: facts.unwrap_or_default(),
            format,
        },
    )))
}

/// `None`: not a server's. Else the photo's own file.
pub fn original(path: &Path, ticket: &Ticket) -> Option<Result<PathBuf, Error>> {
    remote::is_remote(path).then(|| copy(path, Size::Original, ticket))
}

/// The file an animation's pictures are read from: `path`, or its copy here.
pub fn moving(path: &Path) -> Result<PathBuf, Error> {
    copy(path, Size::Original, &Ticket::new())
}

fn copy(path: &Path, size: Size, ticket: &Ticket) -> Result<PathBuf, Error> {
    match open::local(path, size, &|| ticket.cancelled()) {
        Ok(copy) => Ok(copy.into_owned()),
        Err(e) => Err(match e.kind() {
            ErrorKind::NotFound => Error::Missing,
            ErrorKind::PermissionDenied => Error::Denied,
            _ => Error::Io(e.to_string()),
        }),
    }
}

#[cfg(test)]
#[path = "remote_tests.rs"]
mod tests;
